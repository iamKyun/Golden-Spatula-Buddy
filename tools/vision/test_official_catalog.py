"""离线最小图鉴回归。无需下载官网图标、训练模型或启动游戏。"""
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image

import official_catalog as catalog


def encode(value):
    return json.dumps(value, ensure_ascii=False).encode('utf-8')


class CatalogTests(unittest.TestCase):
    def setUp(self):
        root = catalog.ROOT / '.work' / 'ml' / 'qq19'
        root.mkdir(parents=True, exist_ok=True)
        work = tempfile.TemporaryDirectory(dir=root)
        self.addCleanup(work.cleanup)
        self.work = Path(work.name)
        self.version = '19.19.4'
        self.library = self.work / 'library.json'
        self.icon = catalog.BASE + 'gamedata/hex/test.png'
        names = {'20009': '投资+', '30009': '投资++'}
        self.db = dict(set=19, version='19.2d', hex=names,
            augments=[dict(id=k, name=n, level=3, descText='奖励' + k) for k, n in names.items()],
            items=[dict(id='1001', name='装备', basicDesc='属性', descText='说明')],
            traits=[dict(id='10', name='羁绊', checkId='7', rule='效果', tiers='分档', numList='2|4')],
            heroes=[dict(id='7552', name='史密奇', traits=['羁绊'], price=5,
                         unlock='9级起;激活9个及以上的非单人羁绊')])
        self.library.write_bytes(encode(self.db))
        self.tables = dict(
            hex={k: dict(id=k, name=n, level='3', desc='奖励' + k + ' ', icon=self.icon)
                 for k, n in names.items()},
            equip={'1001': dict(id='1001', name='装备', picture=self.icon, basicDesc='属性', desc='说明',
                                synthesis1='', synthesis2='')},
            trait={'10': dict(id=10, name='羁绊', checkId='7', picture=self.icon, numList='2|4',
                              prefix='效果', desc2='分档')},
            job={'7': dict(id='7', name='羁绊')}, race={'6': dict(id='6', name='另一羁绊')},
            chess={'17552': {'id': '17552', 'name': '史密奇', 'picture': self.icon, 'class': '7',
                             'species': '-1', 'price': '5', 'skillName': '技能', 'skillDesc': '技能效果'}},
            mission={'17552': dict(heroid=17552, mission=[dict(show=1, unlocklevel=9, tasktips='在战斗中登场',
                                       desc='到达9级，且;激活9个及以上的非单人羁绊')])})
        meta = dict(mode='19', version=self.version, lang='CN', season='S20', is_newest_version=1)
        for name in self.tables:
            meta['herourl' if name == 'chess' else name + 'url'] = f'/19/{self.version}-S20/{name}.js'
        (self.work / 'version.js').write_bytes(encode([meta]))
        (self.work / self.version).mkdir()
        (self.work / 'icons').mkdir()
        self.png = self.work / 'icons' / catalog.filename(self.icon)
        Image.new('RGBA', (48, 48), 'blue').save(self.png)
        self.export_tables()

    def export_tables(self, season='S20'):
        for key, rows in self.tables.items():
            obj = dict(version=self.version, season=season, setId='19', data=rows)
            (self.work / self.version / (key + '.js')).write_bytes(encode(obj))

    def run_offline(self, verify=False):
        argv = ['official_catalog.py', '--library', str(self.library), '--work', str(self.work),
                '--compare', '', '--reference', str(self.work / 'missing.json'),
                '--verify' if verify else '--offline']
        with patch.object(sys, 'argv', argv), patch.object(catalog, 'get', side_effect=AssertionError), \
                patch('sys.stdout', new=io.StringIO()):
            catalog.main()
        return json.loads((self.work / 'official.json').read_bytes())

    def test_shared_icon_and_verified_unlock(self):
        output = self.run_offline()
        self.assertEqual(output, self.run_offline(verify=True))
        self.assertEqual(output['heroes']['7552']['unlock'], self.db['heroes'][0]['unlock'])
        checks = json.loads((self.work / 'crosscheck.json').read_bytes())
        self.assertEqual(checks['icons']['ambiguous'], [['20009', '30009']])
        self.assertEqual(checks['icons']['visualClasses'], 1)

    def test_wrong_season_or_name_does_not_replace_catalog(self):
        self.run_offline()
        path = self.work / 'official.json'
        good = path.read_bytes()
        self.export_tables(season='S19')
        with self.assertRaises(ValueError):
            self.run_offline()
        self.tables['chess']['17552']['name'] = '另一弈子'
        self.export_tables()
        with self.assertRaises(ValueError):
            self.run_offline()
        self.assertEqual(path.read_bytes(), good)

    def test_different_task_or_augment_effect_is_isolated(self):
        self.tables['mission']['17552']['mission'][0]['desc'] = '到达9级，且;激活8个及以上的非单人羁绊'
        self.tables['hex']['30009']['desc'] = '另一效果'
        self.export_tables()
        result = self.run_offline()
        self.assertIsNone(result['heroes']['7552']['unlock'])
        self.assertFalse(result['heroes']['7552']['unlockVerified'])
        self.assertEqual(list(result['augments']), ['20009'])
        checks = json.loads((self.work / 'crosscheck.json').read_bytes())
        conflicts = checks['versions'][self.version]['conflicts']
        self.assertEqual(set(conflicts), {'unlock/7552', 'augments/30009'})

    def test_form_and_trait_must_match(self):
        self.db['heroes'][0]['name'] = '史密奇·另一羁绊'
        records, _ = catalog.match(self.db, self.tables)
        self.assertFalse(records['heroes'])
        self.db['heroes'][0]['name'] = '史密奇·羁绊'
        self.assertIn('7552', catalog.match(self.db, self.tables)[0]['heroes'])

    def test_untrusted_icon_and_changed_pixels_fail_closed(self):
        self.run_offline()
        path = self.work / 'crosscheck.json'
        before = path.read_bytes()
        Image.new('RGBA', (48, 48), 'red').save(self.png)
        with self.assertRaisesRegex(ValueError, '离线复验'):
            self.run_offline(verify=True)
        self.assertEqual(path.read_bytes(), before)
        self.tables['hex']['30009']['icon'] = 'https://example.invalid/test.png'
        self.export_tables()
        with self.assertRaisesRegex(ValueError, '来源异常'):
            self.run_offline()


if __name__ == '__main__':
    unittest.main()
