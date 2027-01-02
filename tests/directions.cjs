'use strict';
const assert=require('node:assert/strict');
const E=require('../ui/engine');
const M=require('../ui/mains');
function team(id,gear){
  const heroes=Array.from({length:8},(_,k)=>({heroId:id+k,heroName:'弈子'+id+k,price:k?1:4,isCarry:k===0}));
  return {compId:id,name:'阵容'+id,conditions:[],traits:[],top4Rate:50,topRate:10,avgPlacement:4.5,
    heroes,equips:gear?[{heroId:id+'0',equipId:gear}]:[]};
}
const core=team('A','名刀'),other=team('B');
const db={comps:[other,core],items:[{id:'名刀',name:'名刀',synthesis1:'剑',synthesis2:'剑'},{id:'剑',name:'大剑'}],hex:{}};
const board=(round,field,bench,items=['名刀'])=>{
  const pieces=field.map(([id,star],n)=>[id,null,star,240+n*84,360,97])
    .concat(bench.map((id,n)=>[id,n,1,0,0,97]));
  return {round,units:E.unique(pieces.map(p=>p[0])),pieces,items,shop:[],rivals:[],traits:{},
    economy:{level:field.length,hp:72,gold:50},augments:[]};
};
const rows=(b,prior='',comps=db.comps)=>M.decide(db,b,comps,'',null,prior).rows;
const focus=(b,prior)=>rows(b,prior)[0].c;
const score=(b,c=other,pool=db.comps)=>rows(b,'',pool).find(r=>r.c===c).score;
const plain=(b,c)=>E.rank(db,b,{pool:[c]})[0].score;
const late=board('4-2',[['A0',2],...Array.from({length:6},(_,n)=>['x'+n,1])],['B1','B2','B3']);
const early=board('2-3',late.units.slice(1,5).map(id=>[id,1]),['B1']);
const observed=board('2-3',[['B0',2],['B1',1],['X',1],['Z',1]],[]);
assert.equal(focus(early,'B'),core);
assert.equal(rows(early)[0].direction,'已有名刀');
assert.equal(focus({...early,items:['剑']}),other);
assert.equal(focus({...early,items:[],shop:['A0']}),other);
assert.equal(focus(observed),other);
assert.equal(focus({...early,round:'4-2'}),other);
const middle={...early,round:'3-2'};
assert.ok(score(early,core)>score(middle,core)&&score(middle,core)>score({...early,round:'4-2'},core));
assert.equal(focus({...early,tasks:{A0:{blocked:true}}}),other);
assert.equal(focus(late,'B'),core);
assert.equal(rows(late)[0].direction,'弈子A0已两星');
assert.equal(rows({...early,items:['剑','剑']}).find(r=>r.c===core).direction,'可合名刀');
assert.equal(rows({...late,items:[]})[0].direction,'弈子A0已两星');
assert.equal(E.rank(db,late,{pool:db.comps})[0].c,other);
// Uncertain positions cannot earn a two-star bonus or demote a bench card.
for(const more of [{round:''},{round:'4-8'},{roundHeld:true},{held:true},{combat:true},{rolling:true},
  {draft:true},{choices:['1']},{choices:['','2','']}]){
  const b={...late,...more};
  assert.equal(score(b,core),plain(b,core));
  assert.equal(score(b),plain(b,other));
}
const faint={...late,pieces:late.pieces.map(p=>[...p.slice(0,5),65]),items:[]};
assert.equal(score(faint,core),plain(faint,core));
assert.equal(score(faint),plain(faint,other));
const dual={...late,pieces:[...late.pieces,['A0',null,2,270,420,98]],items:[]};
assert.equal(score(dual,core),plain(dual,core));
for(const b of [{...early,pieces:[...early.pieces,['B1',4,1,0,0,97]]},
  {...early,pieces:[...early.pieces,['?',0,1,0,0,55]]},
  {...early,pieces:early.pieces.map(p=>p[0]==='B1'?['B1',0,2,0,0,97]:p)}]){
  assert.equal(score(b),plain(b,other));
}
for(const changes of [{price:3},{heroStarNum:3},{isSubCarry:true}]){
  const alt=team('B');
  Object.assign(alt.heroes[1],changes);
  assert.equal(score(early,alt,[core,alt]),plain(early,alt));
}
for(const more of [{draft:true},{rolling:true},{combat:true},{choices:['x']}]){
  assert.equal(focus({...observed,...more},'A'),core);
}
assert.equal(M.decide(db,late,db.comps,'B').rows[0].c,other);
assert.equal(M.decide(db,late,db.comps,'A',other).rows[0].c,other);
for(const goal of ['safe','win','balanced']){
  const b={...early,goal},custom={...core,top4Rate:undefined,avgPlacement:undefined,topRate:undefined};
  assert.ok(Number.isFinite(score(b,custom,[other,custom])));
}
const tied=[0,1,2].map(n=>({...other,compId:String(n)}));
const close=prior=>M.decide(db,early,tied,'',null,prior,c=>Number(c.compId)*.04).rows[0].c;
assert.equal(close(''),tied[1]);
assert.equal(close('0'),tied[1]);
assert.equal(close('2'),tied[2]);
assert.deepEqual(M.decide({...db,comps:[]},early,[]).rows,[]);
console.log('PASS • 自动选阵核对阶段、成装、场上星级与备战席单卡，固定和本局选择优先');
