"""Find suspected rebroadcasts in reviewed identity crops, without reading labels.

A lead for human review only. Never move a recording, join groups, adjust the
class list, or treat a missing match as proof that sources are independent.
"""
from collections import Counter, defaultdict
from itertools import combinations
import math

import numpy as np

from eval_identity import recording_groups


def descriptor(images):
    """NCHW, 40x48 RGB crops in [-1,1] from train_identity.dataset()."""
    if images.ndim != 4 or images.shape[1:] != (3, 48, 40):
        raise ValueError("Expected 40 by 48 identity crops")
    # Ignore noisy edges and slightly displaced pixels. Compare texture with
    # a small color term, so broad areas of empty grass cannot vote by color.
    tiles = images[:, :, 4:-4, 4:-4].reshape(-1, 3, 10, 4, 8, 4).mean(axis=(3, 5))
    rgb = tiles.mean(axis=(2, 3))
    texture = (tiles - rgb[:, :, None, None]).reshape(len(tiles), 240)
    vectors = np.concatenate((texture, rgb * 1.7), axis=1)
    vectors[np.linalg.norm(texture, axis=1) < .7] = 0
    return vectors / np.linalg.norm(vectors, axis=1, keepdims=True).clip(min=1e-6)


def mutual(left, right, block=256):
    """One vote per crop in each recording, even if an idle pose repeats."""
    # Tile the product in both directions. Bound the temporary score matrix
    # independently of recording length and keep the first match on ties.
    l_best = np.full(len(left), .875, dtype=np.float32)
    r_best = np.full(len(right), .875, dtype=np.float32)
    l_index = np.full(len(left), -1)
    r_index = np.full(len(right), -1)

    def update(matrix, best, index, start, offset):
        here = np.arange(len(matrix))
        cols = matrix.argmax(axis=1)
        scores = matrix[here, cols]
        take = scores > best[here + start]
        dest = here[take] + start
        best[dest], index[dest] = scores[take], cols[take] + offset

    for a in range(0, len(left), block):
        for b in range(0, len(right), block):
            scores = left[a:a+block] @ right[b:b+block].T
            update(scores, l_best, l_index, a, b)
            update(scores.T, r_best, r_index, b, a)
    for i in np.flatnonzero(l_index >= 0):
        j = l_index[i]
        if r_index[j] == i:
            yield int(i), int(j)


def evidence(votes):
    # Multiple independently placed cells, seen in the same order at two
    # distinct moments. Allow re-encoding, missing breaks and sparse sampling.
    matched = sorted(key for key, count in votes.items() if count >= 4)
    for i, (a, b) in enumerate(matched):
        for c, d in matched[i+1:]:
            if c - a >= 60 and d - b >= 60 and abs((c - a) - (d - b)) <= 180:
                return (a, b), (c, d)
    return None


def scan(rows, images):
    if len(rows) != len(images):
        raise ValueError("Incomplete identity crops")
    groups = recording_groups(rows)
    clips = defaultdict(lambda: defaultdict(list))
    times, missing = {}, 0
    for i, row in enumerate(rows):
        if row.get("synthetic"):
            continue
        t = row.get("time")
        if type(t) not in (int, float) or not 0 <= t < math.inf:
            missing += 1
            continue
        times[i] = t
        clips[row["source"].strip().casefold()][row["zone"]].append(i)

    vectors = descriptor(images)
    leads = []
    for x, y in combinations(clips, 2):
        votes, examples = Counter(), {}
        for zone in ("f", "b"):
            a, b = clips[x].get(zone, []), clips[y].get(zone, [])
            if not a or not b:
                continue
            for i, j in mutual(vectors[a], vectors[b]):
                key = times[a[i]], times[b[j]]
                votes[key] += 1
                examples.setdefault(key, (a[i], b[j]))
        pair = evidence(votes)
        if not pair:
            continue
        i, j = examples[pair[0]]
        leads.append(dict(linked=groups[x] == groups[y],
                          splits=[rows[i]["split"], rows[j]["split"]],
                          examples=[[n+1 for n in examples[p]] for p in pair],
                          positions=[votes[p] for p in pair]))
    return dict(timed_crops=len(times), missing_time=missing, timed_recordings=len(clips),
                unlinked=sum(not p["linked"] for p in leads), leads=leads)
