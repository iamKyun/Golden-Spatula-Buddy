"""按本地赛季库校验腾讯公开图鉴。仅写训练工作目录，不改实战数据库。

python tools/vision/official_catalog.py
python tools/vision/official_catalog.py --offline
"""
import argparse
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import hashlib
import io
import json
from pathlib import Path
import re
import threading
import time

from PIL import Image
import requests


ROOT = Path(__file__).resolve().parents[2]
SOURCE = 'https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3'
BASE = 'https://game.gtimg.cn/images/lol/act/jkzlk/'
MANIFEST = BASE + 'js/config/versiondataconfig.js'
TABLES = ('hex', 'chess', 'mission', 'trait', 'job', 'race', 'equip')
MODE, SEASON = '19', 'S20'
THREAD = threading.local()


def write(path, data):
    if path.is_file() and path.read_bytes() == data:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    pending = path.with_suffix(path.suffix + '.tmp')
    pending.write_bytes(data)
    pending.replace(path)


def save(path, obj, verify):
    data = json.dumps(obj, ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    if verify:
        if not path.is_file() or path.read_bytes() != data:
            raise ValueError(f'离线复验与上次输出不符 {path.name}')
    else:
        write(path, data)


def get(url, limit):
    if not hasattr(THREAD, 'session'):
        THREAD.session = requests.Session()
    for attempt in range(3):
        try:
            with THREAD.session.get(url, timeout=15, allow_redirects=False, stream=True) as response:
                response.raise_for_status()
                if response.status_code != 200:
                    raise ValueError(f'图鉴返回状态异常 {response.status_code}')
                data = bytearray()
                for part in response.iter_content(65536):
                    data.extend(part)
                    if len(data) > limit:
                        raise ValueError(f'图鉴文件过大 {url}')
                return bytes(data)
        except requests.RequestException:
            if attempt == 2:
                raise
            time.sleep(attempt + 1)


def versions(work, offline):
    path = work / 'version.js'
    data = path.read_bytes() if offline else get(MANIFEST, 2_000_000)
    entries = [v for v in json.loads(data) if v.get('mode') == MODE and
               v.get('season') == SEASON and v.get('lang') == 'CN']
    latest = [v for v in entries if v['is_newest_version'] == 1]
    if len(latest) != 1 or len({v['version'] for v in entries}) != len(entries):
        raise ValueError('官网版本清单不完整或有重复')
    if not offline:
        write(path, data)
    return latest[0], {v['version']: v for v in entries}


def load_tables(entry, work, offline):
    version = entry['version']
    if not re.fullmatch(r'19\.19\.\d+', version):
        raise ValueError('不支持的官网版本')
    sources = {}
    for table in TABLES:
        key = 'herourl' if table == 'chess' else table + 'url'
        if entry[key] != f'/{MODE}/{version}-{SEASON}/{table}.js':
            raise ValueError(f'官网资料路径与赛季不符 {table}')
        sources[table] = BASE + 'js' + entry[key]

    def load(table):
        path = work / version / (table + '.js')
        data = path.read_bytes() if offline else get(sources[table], 8_000_000)
        obj = json.loads(data)
        rows = obj['data']
        if (obj['version'], obj['season'], str(obj['setId'])) != (version, SEASON, MODE):
            raise ValueError(f'官网资料版本与清单不符 {table}')
        if not isinstance(rows, dict) or not rows:
            raise ValueError(f'图鉴数据为空 {table}')
        for key, row in rows.items():
            id_field = 'heroid' if table == 'mission' else 'id'
            if (str(row[id_field]) != key or
                    str(row.get('setid', row.get('setID', MODE))) != MODE):
                raise ValueError(f'图鉴编号或赛季不符 {table} {key}')
        if not offline:
            write(path, data)
        return table, rows

    with ThreadPoolExecutor(max_workers=5) as pool:
        return dict(pool.map(load, TABLES)), sources


def compact(value):
    return ''.join(str(value or '').split())


def check_unlock(rule, task):
    if not task:
        return not rule
    if not rule or len(task['mission']) != 1:
        return False
    mission = task['mission'][0]
    if mission['show'] != 1:
        return False
    level = int(mission['unlocklevel'])
    text = compact(mission['desc']).rstrip('。')
    if level:
        prefixes = (f'到达{level}级，且;', f'{level}级起;')
        if not text.startswith(prefixes):
            return False
        text = text.split(';', 1)[1]
    hint = '在战斗中登场' if mission['tasktips'] == '在战斗中登场' else ''
    head = f'{level}级起;' if level else ''
    return compact(rule).rstrip('。') in {head + text, head + hint + text}


def check_rule(text, official):
    local, source = compact(text), compact(official)
    # 官网模板中的未初始化游戏计数不应成为教练的实战读数。
    return source in {local, local + '当前：0额外【生命上限】', local + '(0/7)',
                      local + '当前客串：当前客串：K/DA当前客串：五杀乐队当前客串：真实伤害当前客串：离子火花当前客串：心之钢'}


def match(db, tables):
    records, conflicts, missing = {}, {}, {}
    traits = {**tables['job'], **tables['race']}
    for kind, table in [('augments', 'hex'), ('items', 'equip'), ('traits', 'trait'), ('heroes', 'chess')]:
        out = records[kind] = {}
        missing[kind] = []
        for row in db[kind]:
            key, name = str(row['id']), row['name']
            # 本赛季英雄编号首位表示星级，采用 1 星记录。形态另核对各自羁绊。
            oid = '1' + key if kind == 'heroes' else key
            ref = tables[table].get(oid)
            if not ref:
                missing[kind].append(key)
                continue
            icon = ref['icon' if kind == 'augments' else 'picture']
            if not re.fullmatch(re.escape(BASE) + r'[\w/%.-]+\.png', icon):
                raise ValueError(f'图鉴图片来源异常 {kind} {key}')
            info = dict(id=key, name=name, officialId=oid, icon=icon, verified=True)
            valid = ref['name'] == name
            if kind == 'augments':
                valid &= (int(row['level']) == int(ref['level']) and
                          compact(row['descText']) == compact(ref['desc']))
                info.update(level=int(ref['level']), desc=ref['desc'].strip())
            elif kind == 'items':
                valid &= all(compact(row.get(a)) == compact(ref.get(b)) for a, b in
                             [('basicDesc', 'basicDesc'), ('descText', 'desc'),
                              ('synthesis1', 'synthesis1'), ('synthesis2', 'synthesis2')])
                info.update(desc=ref['desc'].strip(), basicDesc=ref['basicDesc'].strip(),
                            synthesis1=ref['synthesis1'], synthesis2=ref['synthesis2'])
            elif kind == 'traits':
                check_id = str(ref['checkId'])
                valid &= (check_id == str(row['checkId']) and traits[check_id]['name'] == name
                          and row['numList'] == ref['numList'] and check_rule(row['rule'], ref['prefix'])
                          and check_rule(row['tiers'], ref['desc2']))
                info.update(desc=row['rule'], tiers=row['tiers'], numList=ref['numList'], checkId=check_id)
            else:
                tags = (ref['class'] + '|' + ref['species']).split('|')
                labels = {traits[t]['name'] for t in tags if t and t != '-1'}
                base, _, form = name.partition('·')
                valid = (ref['name'].replace('·', '') == base and (not form or form in labels)
                         and row.get('baseName', base) == base
                         and set(row['traits']) == labels and int(row['price']) == int(ref['price'])
                         and bool(ref['skillName'] and ref['skillDesc']))
                task = tables['mission'].get(oid)
                verified = check_unlock(row.get('unlock'), task)
                if not verified:
                    conflicts['unlock/' + key] = dict(name=name, local=row.get('unlock'),
                        official=[m['desc'] for m in task['mission']] if task else [])
                info.update(desc=ref['skillDesc'].strip(), skill=ref['skillName'],
                            price=int(ref['price']), traits=row['traits'], unlockVerified=verified,
                            unlock=row.get('unlock') if verified else None)
            if not valid:
                conflicts[kind + '/' + key] = dict(name=name, officialName=ref['name'])
                continue
            out[key] = info
    report = dict(verified={k: len(v) for k, v in records.items()},
                  unlocks=sum(bool(v['unlock']) for v in records['heroes'].values()),
                  missing=missing, conflicts=conflicts)
    return records, report


def filename(url):
    return hashlib.sha256(url.encode()).hexdigest()[:22] + '.png'


def pixels(data):
    if len(data) > 2_000_000:
        raise ValueError('强化图标文件过大')
    with Image.open(io.BytesIO(data)) as pic:
        if pic.format != 'PNG' or not (32 <= pic.width == pic.height <= 512):
            raise ValueError('强化图标格式错误')
        pic.verify()
    with Image.open(io.BytesIO(data)) as pic:
        raw = pic.convert('RGBA')
        scaled = raw.resize((48, 48), Image.Resampling.LANCZOS)
        return hashlib.sha256(raw.tobytes()).digest(), hashlib.sha256(scaled.tobytes()).digest()


def sync_icons(work, catalog, reference, offline):
    def sync(url):
        if not re.fullmatch(re.escape(BASE) + r'gamedata/hex/[\w%-]+\.png', url):
            raise ValueError(f'强化图标地址错误 {url}')
        path = work / 'icons' / filename(url)
        data = path.read_bytes() if offline else get(url, 2_000_000)
        raw, scaled = pixels(data)
        if not offline:
            write(path, data)
        return url, (hashlib.sha256(data).hexdigest(), raw, scaled)

    with ThreadPoolExecutor(max_workers=8) as pool:
        tokens = dict(pool.map(sync, sorted({v['url'] for v in catalog})))
    baseline = {}
    if reference.is_file():
        baseline = {str(v['id']): v for v in json.loads(reference.read_bytes())}
    checks, groups = defaultdict(list), defaultdict(list)
    for row in catalog:
        key = row['id']
        digest, raw, token = tokens[row['url']]
        groups[token].append(key)
        other = baseline.get(key)
        if not other or (other['name'], other['level']) != (row['name'], row['level']):
            checks['unmatched'].append(key)
            continue
        if other['file'] != filename(other['url']):
            raise ValueError(f'本地图标目录与来源不符 {key}')
        path = reference.parent / 'icons' / other['file']
        if not path.is_file():
            checks['missing'].append(key)
            continue
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() == digest:
            checks['sameBytes'].append(key)
        elif pixels(data)[0] == raw:
            checks['samePixels'].append(key)
        else:
            checks['different'].append(key)
    return dict(urls=len(tokens), visualClasses=len(groups),
                ambiguous=[v for v in groups.values() if len(v) > 1], checks=checks,
                localOnly=sorted(set(baseline) - {v['id'] for v in catalog}),
                sha256={filename(url): pair[0] for url, pair in tokens.items()})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--library', type=Path, default=ROOT / 'GoldenSpatulaBuddy/data/library.json')
    parser.add_argument('--work', type=Path, default=ROOT / '.work/ml/qq19')
    parser.add_argument('--reference', type=Path, default=ROOT / '.work/ml/hex19/catalog.json')
    parser.add_argument('--compare', default='19.19.2', help='另行核对的公开版本，传空字符串跳过')
    parser.add_argument('--offline', action='store_true', help='仅使用本地缓存，不发起网络请求')
    parser.add_argument('--verify', action='store_true', help='离线核对上次生成的三份文件，不改写数据')
    args = parser.parse_args()
    args.offline |= args.verify
    db = json.loads(args.library.read_bytes())
    if str(db['set']) != MODE or not re.fullmatch(r'19\.[\w.-]+', db['version']):
        raise ValueError('请先同步模式 19 的本地赛季库')
    for kind in ('augments', 'items', 'traits', 'heroes'):
        ids = [str(x['id']) for x in db[kind]]
        if not ids or len(set(ids)) != len(ids) or any(not i.isdecimal() for i in ids):
            raise ValueError(f'本地赛季库编号异常 {kind}')
    if {str(x['id']): x['name'] for x in db['augments']} != db['hex']:
        raise ValueError('本地强化名单不一致')
    work = args.work
    latest, entries = versions(work, args.offline)
    tables, sources = load_tables(latest, work, args.offline)
    records, report = match(db, tables)
    if len(records['heroes']) != len(db['heroes']) or len(records['traits']) != len(db['traits']):
        raise ValueError('图鉴弈子或羁绊与本地名单不符，保留原有资料')
    if not records['augments'] or not records['items']:
        raise ValueError('缺少可核实的强化或装备')
    result = dict(format=1, set=db['set'], version=db['version'], officialVersion=latest['version'],
                  season=SEASON, source=SOURCE, sources=dict(manifest=MANIFEST, **sources), **records)
    checks = {latest['version']: report}
    if args.compare and args.compare != latest['version']:
        other, _ = load_tables(entries[args.compare], work, args.offline)
        checks[args.compare] = match(db, other)[1]
    catalog = [dict(id=x['id'], name=x['name'], setId=MODE, level=x['level'], url=x['icon'], file=filename(x['icon']))
               for x in records['augments'].values()]
    icons = sync_icons(work, catalog, args.reference, args.offline)
    save(work / 'crosscheck.json', dict(versions=checks, icons=icons), args.verify)
    save(work / 'catalog.json', catalog, args.verify)
    save(work / 'official.json', result, args.verify)
    print(latest['version'], report['verified'], '解锁', report['unlocks'], '图标', icons['urls'],
          '视觉类别', icons['visualClasses'], '待核实', list(report['conflicts']))


if __name__ == '__main__':
    main()
