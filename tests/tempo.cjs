'use strict';
// Synthetic board coordinates and a single fixed team keep these tests offline.
const strict=require('node:assert/strict');
const E=require('../ui/engine');
const P=require('../ui/playbook');
const T=require('../ui/tempo');
const Outlook=require('../ui/outlook');

{
  const c={traits:{护卫:0,海之歌:3,主唱:2},units:['a','b'],shop:['c','d'],field_count:2,bench_count:0,
    candidates:[{id:'one',score:0.33,rivals:1,needs:0},{id:'two',score:0.14,rivals:0,needs:0}],
    timing:{level:false},gold:50,streak:3,augments:[],pieces:[['a',false,2],['b',false,1]]};
  strict.equal(T.reasoningLabel('enabled',false),'请求开启思考');
  strict.equal(T.reasoningLabel('high',true),'请求高档 → 接口默认');
  strict.equal(T.reasoningLabel('unknown',true),'');
  const key=T.decisionKey(c);
  strict.equal(key,T.decisionKey({...c,traits:{主唱:2,海之歌:3},candidates:c.candidates.map(v=>({...v,score:v.score+.02}))}));
  strict.notEqual(key,T.decisionKey(c,true));
  for(const changed of [{traits:{主唱:2,海之歌:4}},{traits:{主唱:2}},{gold:52},{shop:['d','c']},{streak:2},
    {field_count:3},{bench_count:1},{augments:['30009']},{pieces:[['a',false,1],['b',false,1]]},
    {timing:{level:true}},{candidates:c.candidates.slice().reverse()}])strict.notEqual(key,T.decisionKey({...c,...changed}));
}

const heroes=Array.from({length:9},(_,i)=>({
  id:String(101+i),name:'弈子'+(i+1),price:2,traits:i===4||i===5?['护卫']:[]
}));
const comp={
  compId:'tempo',name:'护卫测试',sampleCount:200,top4Rate:50,topRate:12,avgPlacement:4.5,
  conditions:[],augments:[],equips:[],traits:[{name:'护卫',num:2}],
  heroes:heroes.map(({id,name,price},i)=>({
    heroId:id,heroName:name,price,isCarry:i===0,isCore:i<5,position:i<7?'4,'+(i+1):'1,'+(i-6)
  })),
  steps:[5,6].map(peopleNum=>({peopleNum,builds:[{
    sampleCount:50,heroes:heroes.slice(0,peopleNum).map(h=>({heroBaseId:h.id}))
  }]}))
};
const db={set:19,version:'19.2d',comps:[comp],heroes,items:[],traits:[{name:'护卫',numList:'2|4'}],
  hex:{'20009':'投资+','30009':'投资++','1713':'对冲基金','30217':'投资策略 II',
    '1003':'花到上头','3008':'升级咯！','30028':'上进心'}};
const field=heroes.slice(0,5).map(({id},i)=>[id,null,1,319+i*65,512,98]);
const fill=['106',2,1,379,650,98],pair=['101',4,1,496,650,98];
function turn({economy,history=[],prior,...state}={}){
  const b={round:'2-3',streak:3,lock:comp.compId,traits:{护卫:1},tasks:{},confirmed:[],items:[],
    rivals:[],shop:[],augments:[],choices:[],pieces:[...field,fill],...state,
    economy:{level:5,hp:88,gold:40,xp:[2,20],...economy}};
  b.units=E.unique(b.pieces.map(p=>p[0]).filter(Boolean));
  b.funds=T.funds(db,b);
  const rows=E.rank(db,b),r=rows[0],review=E.transition(db,b,r);
  const route=E.route(b,r,rows,history);
  const recruits=E.recruits(db,b,r,review,route);
  r.offer=E.shopOffer(recruits.filter(h=>b.shop.includes(h.heroId)),b.economy.gold,b.funds);
  const play=P.plan(db,b,r,rows,review,route,[],history,new Set(),null,recruits,prior);
  const hud=title=>P.hudPlan(db,{b,r,play},title);
  return {b,r,route,play,hud,pace:hud()?.pace,tempo:play.tempo,timing:play.timing};
}

