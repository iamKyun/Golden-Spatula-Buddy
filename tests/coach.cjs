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
{
  const payload='MTIzNDU2Nzg5MDEyMzQ1Njc4OTAxMjM0NTY3ODkw';
  const code='【阵容码】#6护卫#'+payload;
  const a={...team,gameCode:code},lib={comps:[a],heroes:[
    {id:'1',name:'甲',price:2,traits:['护卫'],deploy:true},
    {id:'2',name:'乙',price:1,traits:['护卫'],aliases:['beta']}]};
  for(const raw of [payload,code,'分享 〖阵容码〗##'+payload+' 试试',code.replace('6护卫','别的标题')]){
    strict.equal(E.resolveCode(raw,lib).team,a);
  }
  for(const raw of ['空白',code+' '+code,code+'#【阵容码】',payload.toLowerCase(),code.slice(0,-36)]){
    strict.ok(E.resolveCode(raw,lib).error);
  }
  strict.ok(E.resolveCode(code,{comps:[a,a]}).error);
  strict.equal(E.resolveCode(code,{comps:[]}).code,code);
  const wrapped='来自群聊 【阵容码】 ＃6护\r\n卫＃\n'+payload.slice(0,19)+'\n'+payload.slice(19,39)+'\n'+payload.slice(-1)+'\n快去试试';
  const other=code.replace(payload,btoa('9'.repeat(30)));
  strict.equal(E.resolveCode(wrapped,lib).team,a);
  strict.equal(E.resolveCode(wrapped,{comps:[]}).code,code);
  strict.deepEqual(E.splitShares(wrapped+'\n'+other),[code,other]);
  strict.equal(E.resolveCode(other,lib).code,other);
  strict.deepEqual(E.splitShares(wrapped+'\n〖阵容码〗 #截断'),[]);
  strict.deepEqual(E.splitShares(wrapped.repeat(9)),[]);
  strict.ok(E.resolveCode(code.slice(0,-1),lib).error);
  strict.ok(E.resolveCode(code+'A',lib).error);
  strict.ok(E.resolveCode(other.replace('#6护卫#','#6护卫#\u200b'),lib).code);
  const custom=E.customTeam(code,'甲，Beta',lib).team;
  strict.equal(custom.heroes[0].isCarry,true);
  strict.equal(custom.traits[0].num,2);
  strict.equal(E.rank(lib,{lock:'imported'},{target:custom})[0].c,custom);
  strict.equal(E.rank(lib,{},{target:custom}).length,1);
  strict.equal(lib.comps.length,1);
  for(const wrong of ['甲 甲','乙','未知 甲'])strict.ok(E.customTeam(code,wrong,lib).error);
}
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

{
  const b={lock:'1',units:[units[0],units[1],'3212'],shop:[units[0],units[1],'temp'],pieces:[[units[0],0,1],[units[1],1,2]],
    economy:{level:6,hp:60,gold:22},tasks:{[units[2]]:{blocked:true}},augments:['8888'],rivals:[{id:'1',units:[]},{id:'1',units:[]}]};
  const rows=E.rank(db,b),r=rows[0];
  const review={need:['temp',units[2]],ids:['temp']};
  const targets=E.recruits({...db,heroes:[{id:'temp',name:'过渡牌',price:1}]},b,r,review);
  strict.equal(targets[0].role,'升星');
  strict.equal(targets.find(h=>h.heroId==='temp').role,'过渡');
  strict.ok(!targets.some(h=>[units[1],units[2]].includes(h.heroId)));
  strict.equal(E.reconsider(b,r,rows)?.id,'2');
  strict.equal(b.lock,'1');
  for(const extra of [{choices:['2021']},{combat:true},{rolling:true},{lock:''},{pieces:[[units[0],1,2]]}]){
    strict.equal(E.reconsider({...b,...extra},r,rows),null);
  }
  strict.equal(E.reconsider(b,r,[r,{...rows[1],required:['missing']}]),null);
  strict.equal(E.reconsider(b,r,[r,{...rows[1],pressure:1}]),null);
  strict.equal(E.reconsider({...b,tasks:{3211:{blocked:true}}},r,rows),null);
  const urgent={...b,units:['3211','3212'],economy:{hp:19,level:8},rivals:[]};
  const options=E.rank(db,urgent);
  strict.equal(E.reconsider(urgent,options[0],options)?.id,'2');
  strict.equal(E.reconsider({...urgent,economy:{hp:90,level:8}},options[0],options),null);
  strict.equal(E.choose(db,b,rows[1],['2021','3093','8888'])[0].i,2);
  console.log('PASS • locked recruits, transition units, upgrade evidence, optional pivots and augment positions');
}

