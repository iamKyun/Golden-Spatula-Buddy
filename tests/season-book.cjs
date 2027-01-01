'use strict';
const assert=require('node:assert/strict');
const book=require('../ui/season-book.js');
const rows=[
  {source:'装备',title:'装备 · 甲'},{source:'教练策略',title:'备战'},
  {source:'阵容运营',title:'队伍 · 阵容运营'}, {source:'版本公告',title:'旧更新'}
];
const counts={'装备':56,'弈子':4,'版本公告':88};
assert.deepEqual(book.groups(rows,counts).map(s=>[s.kind,s.count]),[['阵容运营',1],['教练策略',1],['弈子',4],['装备',56]]);
assert.deepEqual(book.groups(rows).map(s=>s.kind),['装备','教练策略','阵容运营']);
assert.equal(book.caption(rows[2]),'队伍');
assert.equal(book.caption(rows[0]),'装备 · 甲');
for(const source of ['装备','强化','羁绊机制','弈子','版本公告','赛季机制','过渡样本','未知']){
  assert.equal(book.canEdit(source),false);
  assert.equal(book.key(source,'1','标题','','19.2d'),'');
}
for(const source of ['教练策略','阵容运营','运营参考'])assert.ok(book.canEdit(source));
const key=(id,v='19.2d')=>book.key('阵容运营',id,'同名阵容','',v);
assert.notEqual(key('1'),key('2'));
assert.notEqual(key('1'),key('1','19.3'));
assert.notEqual(book.key('运营参考','','甲','https://a','19.2d'),book.key('运营参考','','甲','https://b','19.2d'));
