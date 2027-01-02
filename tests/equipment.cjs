'use strict';
const assert=require('node:assert/strict');
const E=require('../ui/engine');
const P=require('../ui/playbook');

const db={heroes:['a','b'].map(id=>({id,name:'弈子'+id,price:3})),traits:[],items:[
  {id:'A',name:'反曲弓'},{id:'B',name:'大棒'},{id:'C',name:'眼泪'},
  {id:'X',name:'电刃',synthesis1:'A',synthesis2:'C'},
  {id:'Y',name:'羊刀',synthesis1:'A',synthesis2:'B'},
  {id:'W',name:'双弓',synthesis1:'A',synthesis2:'A'}
]};
const items=Object.fromEntries(db.items.map(i=>[i.id,i]));
const turn=(held,targets,review)=>{
  const c={heroes:[{heroId:'a',isCarry:true},{heroId:'b'}],
    equips:targets.map(([heroId,equipId])=>({heroId,equipId}))};
  const b={units:['a','b'],pieces:[['a',null,2,340,500,96],['b',null,1,400,500,94]],
    round:'4-2',items:held.split(''),choices:[],economy:{},shop:[],draft:true};
  const gear=P.equipment(db,b,{c},review);
  b.draft=false;
  return {b,r:{c},play:{gear,tempo:{},layout:{positions:[]}},route:{}};
};
const mark=id=>({kind:'equip',id,item:'Y'});
const marks=t=>P.boardMarks(db,t).filter(m=>m.kind==='equip');
const hud=t=>P.hudPlan(db,t)?.gear||[];

// The bow is used up in the second recipe. It cannot also complete the first
// recipe at the carousel, even when that target belongs to the main carry.
const shared=turn('AB',['aX','bY']);
assert.deepEqual(shared.play.gear.matches.map(g=>[g.equipId,g.type]),[['Y','craft']]);
assert.ok(shared.play.gear.draft.every(g=>!g.now));
assert.deepEqual(marks(shared),[]);
assert.deepEqual(hud(shared),[]);
assert.equal(P.checkedMark(db,shared,mark('b')),undefined);
const copy=turn('YAB',['aY','bY']);
assert.deepEqual(copy.play.gear.matches.map(g=>g.type),['owned','craft']);
assert.deepEqual(marks(copy),[mark('a')]);
assert.deepEqual(hud(copy),[{item:'Y',to:'a',mode:'give'}]);
assert.equal(P.checkedMark(db,copy,mark('b')),undefined);
assert.deepEqual(marks(turn('YY',['aY','bY'])),[mark('a'),mark('b')]);
assert.deepEqual(marks(turn('YY',['aY','aY'])),[mark('a')]);
assert.deepEqual(marks({...copy,b:{...copy.b,items:['A','B']}}),[]);

const twice=turn('AAA',['aW','aW']);
assert.deepEqual(twice.play.gear.matches.map(g=>g.type),['craft','part']);
assert.deepEqual(twice.play.gear.draft.map(g=>[g.id,g.now]),[['A',true]]);
assert.deepEqual(turn('AA',['aW','aW']).play.gear.draft.map(g=>[g.id,g.now]),[['A',false]]);
assert.equal(turn('AAAA',['aW','aW']).play.gear.draft.length,0);
const draft=turn('AA',['aY','bX']);
draft.b.draft=true;
const brief=P.brief(db,draft,{phase:'选秀',line:'优先 大棒'});
assert.match(brief.why,/已有反曲弓.*大棒.*羊刀.*弈子a/);
assert.match(brief.compare,/眼泪.*电刃/);
assert.deepEqual(P.boardMarks(db,draft),[]);
assert.equal(P.hudPlan(db,draft),undefined);

const stage=turn('YAB',[],{personal:true,slots:[{id:'a',items:['Y']},{id:'b',items:['Y']}]});
assert.deepEqual(stage.play.gear.matches.map(g=>[g.heroId,g.type]),[['a','owned']]);
assert.deepEqual(stage.play.gear.draft,[]);

// Check every count combination, including competing and identical recipes.
const rows=['aX','bY','aW','aY','aY'].map(([heroId,equipId])=>Object.freeze({heroId,equipId}));
for(let n=0;n<1024;n++){
  const bag=Object.freeze(['A','B','C','W','Y'].flatMap((id,k)=>Array((n>>(k*2))&3).fill(id)));
  const stock=bag.slice();
  const {ready,pending,parts}=E.allocateGear(rows,bag,items);
  assert.equal(ready.length+pending.length,rows.length);
  for(const g of ready.concat(parts)){
    for(const id of g.type==='part'?[g.partner]:g.recipe||[g.equipId]){
      const slot=stock.indexOf(id);
      assert.ok(slot>=0,'不能重复分配 '+id+' · '+bag.join(''));
      stock.splice(slot,1);
    }
  }
  for(const g of pending)assert.ok(!(g.need?[g.need]:g.recipe).some(id=>stock.includes(id)));
}
console.log('PASS • 逐件分装、同款合成、选秀缺口、临时装备与浮层实物核对');
