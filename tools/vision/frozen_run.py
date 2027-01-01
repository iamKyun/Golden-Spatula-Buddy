"""Shared, offline-only experiment records. No framework imports."""
from hashlib import sha256
import json
import os


RECOVER = ("Restore the original files from backup. If the holdout has been used, "
           "use a fresh experiment and a new independent holdout.")


def sidecar(path):
    return path.with_name(path.name + ".sha256")


def pending(path):
    return path.with_name(path.name + ".pending")


def encoded(data):
    return (json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + "\n").encode("utf-8")


def write_new(path, content):
    with path.open("xb") as stream:
        stream.write(content)
        stream.flush()
        os.fsync(stream.fileno())


def freeze(path, data):
    # Commit the seal last. A crash between writes leaves a clearly invalid
    # candidate, never an invitation to manufacture a seal from partial data.
    raw = encoded(data)
    write_new(path, raw)
    write_new(sidecar(path), (sha256(raw).hexdigest() + "\n").encode("ascii"))


def load_frozen(path, seal=None):
    try:
        raw = path.read_bytes()
        expected = (seal or sidecar(path)).read_text(encoding="ascii").strip()
        if sha256(raw).hexdigest() != expected:
            raise ValueError("Frozen experiment or decision threshold changed. " + RECOVER)
        data = json.loads(raw.decode("utf-8-sig"))
        if not isinstance(data, dict):
            raise ValueError("Frozen experiment is invalid. " + RECOVER)
        return data
    except (OSError, UnicodeError, json.JSONDecodeError) as exc:
        raise ValueError("Frozen files are incomplete or missing. " + RECOVER) from exc


def verify_file(path, expected):
    try:
        if sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError(f"Frozen model or weights changed ({path.name}). " + RECOVER)
    except OSError as exc:
        raise ValueError(f"Frozen model file missing ({path.name}). " + RECOVER) from exc


def require_unused(path):
    if not path.exists() and pending(path).is_file() and sidecar(path).is_file():
        try:
            load_frozen(pending(path), seal=sidecar(path))
        except ValueError as exc:
            raise ValueError(f"Incomplete holdout report ({pending(path).name}). " + RECOVER) from exc
        raise ValueError(f"Holdout already evaluated. After the process exits, restore the complete "
                         f"report by renaming {pending(path).name} to {path.name}. Do not rerun.")
    if path.exists() or sidecar(path).exists():
        raise ValueError(f"Holdout already evaluated. Keep the original result ({path.name}). " + RECOVER)
    if pending(path).exists():
        raise ValueError(f"Evaluation in progress or interrupted ({pending(path).name}). "
                         "Wait for the running evaluation to finish. " + RECOVER)


def evaluate_once(path, measure):
    """Claim before the first inference. Never rerun after a partial score."""
    require_unused(path)
    marker = pending(path)
    try:
        lock = marker.open("xb")
    except FileExistsError as exc:
        raise ValueError("Holdout evaluation already started. " + RECOVER) from exc
    with lock:
        # A concurrent evaluation could finish between the check and open.
        if path.exists() or sidecar(path).exists():
            raise ValueError("Holdout already evaluated. " + RECOVER)
        result = measure()
        raw = encoded(result)
        lock.write(raw)
        lock.flush()
        os.fsync(lock.fileno())
    # Leave a receipt even if the report is accidentally removed later.
    # Windows rename and POSIX link both refuse to replace an existing path.
    write_new(sidecar(path), (sha256(raw).hexdigest() + "\n").encode("ascii"))
    if os.name == "nt":
        marker.rename(path)
    else:
        os.link(marker, path)
        marker.unlink()
    return result