{
  const now=turn();
  strict.equal(now.route.cost,20);
  strict.equal(now.play.transfer,null);
  strict.deepEqual([now.timing.level,now.timing.max,now.timing.saving],[false,0,50]);
  strict.match(now.play.immediate,/3 连胜.*存到 50 金/);
  strict.deepEqual(now.pace,{kind:'plan',round:'2-5',mode:'push',level:6,fill:'106'});
  strict.deepEqual(now.hud('先留钱，不刷新').pace,now.pace);
  strict.deepEqual(now.tempo.fill,{id:'106',slot:2,star:1,level:6,row:4,col:6,tier:{name:'护卫',count:2},reason:'开 2护卫'});
  strict.match(now.tempo.next,/2-5.*20 金.*升 6.*弈子6/);
  strict.doesNotMatch(now.play.immediate+now.tempo.next,/9 级|升 9/);
  const losing=turn({streak:-3});
  strict.deepEqual(losing.pace,{kind:'plan',round:'2-5',mode:'wait',level:6,fill:''});
  strict.match(losing.tempo.next,/暂缓升 6.*连败/);
  const onTime=turn({round:'2-5'});
  strict.deepEqual([onTime.pace.kind,onTime.pace.now,onTime.pace.rush,onTime.pace.level,
    onTime.pace.fill,onTime.pace.at,onTime.timing.level],['level',true,true,6,'106',40,true]);
  strict.equal(turn({round:'2-5',economy:{gold:39}}).timing.level,false);
  strict.equal(turn({round:'2-5',streak:-3}).timing.level,false);
  strict.equal(turn({economy:{hp:null}}).pace.mode,'check');
  strict.equal(turn({economy:{xp:null}}).pace.mode,'check');
  strict.equal(turn({round:'2-6',streak:0}).pace.round,'3-2');
}

{
  // No inferred candidate may make an early upgrade actionable.
  for(const pieces of [field,[...field,['106',2,0,379,650,98]],
    [...field,['106',2,1,379,650,81]],[...field,fill,['106',5,1,555,650,98]],
    [...field,fill,['107',2,1,379,650,98]],[[...field[0].slice(0,2),0,...field[0].slice(3)],...field.slice(1),fill]]){
    const {tempo,pace}=turn({pieces});
    strict.equal(tempo.fill,undefined);
    strict.notEqual(pace?.mode,'push');
    strict.equal(turn({round:'2-5',pieces}).timing.level,false);
  }
  const shop=turn({pieces:field,shop:['106']});
  strict.equal(shop.tempo.fill,undefined);
  strict.equal(shop.r.offer.targets[0].heroId,'106');
  strict.equal(shop.timing.level,false);
  strict.equal(shop.pace,undefined);
  const occupied=turn({pieces:[...field.slice(0,4),['105',null,1,644,512,97],fill]});
  strict.equal(occupied.tempo.fill.id,'106');
  strict.equal(occupied.tempo.fill.row,undefined);
  for(const inactive of [{combat:true},{rolling:true},{draft:true},{choices:['30009']}]){
    const t=turn(inactive);
    strict.equal(t.hud(),undefined);
    strict.equal(t.tempo.fill,undefined);
  }
}

