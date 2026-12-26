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
const offerCards=[{heroName:'甲',price:4},{heroName:'乙',price:2}];
strict.equal(E.shopOffer([],0),null);
strict.equal(E.shopOffer(offerCards,0).focus,'乙还差 2 金');
strict.equal(E.shopOffer(offerCards,null).title,'商店来牌');
strict.deepEqual(E.shopOffer(offerCards,3).targets,[offerCards[1]]);
strict.equal(E.shopOffer(offerCards,4).focus,'先拿 甲');
strict.match(E.shopOffer(offerCards,52).detail,/剩 48 金，少 1 金利息/);
strict.match(E.shopOffer(offerCards,54).detail,/剩 50 金，利息不变/);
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

// Synthetic field, bench, shop and task progress. No game session or API needed.
const Season=require('../ui/season.js');
const rules={
  set:19,traits:[{name:'五杀乐队'},{name:'迅击鼓手'}],
  heroes:[
    {id:'a',name:'甲',traits:['五杀乐队','迅击鼓手']},
    {id:'b',name:'乙',traits:['五杀乐队']},
    {id:'c',name:'丙',traits:['迅击鼓手']},
    {id:'k',name:'凯尔',price:4,unlock:'7级起;4个不同的【五杀乐队】或【迅击鼓手】弈子。'},
    {id:'m',name:'莫德凯撒',unlock:'9独特星级总数的【五杀乐队】。'},
    {id:'p',name:'派克',unlock:'7级起;战斗结束时拥有85或更多金币。'},
    {id:'5550',name:'阿卡丽·K/DA',unlock:'条件甲'},
    {id:'5551',name:'阿卡丽·真实伤害',unlock:'条件乙'},
    {id:'2567',name:'萨勒芬妮',unlock:'在第2阶段选秀前刷新4次。'}
  ],
  augments:[{id:'q',name:'棱彩巡演',descText:'获得棱彩任务。  满足目标'}]
};
const phase={units:['a','b'],pieces:[['a',null,1],['a',null,2],['b',0,3]],economy:{level:6,gold:70},
  shop:['c'],choices:['q'],round:'3-1',confirmed:['5550']};
const current=Season.inspect(rules,phase);
strict.equal(current.tasks.k.value,1);
strict.equal(current.tasks.k.low,true);
strict.equal(current.tasks.m.value,2);
strict.ok(current.tasks.k.next.includes('备战席'));
strict.equal(current.tasks.p.value,70);
strict.equal(current.tasks['2567'].deadline,true);
strict.equal(current.tasks['5551'].blocked,true);
strict.equal(current.tours.length,0);
const verified=Season.inspect(rules,{...phase,economy:{level:7,gold:85},shop:['k'],augments:['q'],confirmed:[]});
strict.equal(verified.tasks.k.label,'商店可拿');
const poor=Season.inspect(rules,{...phase,economy:{level:7,gold:0},shop:['k']});
strict.equal(poor.tasks.k.label,'商店有牌');
strict.equal(poor.tasks.k.ready,true);
strict.equal(verified.tasks['5551'].blocked,false);
strict.equal(verified.tasks.p.ready,false);
strict.equal(verified.tours[0].goal,'满足目标');
strict.deepEqual(Season.inspect({...rules,set:20},phase),{tasks:{},tours:[]});
strict.equal(Season.inspect(rules,{units:['a'],pieces:[]}).tasks.k.value,null);
const candidate={heroes:[{heroId:'m'},{heroId:'k',isCarry:true}]};
strict.equal(Season.priority(candidate,current).id,'k');
strict.equal(Season.priority(candidate,verified).id,'m');
console.log('PASS • unlock progress, distinct deploys, star counts, mutually exclusive forms, shop, quests and season scope');

const catalog={...rules,heroes:[...rules.heroes,
  {id:'4557',name:'金克丝',unlock:'7级起;3件装备配备在1个【离子火花】弈子身上。'},
  {id:'7553',name:'娑娜',price:5,unlock:'10级起;【合奏】弈子在玩家对战期间【灵光一闪】15次。'}]};
