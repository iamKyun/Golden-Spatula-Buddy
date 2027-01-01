'use strict';
const assert=require('node:assert/strict');
const E=require('../ui/engine');
const P=require('../ui/playbook');

const heroes=['甲','乙','丙','丁','戊','己'].map((name,i)=>({name,id:String(i+1),price:1}));
const cells=['1','3','4','5'].map((heroId,i)=>({heroId,position:'1,'+(i+1)}));
const comp={compId:'16500',kind:'guide',name:'测试',conditions:[],steps:[],opening:cells,
  heroes:['1','2','6'].map((heroId,i)=>({heroId,price:1,isCarry:i===0}))};
const db={provider:'datatft',set:20,version:'20.1',heroes,comps:[comp],items:[],traits:[]};
const field=['1',null,2,412,387,95],bench=['3',2,1,0,0,94];
const board={units:['1','3'],pieces:[field,bench],economy:{level:4},tasks:{},shop:['4','5']};
function plan(b=board,c=comp,lib=db,stage=null,quest=null){
  return P.transitionPlan(lib,b,{c},stage,quest,[],{target:8});
}
const applied=plan();
const byId=Object.fromEntries(heroes.map(h=>[h.id,h]));
const expected={ids:['1','3','4','5'],retained:['1']};
assert.deepEqual(E.openingPlan(db,comp,byId),expected);
const extra={...comp,heroes:[...comp.heroes,{heroId:'4',heroType:2}]};
assert.deepEqual(E.openingPlan({...db,comps:[extra]},extra,byId),expected);
const different={...comp,heroes:comp.heroes.slice(1)};
assert.deepEqual(E.openingPlan({...db,comps:[different]},different,byId).retained,[]);
assert.equal(E.openingPlan(db,{...comp},byId),null);
assert.equal(E.openingPlan({...db,provider:'test'},comp,byId),null);
for(const opening of [[cells[0]],[...cells.slice(1),{heroId:1,position:'2,1'}],
                      [...cells.slice(1),{heroId:'1',position:[1,1]}]]){
  const c={...comp,opening};
  assert.equal(E.openingPlan({...db,comps:[c]},c,byId),null);
}
assert.equal(applied.opening,'DataTFT 4 人口参考 · 已有的甲也在成型阵容里，丙只作前期过渡。');
const plain={...comp,opening:[]};
assert.deepEqual({...applied,opening:''},plan(board,plain,{...db,comps:[plain]}));
assert.equal(E.transition(db,board,{c:comp}),null);
assert.ok(!E.recruits(db,board,{c:comp},null).some(u=>['3','4','5'].includes(u.heroId)));
assert.equal(plan(board,comp,db,{ids:['1','3'],sample:77}).opening,'');
assert.equal(plan(board,comp,db,null,{dynamic:true,display:['1','3'],ready:true,phase:'解锁'}).opening,'');
assert.equal(plan(board,{...comp}).opening,''); // An object retained from a previous library.
assert.equal(plan(board,comp,{...db,provider:'other'}).opening,'');
for(const patch of [
  {economy:{level:5}}, {economy:{level:4,levelHeld:true}}, {tasks:{4:{ready:false}}},
  {pieces:[field]}, {pieces:[field,['1',1,1,0,0,99]]}, {pieces:[field,['3',2,1,0,0,81]]},
  {pieces:[field,['3',2,null,0,0,99]]}, {pieces:[['1',3,1,0,0,99],bench]},
  {pieces:[field,bench,['4',2,1,0,0,99]]}
])assert.equal(plan({...board,...patch}).opening,'');
for(const patch of [
  {kind:'roster'}, {archive:{}}, {imported:true}, {conditions:[{value:'123'}]},
  {opening:[...cells.slice(1),cells[1]]}, {opening:[...cells.slice(1),{heroId:'1',position:'1,2'}]},
  {opening:[...cells.slice(1),{heroId:'1',position:'5,2'}]},
  {opening:[...cells.slice(1),{heroId:'999',position:'3,2'}]}
]){
  const c={...comp,...patch};
  assert.equal(plan(board,c,{...db,comps:[c]}).opening,'');
}
console.log('PASS • 攻略前期图仅解释已核实的持牌，不增加搜牌或换人权限');
