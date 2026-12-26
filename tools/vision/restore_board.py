"""Restore the editable one-class YOLO11n detector from the Vision archive."""
from safetensors.torch import load
from ultralytics.nn.tasks import DetectionModel


def restore_board(weights: bytes) -> DetectionModel:
    model = DetectionModel("yolo11n.yaml", nc=1, verbose=False)
    # Ultralytics kept the original 80-channel classification branches at fine-tuning.
    # Mirror that conversion before replacing every parameter and buffer below.
    model.load(DetectionModel("yolo11n.yaml", nc=80, verbose=False), verbose=False)
    model.load_state_dict(load(weights), strict=True)
    model.names = {0: "unit"}
    return model.eval()