{
  const rival={inferred:true,id:comp.compId,units:['101'],field:5,known:5,strong:3,copies:{101:3},side:1};
  const pressure=(round,observed)=>turn({round,rivals:[{...rival,observed}]});
  for(const [round,observed] of [['2-3','2-5'],['2-3','2-0'],['2-3','1-8'],['2-3','02-2'],
    ['2-3',''],['2-3',null],['','2-2'],['2-8','2-7'],['11-1','10-7'],['3-2','2-2']]){
    const {b,r,play,route}=pressure(round,observed);
    strict.equal(r.pressure,0,JSON.stringify([round,observed]));
    strict.equal(route.plan.byId.get('101').seen,0);
    strict.equal(P.odds(db,b,'101',1,2,2).others,0);
    strict.equal(play.layout.side,0);
    strict.deepEqual(T.scouts(E,b,r),[]);
  }
  const fresh=pressure('3-1','2-7');
  strict.equal(fresh.route.plan.byId.get('101').seen,3);
  strict.equal(fresh.play.layout.side,1);
  strict.equal(T.scouts(E,fresh.b,fresh.r).length,1);
  for(const copies of [{},{101:-3},{101:28},undefined]){
    const {b,r,route}=turn({rivals:[{...rival,observed:'2-2',copies}]});
    strict.equal(P.odds(db,b,'101',1,2,2).others,0);
    strict.equal(route.plan.byId.get('101').seen,0);
    strict.deepEqual(T.scouts(E,b,r)[0].overlap,[['101',0]]);
  }
  const aging=pressure('3-3','2-6');
  strict.ok(aging.r.pressure>0&&aging.r.pressure<fresh.r.pressure);
  strict.equal(aging.play.layout.side,0);
  strict.equal(E.age('10-1','9-7'),1);
  strict.equal(E.age('2-2','2-2'),0);
  strict.equal(E.competition(comp,[{id:comp.compId,units:[]}],'').length,1);
  console.log('PASS • scouting freshness agrees across competition, shop odds, pressure, positioning and AI context');
}

{
  const scout=(observed,known=5)=>({observed,field:5,known,strong:2,units:['201','202']});
  const rivals=[scout('2-1'),scout('2-2')];
  const risk={streak:0,economy:{hp:62},pieces:[...field,pair],rivals};
  const urgent=turn(risk);
  strict.equal(urgent.route.situation.behind,2);
  strict.deepEqual(urgent.pace,{kind:'roll',id:'101',star:2,max:3,keep:34,stabilize:true});
  strict.equal(urgent.tempo.roll.reserveGold,22);
  strict.match(urgent.tempo.why,/已看 2 家，2 家场面更强/);
  strict.equal(turn({...risk,economy:{hp:62,gold:38},prior:urgent.tempo.window}).timing.keep,34);
  const low=turn({...risk,economy:{hp:30},rivals:[]});
  strict.deepEqual([low.pace.kind,low.pace.max,low.pace.keep,low.pace.star],['roll',3,34,2]);
  for(const stale of [[],[scout('2-2')],[scout('1-6'),scout('1-5')],[scout('2-2',4),scout('2-2',3)],
    [scout('2-4'),scout('2-6')],[scout('2-2',13),scout('2-2',13)].map(t=>({...t,field:13}))]){
    const t=turn({...risk,rivals:stale});
    strict.equal(t.route.situation.danger,false);
    strict.equal(t.timing.max,0);
    strict.equal(t.timing.stabilize,undefined);
  }
  for(const pieces of [field,[...field,['101',4,0,496,650,98]],[...field,['101',4,1,496,650,81]]]){
    strict.equal(turn({...risk,pieces}).timing.max,0);
  }
  strict.equal(turn({...risk,shop:['101']}).timing.max,0);
  strict.equal(turn({...risk,rivals:[],history:[{round:'2-2',hp:74}]}).timing.max,3);
  strict.equal(turn({...risk,rivals:[],history:[{round:'1-6',hp:74}]}).timing.max,0);
  for(const state of [{economy:{hp:62,level:4}},{pieces:[...field.slice(0,4),['104',null,1,599,512,99],pair]}]){
    strict.equal(turn({...risk,...state}).route.situation.behind,0);
  }
  const crossed=turn({...risk,round:'2-5',rivals:[],history:[{round:'2-3',hp:74}]});
  strict.equal(crossed.route.situation.damage,12);
  strict.equal(crossed.route.plan.loss,12);
  strict.equal(crossed.play.money.pressure,true);
  strict.equal(turn({...risk,round:'2-5',rivals:[],history:[{round:'2-2',hp:74}]}).route.situation.damage,null);
}

