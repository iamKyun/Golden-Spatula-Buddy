'use strict';
const strict=require('node:assert/strict');
// Synthetic rows keep the regression independent of the season and personal game data.
const units=['2563','2567','2561','4559','7110','7130'];
const fixture=(id,name,heroes,trait)=>({
  compId:id,name,gameCode:'fixture-'+id,sampleCount:250,top4Rate:55,topRate:12,avgPlacement:4.2,
  traits:[{name:trait,num:4}],heroes:heroes.map((heroId,i)=>({heroId,heroName:'弈子'+heroId,isCarry:i===0,price:2})),
  steps:[{peopleNum:6,builds:[{sampleCount:70,heroes:heroes.map(heroBaseId=>({heroBaseId}))}]}],
  conditions:[],augments:[],equips:[]
});
const team=fixture('1','6护卫',units,'护卫');
team.equips=units.slice(0,2).map(heroId=>({heroId,equipId:'2017'}));
const other=fixture('2','测试阵容',['3211','3212'],'游侠');
other.conditions=[{value:'8888'}];
const db={
  comps:[team,other],items:[{id:'2017',synthesis1:'1003',synthesis2:'1004'}],
  hex:{2021:'经济',3093:'装备',20834:'战力',8888:'限定强化'},
  augments:[{id:'2021',descText:'额外金币'},{id:'3093',descText:'装备'},{id:'20834',descText:'获得护盾'}]
};
const E=require('../ui/engine');
const b={traits:{护卫:4},units:['2563','2567','2561'],shop:['4559'],economy:{level:6,hp:38,gold:39},items:['1003','1004']};
const rank=board=>E.rank(db,board,{codesOnly:true});
const first=rank(b)[0];
strict.equal(first.c.name,'6护卫');
strict.equal(first.gears.filter(g=>g.type==='craft').length,1);
strict.equal(first.gears.find(g=>g.type==='craft').equipId,'2017');
strict.equal(E.transition(db,b,first).ids.length,6);
const rival={id:first.c.compId,units:[]};
const after=rank({...b,rivals:[rival,null]}).find(r=>r.c===first.c);
strict.equal(after.contested.length,1);strict.ok(after.score<first.score);
const goal=rank(b).at(-1).c;
strict.equal(rank({...b,lock:goal.compId})[0].c,goal);
const depends=rank(b).find(r=>r.c.conditions.length);
if(depends){
  const id=String(depends.c.conditions[0].value);
  const adjusted=rank({...b,augments:[id]}).find(r=>r.c===depends.c);
  strict.ok(adjusted.score>depends.score);
  strict.equal(E.choose(db,b,depends,['3093',id,'2021'])[0].id,id);
}
const sample=E.choose(db,b,first,['2021','3093','20834']);
strict.equal(sample.length,3);strict.ok(sample.some(a=>a.why.includes('低血量')));
strict.deepEqual(E.choose(db,b,first,['','','']),[]);
const huge=E.rank(db,{...b,items:['1003','1003','1004','1004']});
strict.equal(huge.find(r=>r.c===first.c).gears.filter(g=>g.type==='craft'&&g.equipId==='2017').length,2);
const state=E.stabilize(null,{...b,match:true},10000);
strict.equal(E.stabilize(state,null,10100).held,true);
strict.equal(E.stabilize(state,null,17500),null);
console.log('PASS • lock, alternative ranking, augments, opponents, stage match, crafting without reusing items');
