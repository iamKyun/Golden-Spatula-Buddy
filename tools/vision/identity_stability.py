"""Veto brittle added identities using only transformed validation crops."""
from itertools import product

import numpy as np
import torch
import torch.nn.functional as F


PROBES = [(dx, dy, 1., 1.) for dx, dy in product((-1, 0, 1), repeat=2) if dx or dy]
PROBES += [(0, 0, .95, 1.), (0, 0, 1.05, 1.), (0, 0, 1., .84), (0, 0, 1., 1.16)]


def transform(batch, probe):
    """Perturb 40×48 model inputs by one pixel, small scale changes or contrast."""
    dx, dy, scale, contrast = probe
    theta = batch.new_tensor([[scale, 0, dx/20], [0, scale, dy/24]])
    grid = F.affine_grid(theta.expand(len(batch), -1, -1), batch.size(), align_corners=False)
    sampled = F.grid_sample(batch, grid, padding_mode="border", align_corners=False)
    return (sampled * contrast).clamp_(-1, 1)


def predictions(logits):
    if logits.ndim != 2 or not np.isfinite(logits).all():
        raise ValueError("Invalid identity scores")
    probabilities = torch.softmax(torch.as_tensor(logits), 1).numpy()
    return probabilities.argmax(1), probabilities.max(1)


def conflicts(logits, ids, expected):
    """Track named conflicts and unverified emissions separately per output."""
    if expected.shape != (len(expected),) or logits.shape != (len(expected), len(ids)):
        raise ValueError("Mismatched stability predictions")
    pick, probability = predictions(logits)
    mismatch = np.array(ids)[pick] != expected
    maxima = np.zeros((2, len(ids)), dtype=np.float32)
    np.maximum.at(maxima, ((expected[mismatch] == "?").astype(int), pick[mismatch]), probability[mismatch])
    return maxima


@torch.inference_mode()
def measure(images, ids, expected, predict):
    if (images.shape != (len(expected), 3, 48, 40) or not len(expected)
            or images.dtype != np.float32 or not np.isfinite(images).all()):
        raise ValueError("Invalid stability validation crops")
    result = np.zeros((2, len(ids)), dtype=np.float32)
    batch = torch.from_numpy(images)
    for probe in PROBES:
        logits = np.concatenate([predict(transform(x, probe).numpy()) for x in batch.split(64)])
        np.maximum(result, conflicts(logits, ids, expected), out=result)
    return result


def check_export(images, ids, expected, predict, gates, threshold):
    risk = measure(images, ids, expected, predict)
    for i, key in enumerate(ids):
        if key in gates and risk[:, i].max() >= threshold:
            raise ValueError("Export added a name on a conflicting stability crop")
    return len(PROBES)