{
  for(const [ids,limit] of [[['30009'],84],[['30009','30028'],83]]){
    const t=turn({shopComplete:true,economy:{gold:78,xp:[6,10],timer:18},augments:ids});
    const outlook=Outlook.build(db,t);
    strict.ok(outlook.next.includes('2-5 升 6')&&outlook.next.includes(limit+' 金'));
    strict.equal(t.timing.level,false);
  }
  const invested={augments:['30009'],streak:0,round:'2-5'};
  for(const selected of [{augments:['30009']},{augments:['20009']},{investmentGroup:true}]){
    const t=turn({...selected,economy:{hp:29,gold:79},shop:['107']});
    strict.deepEqual(t.pace,{kind:'bank',at:80});
    strict.equal(t.r.offer,null);
    strict.equal(t.timing.max,0);
    strict.equal(t.timing.level,false);
    strict.match(t.tempo.budget,/还差 1 金/);
  }
  strict.equal(turn({choices:['30009']}).b.funds.protect,0);
  strict.equal(T.funds({...db,set:18},invested).protect,0);
  strict.equal(T.funds({...db,hex:{'30009':'同 ID 不同强化'}},invested).protect,0);
  for(const [gold,cost,gap] of [[108,56,28],[81,28,27],[136,56,0]]){
    const t=turn({...invested,economy:{gold,xp:[0,cost]}});
    strict.deepEqual([t.tempo.upgrade.threshold,t.tempo.upgrade.gap,t.timing.level],[80+cost,gap,!gap]);
    strict.deepEqual([t.pace.kind,t.pace.at,t.pace.now],['level',80+cost,!gap]);
    if(gap){
      strict.match(t.tempo.action,/守住 80 金/);
      strict.ok(t.tempo.budget.includes('只剩 '+(gold-cost)+' 金'));
      strict.ok(t.tempo.why.includes('还差 '+gap+' 金'));
      strict.equal(t.timing.hold,true);
      strict.deepEqual(t.hud('先留钱，不刷新').pace,t.pace);
    }
  }
  const funds=T.funds(db,invested);
  for(const gold of [79,80,81,82,85]){
    const t=turn({...invested,economy:{gold},shop:['107']});
    strict.equal(!!t.r.offer?.budget,gold>=82);
    strict.equal(E.shopCost(gold,2,funds)?.left,gold>=82?gold-2:undefined);
  }
  strict.deepEqual([49,59,60,79,80,100].map(gold=>T.reward(gold,funds.protect)),[0,0,1,2,3,3]);
}

{
  // XP on the bar already includes instant grants. Only price and gain per
  // purchase affect the remaining cost, which rounds up to whole purchases.
  const options={round:'2-5',streak:0};
  for(const [augments,cost] of [[[],20],[['3008'],12],[['30028'],15],[['3008','30028'],9]]){
    const t=turn({...options,augments,economy:{gold:80}});
    strict.deepEqual([t.route.cost,t.tempo.upgrade.cost,t.pace.at,t.pace.now],[cost,cost,cost+50,true]);
    const protectedTurn=turn({...options,augments:[...augments,'30009'],economy:{gold:80+cost-1}});
    strict.equal(protectedTurn.timing.level,false);
    strict.equal(protectedTurn.tempo.upgrade.gap,1);
  }
  const both=T.funds(db,{augments:['30028','3008','3008']});
  strict.equal(T.levelCost([1,20],both),12);
  strict.equal(T.levelCost([19,20],both),3);
  for(const xp of [null,[],[-1,20],[20,20],[21,20],[0,201],[2.5,20]])strict.equal(T.levelCost(xp,both),null);
  const mismatch=T.funds({...db,hex:{'3008':'升级咯','30028':'同 ID 不同名称'}},{augments:['3008','30028']});
  strict.equal(T.levelCost([2,20],mismatch),20);
  strict.equal(turn({choices:['3008','30028']}).route.cost,20);
  for(const [augments,cap] of [[['30217'],70],[['1713'],100],[['30217','1713'],100],[['1713','30217'],100]]){
    const gold=cap-5;
    const t=turn({...options,augments,economy:{gold}});
    strict.deepEqual([t.b.funds.cap,t.tempo.saving,t.pace.kind,t.pace.at],[cap,cap,'save',cap]);
    strict.equal(E.shopCost(cap,1,t.b.funds).loss,1);
    strict.equal(E.shopCost(cap+1,1,t.b.funds).loss,0);
  }
  for(const augments of [['1003'],['1713','1003'],['1003','30217']]){
    const t=turn({...options,augments,streak:-3,economy:{gold:20}});
    strict.deepEqual([t.b.funds.cap,t.route.floor,t.route.cost,t.timing.level],[0,0,20,true]);
    strict.equal(t.tempo.saving,undefined);
    strict.doesNotMatch(t.tempo.action,/保利息|存到/);
    strict.equal(E.shopCost(20,1,t.b.funds).loss,0);
    strict.equal(turn({...options,augments,economy:{hp:29}}).route.floor,0);
  }
  const mix=turn({...options,augments:['1003','30009'],economy:{gold:79}});
  strict.deepEqual([mix.b.funds.cap,mix.route.floor,mix.pace.kind,mix.pace.at],[0,80,'bank',80]);
}
console.log('PASS • conditional level previews, fresh scouting, verified pairs, investment floor, XP and interest modifiers');