const log=Season.tracker();
const observe=(missions,now=1000,other={},mode='live')=>{
  log.observe(catalog,{match:true,round:'3-1',missions,...other},mode,now);
  return Season.inspect(catalog,{...phase,economy:{level:10},readings:log.get()}).tasks;
};
const sona=n=>({id:'7553',current:n,total:15});
const count=n=>({id:'k',current:n,total:4});
let parsed=observe([count(3),sona(12),{id:'4557',current:2,total:3}]);
strict.equal(parsed.k.value,3);
strict.equal(parsed['4557'].value,2);
strict.match(parsed['7553'].next,/再触发 3 次/);
strict.equal(observe([count(4)]).k.ready,false);
strict.equal(observe([count(4)]).k.label,'等结算');
strict.equal(observe([count(1)]).k.value,1);
strict.equal(observe([sona(9)],1100)['7553'].value,12);
strict.ok(observe([],1250)['7553'].reading.stale);
strict.ok(!observe([],9000).k.reading);
strict.equal(observe([],9200)['7553'].value,12);
strict.equal(observe([{...sona(13),done:true}])['7553'].ready,false);
strict.equal(observe([{id:'7553',done:true}],9500)['7553'].ready,true);
strict.ok(observe([],31000)['7553'].reading.fresh);
strict.ok(!observe([],33000,{round:'3-2'})['7553'].reading.fresh);
log.dismiss('7553');
strict.equal(observe([{id:'7553',done:true}])['7553'].ready,false);
log.clear();
strict.ok(!observe([count(3)],1000,{match:false}).k.reading);
strict.ok(!observe([count(3)],1000,{choices:['q']}).k.reading);
strict.ok(!observe([{id:'k',current:1,total:3}]).k.reading);
strict.ok(!observe([],1000,{shop:['k']}).k.reading);
strict.equal(observe([],2000,{shop:['k']}).k.reading.source,'seen');
strict.ok(observe([],3000).k.ready);
strict.ok(!observe([],4000,{},'clipboard').k.ready);
strict.ok(observe([count(3)],5000,{},'once').k.fromPanel);
log.clear();
strict.deepEqual(log.get(),{});
const only=observe([sona(11)]);
strict.equal(Season.focus(candidate,{tasks:only}).id,'7553');
strict.equal(Season.focus(candidate,{tasks:only,lock:'a'}).id,'k');
log.clear();
const dual={heroes:[{heroId:'k',isCarry:true},{heroId:'7553'}]};
const initial=observe([count(2),sona(4)]);
strict.equal(Season.priority(dual,{tasks:initial}).id,'k');
const updated=observe([count(2),sona(5)]);
strict.equal(Season.priority(dual,{tasks:updated}).id,'7553');
strict.equal(Season.priority(dual,{tasks:observe([count(2),sona(5)])}).id,'7553');
strict.equal(Season.priority(dual,{tasks:observe([count(3),sona(5)])}).id,'k');
console.log('PASS • visible missions, actionable counts, shop evidence, corrections, expiry and isolation');

{
  const b={round:'4-3',units:[units[0],'3212'],shop:[],economy:{gold:59,hp:48,level:7,xp:[21,48]},
    rivals:[{id:'1',units:[]},{id:'1',units:[units[0]],inferred:true,observed:'4-2'}],augments:['8888'],lock:'1'};
  const r=E.rank(db,b);
  strict.equal(r[0].pressure,1.65);
  const plan=E.route(b,r[0],r);
  strict.deepEqual([plan.cost,plan.floor,plan.rolls,plan.pivot],[28,50,3,'']);
  strict.equal(E.route({...b,lock:''},r[0],r).pivot,'2');
  strict.equal(E.competition(team,b.rivals,'5-3').length,1);
  strict.equal(E.route({...b,economy:{gold:4,hp:21}},r[0],r).floor,0);
  strict.equal(E.route({...b,economy:{}},r[0],r).rolls,null);
  console.log('PASS • rolling plan, lock, shared carries, expiry and reserve');
}

{
  const heroes=['1','2','3'].map(id=>({id,traits:['甲','乙']}));
  const b={traits:{甲:1,乙:2},units:['1'],pieces:[['1',0]],tasks:{'3':{blocked:true}}};
  strict.deepEqual(E.possible(heroes,b).map(h=>h.id),['2']);
  b.pieces[0][1]=null;
  strict.deepEqual(E.possible(heroes,b),[]);
  strict.deepEqual(b.units,['1']);
}