{
  const P=require('../ui/playbook');
  const heroList=['a','b','c','d','e','f','g','h','i','j','k','l'].map((id,n)=>({id,name:'棋子'+id,price:2,traits:['a','b'].includes(id)?['护卫']:[]}));
  const comp=fixture('99','护卫',['a','b'],'护卫');
  comp.heroes[0].heroStarNum=3;comp.heroes[0].position='4,7';comp.heroes[1].position='1,4';
  comp.equips=[{heroId:'a',equipId:'armor'},{heroId:'b',equipId:'armor'}];
  const fixtureDb={set:19,version:'19.2d',heroes:heroList,comps:[comp],traits:[{name:'护卫',numList:'2|4'}],
    items:[{id:'armor',name:'护甲',synthesis1:'vest',synthesis2:'vest'},{id:'vest',name:'锁甲'}],hex:{}};
  const board={round:'4-2',economy:{gold:58,level:2,hp:23},lock:'99',units:heroList.map(h=>h.id),shop:[],confirmed:[],tasks:{},choices:[],traits:{护卫:1},
    rivals:[],augments:[],items:['vest','vest','vest'],pieces:[['a',null,2,670,400,98],['c',null,1,0,0,98],
      ...['b','d','e','f','g','h','i','j','k'].map((id,slot)=>[id,slot,1,0,0,98])]};
  const row=E.rank(fixtureDb,board)[0];
  const move=P.swaps(fixtureDb,board,row,null,['d'],['f']);
  strict.deepEqual([move.best.id,move.best.off,move.best.reason,move.sale.id],['b','c','开 2护卫','e']);
  strict.equal(P.swaps(fixtureDb,{...board,pieces:board.pieces.slice(0,-1)},row,null,[],[]).sale,null);
  const unknown={...board,pieces:[['',null,1,0,0,0],...board.pieces.slice(1)]};
  strict.equal(P.swaps(fixtureDb,unknown,row,null,[],[]).best,undefined);
  strict.equal(P.swaps(fixtureDb,unknown,row,null,[],[]).sale,null);
  const gear=P.equipment(fixtureDb,board,row);
  strict.deepEqual([gear.assigned.length,gear.assigned[0].heroId,gear.draft[0].now],[1,'a',true]);
  const b={...board,economy:{gold:58,level:6,hp:23},rivals:[{side:1,observed:'4-1',units:['a'],copies:{a:3}}]};
  const route=E.route(b,row,[row]);
  const plan=P.chase(fixtureDb,b,row,route,[{round:'4-1',hp:37}]);
  strict.deepEqual([plan.tracks[0].need,plan.tracks[0].rolls,plan.tracks[0].calc.others,plan.danger],[6,23,3,2]);
  strict.equal(P.odds({...fixtureDb,version:'19.3'},b,'a',3,6,2),null);
  strict.equal(P.odds(fixtureDb,{...b,tasks:{a:{ready:false}}},'a',3,6,2),null);
  strict.equal(P.odds(fixtureDb,b,'a',3,6,0).hit,0);
  strict.equal(P.finishChance(100,2,5,5,5,12),100);
  strict.equal(P.finishChance(100,2,5,5,5,11),0);
  strict.equal(P.finishChance(100,2,4,10,5,100),0);
  strict.equal(P.finishChance(10,2,10,100,1,201),null);
  const estimate=P.finishChance(50,2,10,100,1,4);
  strict.ok(estimate>19&&estimate<26);
  strict.equal(P.finishChance(50,2,10,100,1,4),estimate);
  strict.equal(P.positioning(fixtureDb,b,row,null,move.best).positions[0].col,1);
  strict.equal(P.reroll([{score:20},{score:12},{score:4,i:1}]),1);
  strict.equal(P.reroll([{score:100},{score:12},{score:4,i:1}]),null);
  const enemy=P.scout(fixtureDb,{units:['a','b'],pieces:[{name:'a',x:640,confidence:98,star:2}]},'4-2');
  strict.equal(enemy.copies.a,3);strict.equal(enemy.side,1);
  strict.equal(P.rivalSlot([{...enemy,inferred:false},null],enemy),1);
  strict.equal(P.rivalSlot([enemy,null],enemy),0);
  strict.equal(P.scout(fixtureDb,{units:[],shop:['a','b']},'4-2'),null);
  console.log('PASS • bench safeguards, trait changes, item order, roll estimates, placement, rerolls and scouts');
}