// Explanations use the checked public reason and the current snapshot only.
// Previews are deliberately separate from ownership and marking permissions.
function expanded(t,view={}){
  const {title='',reason='',progress}=view;
  const line=title||t.play.immediate;
  const result=P.brief(db,t,{line,hud:t.hud(title),watchIds:t.play.transition.find,
    phase:reason?'AI 已复核':progress?.phase||'本地判断',...view});
  for(const [key,n] of Object.entries({phase:14,scene:22,why:130,compare:70,next:96})){
    strict.equal(typeof result[key],'string',key);
    strict.ok([...result[key]].length<=n,key+' '+result[key]);
  }
  strict.ok(result.why&&result.next,JSON.stringify(result));
  strict.ok(!result.compare||result.compare!==result.why&&result.compare!==result.next);
  return result;
}

{
  const noSpend={economy:{hp:30,gold:0},streak:0};
  for(const pieces of [field,[],[...field,['101',4,0,496,650,98]],[...field,['101',4,1,496,650,81]]]){
    const t=turn({...noSpend,pieces}),detail=expanded(t);
    strict.match(t.play.immediate,pieces.length?/调站位.*暂不 D/:/核对棋盘.*暂不 D/);
    strict.deepEqual([t.timing.max,t.timing.level,t.r.offer],[0,false,null]);
    strict.match(detail.compare,/0 金.*不够付费刷新/);
    strict.doesNotMatch(t.play.memory+JSON.stringify(detail),/对子|补两星|免费刷新|合 2 星/);
    strict.doesNotMatch(detail.compare,/血量偏低/);
    if(!pieces.length){
      strict.match(detail.why,/没读清场上弈子/);
      strict.doesNotMatch(t.play.adjustment+t.play.memory,/前排|后排|现有牌/);
    }
  }
  const held=turn({...noSpend,pieces:[...field,pair]});
  strict.match(held.tempo.action,/留住对子.*暂不 D/);
  strict.match(expanded(held).next,/弈子1再来一张可合 2 星/);
  strict.equal(held.timing.max,0);
  const safe=turn({pieces:field,economy:{gold:40,hp:30},streak:0});
  strict.doesNotMatch(safe.tempo.budget,/不够付费刷新|现有对子/);
  strict.equal(safe.timing.max,0);
}
{
  const b={pieces:[...field,fill,pair],streak:0,round:'2-5'};
  const burst=turn({...b,economy:{hp:30,gold:40}});
  strict.deepEqual([burst.timing.max,burst.timing.keep],[3,34]);
  const stopped=turn({...b,economy:{hp:30,gold:34},prior:burst.tempo.window});
  const detail=expanded(stopped);
  strict.equal(stopped.play.immediate,'这轮停 D');
  strict.equal(stopped.pace.kind,'done');
  strict.deepEqual(stopped.hud('先留钱，不刷新').pace,stopped.pace);
  strict.equal(stopped.hud('升到 6 级 · 约 20 金')?.pace,undefined);
  strict.equal(turn({...b,shop:['101'],economy:{hp:30,gold:34},prior:burst.tempo.window})
    .hud('先留钱，不刷新')?.pace,undefined);
  strict.deepEqual([stopped.tempo.fill,stopped.timing.fill,stopped.timing.max],[undefined,undefined,0]);
  strict.match(detail.why,/停手线.*34 金/);
  strict.match(detail.compare,/再 D 一次.*32 金/);
  strict.match(detail.next,/不再搜.*自然来牌.*下轮/);
  strict.doesNotMatch(stopped.tempo.next+detail.next,/升 6|补弈子6|合 2 星/);
  for(const gold of [0,5,9,10]){
    const lost=turn({...b,streak:-2,economy:{hp:65,gold}});
    const why=expanded(lost).why;
    if(gold<10){
      strict.equal(lost.timing.saving,10);
      strict.match(why,/攒到 10 金.*第一档利息/);
      strict.doesNotMatch(lost.play.memory+why,/保住?利息/);
    }else{
      strict.match(why,/保住利息/);
      strict.equal(lost.timing.saving,20);
    }
  }
}
{
  for(const evidence of [{augments:['30009']},{investmentGroup:true}]){
    const protectedTurn=gold=>turn({...evidence,round:'2-5',streak:3,economy:{gold},pieces:field});
    const short=protectedTurn(67),guarded=protectedTurn(87);
    const shortDetail=expanded(short),guardedDetail=expanded(guarded);
    const progress=P.reviewProgress(db,short,{stage:'tempo',details:{keep:80}});
    strict.match(short.tempo.action,/存到 80 金/);
    strict.match(shortDetail.next,/暂不买牌、升级或付费刷新/);
    strict.doesNotMatch(short.play.memory+short.play.adjustment+shortDetail.next+progress.compare,
      /(?:都留|保留|守住) 80 金|免费刷新|现有牌/);
    strict.match(progress.compare,/存到 80 金/);
    strict.match(guardedDetail.why,/只剩 67 金.*还差 13 金/);
    strict.match(guardedDetail.next,/最多可花 7 金/);
    strict.equal(guarded.play.memory.split(guarded.tempo.budget).length,2);
    strict.match(guarded.play.memory,/3 连胜/);
    strict.deepEqual([guarded.tempo.upgrade.threshold,guarded.timing.level,guarded.timing.max],[100,false,0]);
    strict.equal(protectedTurn(100).timing.level,true);
    strict.match(expanded(protectedTurn(80)).next,/没有可花的余钱/);
    strict.doesNotMatch(protectedTurn(0).play.memory,/0 次永久刷新|免费刷新/);
  }
  console.log('PASS • low-health evidence, no-spend guidance, investment thresholds and concise turn memory');
}

