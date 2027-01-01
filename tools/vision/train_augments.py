"""Train only on catalog art. Real game frames are never fetched or exported."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import time

import numpy as np
import requests
from PIL import Image
import torch
from torch import nn
import torch.nn.functional as F


def official_catalog(path, db):
    if not path:
        return {}
    rows = json.loads(path.read_text('utf-8-sig'))
    levels = {str(a['id']): a['level'] for a in db['augments']}
    metadata = path.with_name('official.json')
    comparison = path.with_name('crosscheck.json')
    hashes = (json.loads(comparison.read_text('utf-8-sig'))['icons']['sha256']
              if comparison.exists() else None)
    verified = None
    if metadata.exists():
        evidence = json.loads(metadata.read_text('utf-8-sig'))
        if (evidence.get('format') != 1 or evidence.get('set') != db['set'] or
                evidence.get('version') != db['version']):
            raise ValueError('Official and local season versions differ')
        verified = evidence['augments']
    result = {}
    for row in rows:
        key, url = str(row['id']), row['url']
        filename = hashlib.sha256(url.encode()).hexdigest()[:22] + '.png'
        if verified is not None:
            ref = verified.get(key, {})
            if (ref.get('verified') is not True or ref.get('id') != key or
                    ref.get('icon') != url or ref.get('name') != row['name'] or
                    ref.get('level') != row['level']):
                raise ValueError(f'Unverified official augment {key}')
        if (key in result or db['hex'].get(key) != row['name'] or
                levels.get(key) != row['level'] or row['file'] != filename or
                str(row.get('setId', db['set'])) != str(db['set']) or
                not re.fullmatch(r'https://game\.gtimg\.cn/images/lol/act/jkzlk/gamedata/hex/[\w%-]+\.png', url)):
            raise ValueError(f'Unmatched official augment {key}')
        icon = path.parent / 'icons' / filename
        if hashes is not None and (icon.stat().st_size > 2_000_000 or
                                   hashes.get(filename) != hashlib.sha256(icon.read_bytes()).hexdigest()):
            raise ValueError(f'Official artwork checksum mismatch for {key}')
        result[key] = icon
    if not result:
        raise ValueError('Empty official augment catalog')
    return result


def sprite(path):
    if path.stat().st_size > 2_000_000:
        raise ValueError('Expected a small PNG')
    with Image.open(path) as pic:
        if pic.format != 'PNG' or not (32 <= pic.width == pic.height <= 512):
            raise ValueError('Unexpected icon size or format')
        src = pic.convert('RGBA')
        im = src.resize((48, 48), Image.Resampling.LANCZOS)
        return (hashlib.sha256(src.tobytes()).digest(), hashlib.sha256(im.tobytes()).digest(),
                np.asarray(im, dtype=np.float32) / 255)


def catalog(work, db, raw, official, offline=False):
    root = work / 'icons'
    root.mkdir(parents=True, exist_ok=True)
    art = {}
    session = requests.Session()
    rows = raw.get('data', raw)['hex'] if raw else db['augments']
    expected = {str(k): name for k, name in db['hex'].items()}
    reference = []
    labels = {}
    alternates = []
    local_only = []
    variants = []
    for a in sorted(rows, key=lambda row: str(row['id'])):
        key, url = str(a['id']), a.get('icon', '')
        if (key in labels or expected.get(key) != a['name'] or
                str(a.get('setId', db['set'])) != str(db['set']) or
                not re.fullmatch(r'https://static\.datatft\.com/images/hex2/[A-Za-z0-9_-]+(?:\.TFT_Set\d{1,12})?\.png', url or '')):
            raise ValueError(f'Invalid augment or missing icon URL for {key}. Sync a complete season first.')
        labels[key] = a['name']
        path = root / (hashlib.sha256(url.encode()).hexdigest()[:22]+'.png')
        if not path.exists():
            if offline:
                raise FileNotFoundError(f'Missing cached augment {key}')
            response = session.get(url, timeout=12, allow_redirects=False)
            response.raise_for_status()
            if not response.content.startswith(b'\x89PNG') or len(response.content) > 2_000_000:
                raise ValueError('Expected a small PNG')
            Image.open(io.BytesIO(response.content)).verify()
            path.write_bytes(response.content)
            time.sleep(.08)
        digest, token, arr = sprite(path)
        reference.append(dict(id=key, name=a['name'], level=a['level'], file=path.name, url=url))
        # One visual label per image, even when two levels of an augment use
        # identical sprites. The UI can disambiguate by an earlier choice.
        if key in official:
            other, alt_token, alt_arr = sprite(official[key])
            if other != digest:
                variants.append(key)
                alternates.append((token, alt_token, alt_arr))
            else:
                arr = alt_arr
        else:
            local_only.append(key)
        art.setdefault(token, (arr, []))[1].append([key, a['name']])
    if labels != expected or len(art) < 2:
        raise ValueError('Catalog and runtime roster differ')
    # Keep the base model output order stable. Alternate drawings are extra
    # training inputs for an existing class, never additional output IDs.
    classes = {token: i for i, token in enumerate(art)}
    inputs = [(arr, classes[token]) for token, (arr, _) in art.items()]
    for token, alt_token, alt_arr in alternates:
        if classes.setdefault(alt_token, classes[token]) != classes[token]:
            raise ValueError('An official sprite collides with a different visual class')
        inputs.append((alt_arr, classes[token]))
    sources = {'local': len(labels), 'official': len(official),
               'local_only': local_only, 'pixel_variants': variants, 'training_sprites': len(inputs)}
    (work / 'catalog.json').write_text(json.dumps(reference, ensure_ascii=False), encoding='utf8')
    return [group for _, group in art.values()], inputs, sources


def model(count):
    layers = []
    channels = 3
    for width in (24, 40, 64):
        layers += [nn.Conv2d(channels, width, 3, padding=1, bias=False),
                   nn.BatchNorm2d(width), nn.ReLU(),
                   nn.Conv2d(width, width, 3, padding=1, bias=False),
                   nn.BatchNorm2d(width), nn.ReLU(), nn.MaxPool2d(2)]
        channels = width
    return nn.Sequential(*layers, nn.Flatten(), nn.Linear(64*3*3, 192),
                         nn.BatchNorm1d(192), nn.ReLU(), nn.Linear(192, count+1))


def batches(sprites, targets, steps, batch, device, test=False):
    count = len(sprites)
    axis = torch.linspace(-.979167, .979167, 48, device=device)
    grid = torch.stack(torch.meshgrid(axis, axis, indexing='xy'), -1)
    bg = torch.tensor([30, 48, 96], device=device).reshape(1, 3, 1, 1) / 255
    def rand(c=1, spread=1.):
        return (torch.rand(batch, c, 1, 1, device=device)*2-1)*spread
    for step in range(steps):
        if test:
            label = (torch.arange(batch, device=device) + step*batch) % count
        else:
            label = torch.randint(count, (batch,), device=device)
        shift = rand(2, .099 if test else .086).permute(0, 2, 3, 1)
        size = (1.04+rand(1, .13)+rand(2, .03)).permute(0, 2, 3, 1)
        rgba = F.grid_sample(sprites[label], (grid+shift)*size, align_corners=False)
        blank = (rand(1) < -.83)
        # Negatives include empty tiles, off-centre fragments and unrecognizable
        # combinations. No negative is another labeled catalog tile.
        frag = F.grid_sample(sprites[label], grid+torch.sign(shift)*.94, align_corners=False)
        rgba = torch.where(blank, frag*(rand(1) > -.25), rgba)
        target = torch.where(blank.flatten(), 0, targets[label]+1)
        ink, alpha = rgba[:, :3], rgba[:, 3:]
        shadow = F.max_pool2d(alpha, 5, 1, 2)
        canvas = (bg+rand(3, .047)) * (1-shadow*.65)
        x = ink + canvas*(1-alpha)
        x = F.avg_pool2d(x, 2)
        # Perturb resolution, compression, edge contrast and saturation.
        small = [11, 12, 16, 20, 24, 24, 24][step % 7]
        if test:
            small = [10, 14, 18, 22, 24][step % 5]
        if small < 24:
            x = F.interpolate(F.interpolate(x, small, mode='area'), 24, mode='bilinear', align_corners=False)
        smooth = F.avg_pool2d(x, 3, 1, 1, count_include_pad=False)
        x = x + (smooth-x)*(.19+rand(1, .4))
        x = x + (x.mean(dim=1, keepdim=True)-x)*(.08+rand(1, .22))
        x = x*(1+rand(1, .16)+rand(3, .07))+rand(3, .04)
        x = x+torch.randn_like(x)*.023
        yield x.clamp(0, 1), target


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--work', type=Path, required=True)
    p.add_argument('--library', type=Path, required=True)
    p.add_argument('--catalog', type=Path)
    p.add_argument('--official', type=Path, help='Validated official catalog.json with adjacent icons/')
    p.add_argument('--offline', action='store_true', help='Use cached icons only')
    p.add_argument('--steps', type=int, default=1800)
    p.add_argument('--device', choices=('cpu', 'cuda', 'auto'), default='auto')
    args = p.parse_args()
    work = args.work
    torch.manual_seed(1902)
    db = json.loads(args.library.read_text('utf-8-sig'))
    raw = json.loads(args.catalog.read_text('utf-8-sig')) if args.catalog else None
    groups, art, sources = catalog(work, db, raw, official_catalog(args.official, db), args.offline)
    device = ('cuda' if torch.cuda.is_available() else 'cpu') if args.device == 'auto' else args.device
    data = torch.tensor(np.stack([r[0] for r in art]), device=device).permute(0, 3, 1, 2)
    targets = torch.tensor([r[1] for r in art], device=device, dtype=torch.long)
    data[:, :3] *= data[:, 3:]
    net = model(len(groups)).to(device)
    batch = 256
    opt = torch.optim.AdamW(net.parameters(), lr=.002)
    rate = torch.optim.lr_scheduler.OneCycleLR(opt, max_lr=.004, total_steps=args.steps, pct_start=.1)
    print('classes',len(groups),'sources',sources,'device',device,flush=True)
    for step,(xx, yy) in enumerate(batches(data, targets, args.steps, batch, device)):
        opt.zero_grad(set_to_none=True)
        z = net(xx)
        loss = F.cross_entropy(z, yy)
        loss.backward()
        opt.step()
        rate.step()
        if step % 200 == 0:
            print(step, loss.item(), (z.argmax(1)==yy).float().mean().item(), flush=True)
    net.eval()
    torch.manual_seed(82041)
    with torch.no_grad():
        rows = [(net(x).softmax(1), y) for x,y in batches(data, targets, 64, batch, device, True)]
        scores, labels = torch.cat([a for a,b in rows]).max(1)
        true = torch.cat([b for a,b in rows])
        accept = (scores>=.99) & (labels>0)
        report = {'input':'synthetic variants only', 'classes':len(groups), 'sources':sources, 'samples':len(labels),
                  'unknown':int((true==0).sum()),'accepted':int(accept.sum()),
                  'wrong':int((accept & (true!=labels)).sum()),
                  'false_positive':int((accept & (true==0)).sum())}
    print(report,flush=True)
    (work/'eval.json').write_text(json.dumps(report, indent=2),encoding='utf8')
    if report['wrong'] > report['accepted']*.002 or report['accepted'] < len(labels)*.65:
        raise ValueError('Synthetic validation failed')
    net.cpu()
    torch.save(net.state_dict(), work/'augments.pt')
    path = work/'augments.onnx'
    torch.onnx.export(net,torch.zeros(1,3,24,24),str(path),input_names=['pixels'],output_names=['scores'],
                      opset_version=17,dynamic_axes={'pixels':{0:'n'},'scores':{0:'n'}},dynamo=False)
    spec = dict(format=1,set=db['set'],threshold=.99,groups=groups,
                sha256=hashlib.sha256(path.read_bytes()).hexdigest())
    (work/'augments.json').write_text(json.dumps(spec,ensure_ascii=False),encoding='utf8')


if __name__ == '__main__':
    main()