{
  // S19 PC split board. The temporary pieces must never become a new lock.
  const db=require('./smeech.json');
  const core=['5564','4569','3566','3558','2556','4554','1551','5565','5567'];
  const left=['1550','2550','2555','3552','4561','1562','2558','3554'];
  const team={imported:true,compId:'imported',heroes:core.map(heroId=>({heroId}))};
  const make=(changes={})=>{
    const b={lock:'imported',round:'5-1',economy:{level:9,gold:25,hp:61},
      pieces:left.map(id=>[id,null,1,0,0,96]),units:left,shop:[],traits:{},readings:{},...changes};
    Object.assign(b,Season.inspect(db,b));
    return b;
  };
  const inspect=changes=>Season.smeech(db,make(changes),team);
  strict.equal(Season.smeech(db,make({lock:''}),team),undefined);
  strict.equal(Season.smeech(db,make(),{...team,heroes:team.heroes.slice(0,8)}),undefined);
  strict.equal(Season.smeech({...db,set:16},make(),team),undefined);
  strict.equal(Season.forComp(team,make())[0].id,'7552');
  strict.equal(Season.activeTraits(db,[...left,...left,'5564']).length,8);
  strict.equal(Season.activeTraits(db,[...left,'3558']).length,9);
  strict.equal(Season.activeTraits(db,[...left,'2553']).length,10);
  const onField=make().pieces,units=[...left,'3558'];
  const bench=inspect({units,pieces:[...onField,['3558',0,2,0,0,99]]});
  strict.equal(bench.value,8);
  strict.match(bench.step,/上奎桑提，补心之钢/);
  const {overlayFocus}=require('../ui/playbook');
  const hand={b:make(),play:{},quest:bench,r:{},recruits:[]};
  strict.equal(overlayFocus(hand,bench.step).portrait,'3558');
  strict.deepEqual(overlayFocus(hand,'先留钱，不刷新'),{});
  strict.deepEqual(overlayFocus({...hand,b:{combat:true}},bench.step),{});
  const wanted={heroName:'崔斯特',heroId:'5564',price:5};
  const shop={...hand,b:{shop:['5564']},r:{offer:E.shopOffer([wanted],60)},recruits:[wanted]};
  strict.deepEqual(overlayFocus(shop,'拿下崔斯特 · 5 金'),{shopHero:'5564'});
  strict.deepEqual(overlayFocus(shop,shop.r.offer.focus),{shopHero:'5564'});
  strict.deepEqual(overlayFocus({...shop,b:{shop:[]}},'拿下崔斯特 · 5 金'),{});
  strict.deepEqual(overlayFocus({...shop,b:{rolling:true}},shop.r.offer.focus),{});
  strict.equal(inspect({units,pieces:[...onField,['3558',null,2,0,0,40]]}).value,8);
  strict.equal(inspect({units:[...left,'2553'],shop:['3558']}).ninth,'2553');
  strict.equal(inspect({shop:['3558']}).value,8);
  const sett=(level,units=[])=>inspect({round:'2-3',units,pieces:[],shop:['1559'],economy:{level,gold:29,hp:95}});
  for(const lv of [undefined,4,7,8]){
    const early=sett(lv);
    strict.ok(!early.recruit.includes('1559')&&!early.keep.includes('1559'));
    strict.doesNotMatch(early.step,/瑟提/);
  }
  strict.ok(!sett(8,left.slice(0,6)).recruit.includes('1559'));
  strict.equal(sett(8,left.slice(0,7)).ninth,'1559');
  strict.equal(sett(8,left).ninth,'1559');
  strict.match(sett(9,left).step,/留 瑟提.*替补心之钢/);
  strict.equal(sett(9,units).ninth,'3558');
  strict.ok(!sett(9,units).recruit.includes('1559'));
  strict.match(inspect({shop:['3558']}).step,/留 奎桑提 · 3 金/);
  for(const gold of [null,0,2])
    strict.doesNotMatch(inspect({shop:['3558'],economy:{level:9,gold}}).step,/留 奎桑提|买|拿下/);
  strict.match(inspect({economy:{level:8,hp:23,gold:17}}).step,/稳血/);
  strict.match(inspect({economy:{level:8,hp:60,gold:46,xp:[28,68]}}).step,/升 9 约 40 金/);
  const full={units,pieces:[...onField,['3558',null,2,0,0,99]]};
  strict.equal(inspect(full).met,true);
  strict.equal(inspect(full).ready,false);
  const panel=(current,stale=false,done=false)=>({'7552':{source:'panel',current,total:9,stale,done}});
  strict.equal(inspect({...full,readings:panel(6)}).value,6);
  strict.ok(inspect({...full,readings:panel(6)}).panel);
  strict.ok(!inspect({...full,readings:panel(6,true)}).panel);
  strict.equal(inspect({...full,readings:panel(6,true)}).value,9);
  strict.equal(inspect({readings:panel(9)}).ready,false);
  strict.equal(inspect({readings:panel(9),economy:{level:8}}).met,false);
  strict.deepEqual(inspect({readings:panel(9)}).recruit,[]);
  strict.deepEqual(inspect({readings:panel(9,false,true)}).recruit,['7552']);
  strict.match(inspect({shop:['7552'],economy:{level:9,gold:0}}).step,/核对金币/);
  strict.match(inspect({readings:panel(9),combat:true}).step,/等结算/);
  const boardWith=(ids,bench,level=9,done=false)=>({
    economy:{level,gold:27,hp:71},units:[...ids,...bench],
    pieces:[...ids.map(id=>[id,null,1,0,0,98]),...bench.map((id,i)=>[id,i,1,0,0,97])],
    readings:done?panel(9,false,true):{}
  });
  const six=['1550','2550','2555','3552','1562','1563'];
  strict.match(inspect(boardWith(six,['3554'],7)).step,/巴德/);
  const swap=inspect(boardWith([...six,'3554'],['4561','2558'],8));
  strict.match(swap.step,/下吉格斯，上梅尔/);
  strict.equal(overlayFocus({...hand,quest:swap},swap.step).portrait,'4561');
  strict.match(inspect(boardWith([...left,'1563'],['3558'])).step,/下吉格斯，上奎桑提/);
  strict.ok(!inspect({...boardWith([...left,'1563'],['3558']),readings:panel(9)}).transfer);
  const after=boardWith(units,['2556'],9,true);
  strict.match(inspect(after).step,/下俄洛伊，上贾克斯/);
  strict.ok(!inspect({...after,combat:true}).transfer);
  strict.ok(!inspect({...after,choices:['1']}).transfer);
  strict.ok(!inspect({...after,pieces:after.pieces.slice(0,-1),shop:['2556']}).transfer);
  strict.ok(!inspect({...after,pieces:after.pieces.map(p=>p[0]==='2555'?[p[0],null,3,0,0,94]:p)}).transfer);
  strict.match(inspect(boardWith(core,['7552'],10,true)).step,/上史密奇/);
  console.log('PASS • S19 temporary lineup, ninth-unit alternatives, mission evidence and spending limits');
}