{
  const opening=expanded(turn({economy:{gold:0},streak:null,pieces:[]}));
  strict.equal(opening.scene,'5级 · 88血 · 0金');
  strict.match(opening.why,/还差 18 经验/);
  strict.match(opening.compare,/20 金/);
  strict.match(opening.next,/2-5 暂缓升 6/);
  strict.doesNotMatch(JSON.stringify(opening),/9 级|70 金|对手|同行|连胜|连败/);
  const ready=expanded(turn());
  strict.equal(ready.scene,'5级 · 88血 · 40金 · 3连胜');
  strict.match(ready.why,/备战席第 3 格.*弈子6/);
  strict.match(ready.compare,/剩 20 金.*少 2 金利息/);
  strict.match(ready.next,/2-5.*升 6.*弈子6/);
  const lost=expanded(turn({streak:-3}));
  strict.match(lost.scene,/3连败/);
  strict.match(lost.next,/2-5 暂缓升 6/);
  strict.doesNotMatch(lost.next,/弈子6|保连胜/);
  strict.ok(T.scene({economy:{level:11,levelHeld:true,hp:100,gold:999},streak:-30}).length<=22);
  strict.equal(T.scene({economy:{level:-1,hp:null,gold:NaN},streak:31}),'');
  const xp=expanded(turn({economy:{xp:null}}));
  strict.match(xp.why,/经验没读清/);
  strict.doesNotMatch(xp.compare,/升一级要/);
  const noGold=expanded(turn({economy:{gold:null}}));
  strict.match(noGold.why,/金币没读清/);
  strict.doesNotMatch(noGold.scene+noGold.next,/金.*金|升 6 级后/);
  const noBench=expanded(turn({pieces:[...field,['106',2,1,379,650,81]]}));
  strict.doesNotMatch(noBench.why+noBench.next,/第 3 格|补弈子6/);
  const expired=expanded(turn({rivals:[{observed:'2-5',inferred:true,id:comp.compId,field:5,known:5,strong:5,units:['101']}]}));
  strict.doesNotMatch(expired.why+expired.compare,/同行|侦察到/);
}
{
  const current=turn({shop:['101'],pieces:[...field,pair]});
  const title='拿下弈子1 · 2 金',reason='主力优先，买了能合两星。';
  const bought=expanded(current,{title,reason,shopHero:'101'});
  strict.equal(bought.why,reason);
  strict.equal(bought.phase,'AI 已复核');
  strict.match(bought.compare,/买后剩 38 金.*少 1 金利息/);
  strict.match(bought.next,/买后.*弈子1.*2 星/);
  const denied=expanded(current,{title:'先留钱，不刷新',reason:'留住本轮利息。'});
  strict.doesNotMatch(denied.next,/买后|升 6 级后/);
  const small=turn({streak:0,economy:{hp:30},pieces:[...field,pair]});
  const roll=expanded(small,{title:'最多 D 1 次找弈子1 · 38 金停',reason:'前排差一张合星。'});
  strict.match(roll.compare,/2 金刷新/);
  strict.match(roll.next,/弈子1.*38 金停/);
  strict.doesNotMatch(JSON.stringify(roll),/34 金停/);
  const seen=observed=>({observed,field:5,known:5,strong:2,units:['201','202']});
  const behind=expanded(turn({streak:0,economy:{hp:62},pieces:[...field,pair],rivals:[seen('2-1'),seen('2-2')]}));
  strict.match(behind.why,/侦察到的 2 家.*2 家.*领先.*只差一张/);
  const bank=expanded(turn({investmentGroup:true,economy:{gold:67},shop:['107']}));
  strict.match(bank.why,/还差 13 金.*1 次永久刷新/);
  strict.match(bank.compare,/80 金.*3 次.*多 2 次/);
  strict.doesNotMatch(bank.next,/升级后|买后/);
  const toggle=expanded(turn({economy:{gold:81},augments:['30009']}));
  strict.match(toggle.why,/只剩 61 金.*还差 19 金/);
  strict.match(toggle.next,/超过 80 金/);
  const granted=expanded(turn({augments:['3008','30028']}));
  strict.match(granted.compare,/升一级要 9 金/);
  strict.doesNotMatch(expanded(turn({augments:['1003']})).compare,/少 \d+ 金利息/);
}
{
  const current=turn({shop:['106'],pieces:field});
  const details={name:'弈子6',cost:2,left:38,interest:3};
  const progress=P.reviewProgress(db,current,{stage:'purchase',details});
  strict.match(progress.compare,/试买弈子6.*38 金.*3 金利息/);
  strict.equal(expanded(current,{progress,shopHero:'106'}).compare,progress.compare);
  for(const state of [{shop:[]},{shop:['107']},{shop:['106'],economy:{gold:39}},
    {shop:['106'],augments:['30009']},{shop:['106'],augments:['1003']}]){
    strict.equal(P.reviewProgress(db,turn(state),{stage:'purchase',details}),undefined);
  }
  strict.equal(P.reviewProgress(db,current,{stage:'purchase',details:{...details,name:'过时来牌'}}),undefined);
  strict.equal(P.reviewProgress(db,current,{stage:'unrecognized',details}),undefined);
  strict.match(P.reviewProgress(db,turn(),{stage:'tempo',details:{next:'2-5'}}).compare,/2-5/);
  strict.doesNotMatch(P.reviewProgress(db,turn(),{stage:'tempo',details:{next:'9-5'}}).compare,/9-5/);
  const waiting=P.reviewProgress(db,current,{stage:'compared',details:{name:comp.name,
    count:1,matched:current.r.matched.length,reserve:40}});
  strict.match(waiting.compare,/持有 5 名.*留 40 金/);
  for(const inactive of [{combat:true},{rolling:true}])
    strict.doesNotMatch(JSON.stringify(expanded(turn({...inactive,shop:['106']}))),/买后|试买|现在升一级/);
  const sample=turn();
  sample.quest={dynamic:true,met:true,ready:false,detail:'已达到要求，等结算。',returnHint:'先留吉格斯，确认解锁后再换回'};
  strict.match(expanded(sample).next,/吉格斯.*确认解锁/);
  sample.quest=null;
  const prior=expanded(sample,{trial:{why:'补齐后可达标。',next:'只作试算，到手后再核对位置'},shopHero:'106'});
  strict.doesNotMatch(prior.compare+prior.next,/买后|已到手/);
}
{
  const transfer=turn({pieces:[...field.slice(0,4),fill]});
  const changed=expanded(transfer);
  strict.match(changed.why,/开 2护卫/);
  strict.match(changed.compare,/备战席第 3 格.*弈子6.*1 星/);
  const sale=turn({shop:['107'],pieces:field});
  sale.context={buyable:[]};
  sale.r.offer=null;
  sale.quest={dynamic:true,ready:false,detail:'只有候选牌，还不能换。',
    projection:{best:{complete:true,fits:true,missing:['107'],adds:[],remove:['101'],affordable:false}}};
  const preview=expanded(sale,{shopHero:'107'});
  strict.match(preview.next,/等弈子7到手/);
  strict.doesNotMatch(JSON.stringify(preview),/买后|试换下/);
  const offer=turn({choices:['30009']});
  offer.picks=[{id:'30009',i:0,name:'投资++',score:4,why:'前期补经济'}];
  const choice=expanded(offer,{choosing:true});
  strict.match(choice.next,/如果选了投资/);
  strict.doesNotMatch(choice.why,/已选|还差.*金/);
  const ramp={at:'2-5',round:'2-3',streak:3,goal:6,fill:'106'};
  const changedPace=expanded(turn({round:'2-5',streak:0,priorTurns:[ramp]}));
  strict.match(changedPace.why,/连胜已断/);
  strict.doesNotMatch(changedPace.next,/保连胜/);
  const confirmed=expanded(turn({augments:['30009'],economy:{gold:65}}),{
    title:'先留钱，不刷新',reason:'先完成投资，给后续刷新留下空间。'});
  strict.equal(confirmed.why,'先完成投资，给后续刷新留下空间。');
  strict.match(confirmed.compare,/80 金/);
  const guarded=turn({augments:['30009'],economy:{gold:108,xp:[0,56]}});
  const progress=P.reviewProgress(db,guarded,{stage:'tempo',details:{keep:80}});
  strict.match(progress.compare,/守住 80 金.*还差 28 金/);
  strict.equal(P.reviewProgress(db,guarded,{stage:'purchase',details:{name:'未知目标',cost:2,left:106,interest:5}}),undefined);
  const longest='核对余钱与补位。'.repeat(16)+'好。';
  strict.equal(expanded(turn(),{title:'先留钱，不刷新',reason:longest}).why,longest);
}
console.log('PASS • current-turn brief, real XP and bench costs, validated progress, public explanations and stop conditions');
