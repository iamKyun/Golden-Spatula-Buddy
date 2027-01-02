"""Offline verification of the editable PC shop classifier, without pickle."""
import io
from pathlib import Path


def _read(path: Path) -> bytes:
    # Pack::bytes rejects graphs at or above 32 MiB. Bound the editable input too.
    if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size < 32 * 1024**2:
        raise ValueError(f"Missing or invalid shop model input: {path.name}")
    return path.read_bytes()


def _masks(height, width):
    import numpy as np

    rng = np.random.default_rng(54702)
    shape = (1, 1, height, width)
    yield np.zeros(shape, np.float32)
    yield np.ones(shape, np.float32)
    for _ in range(4):
        yield rng.random(shape, dtype=np.float32)
        yield rng.integers(0, 2, shape, dtype=np.uint8).astype(np.float32)
    # Match the desktop's binary mask, 24 px text and 4 px padding. Include
    # short and full-width names rasterised at low resolution, without fonts.
    for chars, scale in ((1, 3), (2, 2), (3, 3), (5, 1)):
        pixels = 24 // scale
        ink = np.zeros((pixels, chars * pixels), np.float32)
        for pos in range(0, chars * pixels, pixels):
            cell = ink[:, pos:pos + pixels - 1]
            cell[[0, pixels // 2, -1], :] = 1
            cell[:, [0, -1]] = 1
            cell[:, rng.integers(2, pixels - 3)] = 1
        mask = np.zeros(shape, np.float32)
        mask[0, 0, 4:28, 4:4 + 24 * chars] = ink.repeat(scale, 0).repeat(scale, 1)
        yield mask


def verified_shop_weights(folder: Path, classes: int) -> bytes:
    """Return the original weights only after a clean CPU round trip and logit checks."""
    return verify_shop_bytes(_read(folder / "names.onnx"), _read(folder / "names.safetensors"), classes)


def verify_shop_bytes(graph: bytes, editable: bytes, classes: int) -> bytes:
    """Check the exact bytes being packaged or read from the release source ZIP."""
    import numpy as np
    import onnx
    import onnxruntime as ort
    import torch
    from safetensors import SafetensorError
    from safetensors.torch import load, save
    from train_shop_names import MASK_H, MASK_W, model

    if type(classes) is not int or classes <= 0:
        raise ValueError("Invalid shop class count")
    try:
        state = load(editable)
    except SafetensorError as error:
        raise ValueError("Invalid shop safetensors file") from error
    # Strict loading alone may cast a dtype or silently supply old BatchNorm counters.
    # Check the architecture on meta before allocating any class-dependent storage.
    with torch.device("meta"):
        net = model(classes)
    expected = net.state_dict()
    if state.keys() != expected.keys() or any(
        t.device.type != "cpu" or t.dtype != expected[k].dtype or t.shape != expected[k].shape
        or not torch.isfinite(t).all() for k, t in state.items()
    ):
        raise ValueError("Invalid shop tensors, shapes or dtypes")
    net.load_state_dict(state, strict=True, assign=True)
    net.eval()
    if save(net.state_dict()) != editable:
        raise ValueError("Shop weights contain unexpected metadata or noncanonical data")

    # Compare the entire graph to a clean, in-memory export *before* handing it
    # to any runtime. This also rejects external references, paths and extra nodes.
    buf = io.BytesIO()
    torch.onnx.export(net, torch.zeros(1, 1, MASK_H, MASK_W, device="cpu"), buf,
                      input_names=["mask"], output_names=["logits"], opset_version=17, dynamo=False)
    if buf.getvalue() != graph:
        raise ValueError("Shop ONNX differs from the self-contained CPU export")
    onnx.checker.check_model(onnx.load_model_from_string(graph))
    options = ort.SessionOptions()
    options.intra_op_num_threads = options.inter_op_num_threads = 1
    session = ort.InferenceSession(graph, options, providers=["CPUExecutionProvider"])
    with torch.inference_mode():
        for mask in _masks(MASK_H, MASK_W):
            logits = net(torch.from_numpy(mask)).numpy()
            actual, = session.run(["logits"], {"mask": mask})
            if (actual.shape != (1, classes + 1) or actual.shape != logits.shape
                    or not np.isfinite(actual).all() or not np.isfinite(logits).all()
                    or not np.allclose(actual, logits, rtol=3e-4, atol=4e-4)):
                raise ValueError("Shop CPU logits differ from the published ONNX")
    return editable
