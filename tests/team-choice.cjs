'use strict';
const assert=require('node:assert/strict');
const {candidate,tracker}=require('../ui/team-choice');
const T=require('../ui/tempo');

{
  const data={set:25,hex:{A:'甲',B:'乙',C:'丙'}};
  const seen=T.tracker();
  const read=(icons=[],picked=[],extra={})=>seen.observe(data,{round:'3-2',match:true,augmentIcons:icons,picked,...extra});
  seen.choose('A');
  assert.deepEqual(seen.observed(),[]);
  read([['A','B']]);read([['A','B']]);
  assert.deepEqual(seen.observed(),[]);
  read([['A']]);read([['A']]);
  assert.deepEqual(seen.observed(),['A']);
  seen.remove('A');read([['A']]);read([['A']]);
  assert.deepEqual(seen.observed(),[]);
  read([],[],{choices:['B','C']});
  assert.deepEqual(seen.observed(),[]);
  read([['B','C']]);read([['B','C']]);
  assert.deepEqual(seen.observed(),[]);
  read([],['C']);read([],['C']);
  assert.deepEqual(seen.observed(),['C']);
  seen.observed().push('B');
  assert.deepEqual(seen.observed(),['C']);
  data.set++;
  read();
  assert.deepEqual(seen.observed(),[]);
}
{
  const store=tracker(),raw={kind:'switch',id:'72',facts:'old-71-new-72',key:'proof1',round:'4-2'};
  const a=store.update(raw);
  assert.equal(store.update(raw).token,a.token);
  store.visible(a.token);
  assert.equal(store.answer(a.token,{...raw,key:'outdated'}),null);
  const updated=store.update({...raw,key:'proof2'});
  assert.notEqual(updated.token,a.token);
  assert.equal(store.answer(a.token,updated),null);
  assert.equal(store.answer(updated.token,null),null);
  assert.equal(store.answer(updated.token,updated).id,'72');
  assert.equal(store.answer(updated.token,updated),null);
  assert.equal(store.update(raw),null);
  assert.equal(store.update({...raw,facts:'another-piece'}),null);
  assert.ok(store.update({...raw,round:'4-3',facts:'new-strong-evidence'}));
  assert.equal(store.update({...raw,round:'5-1'}),null);
  store.reset();
  const next=store.update(raw);
  assert.notEqual(next.token,a.token);
  store.clear();
  assert.equal(store.answer(next.token,next),null);
  const later=store.update({...raw,round:'4-3'});
  assert.ok(later,'a hidden proposal does not count as a reminder');
  store.visible(later.token);
  store.update(null);
  assert.equal(store.update({...raw,round:'4-5'}),null);
  assert.ok(store.update({...raw,round:'4-5',facts:'second-carry'}));
}
{
  const mk=(compId,lead)=>({compId,name:'阵容 '+compId,conditions:[],heroes:[
    {heroId:lead,heroName:lead,isCarry:true},{heroId:'16',heroName:'同伴'}]});
  const old=mk('A','21'),other=mk('B','22');
  const db={set:25,version:'25.1a',comps:[old,other],items:[],heroes:[]};
  const b={round:'3-2',goal:'safe',lock:'A',shopComplete:true,shop:[],units:['16','22'],pieces:[],
    tasks:{21:{blocked:true}},economy:{level:6,hp:70,gold:40},funds:{protect:0},augments:[]};
  const rows=db.comps.map(c=>({c,pressure:0,required:[]}));
  const current=(changes={},flags={})=>candidate(db,{...b,...changes},rows,{seconds:18,live:true,...flags});
  const offer=current();
  assert.equal(offer.id,'B');assert.equal(offer.kind,'switch');
  for(const flags of [{manual:true},{live:false},{seconds:8},{seconds:null},{priority:true},
    {quest:{ready:false}},{quest:{ready:true,recovery:true}},{quest:{ready:true,transfer:{}}}]){
    assert.equal(current({},flags),null,JSON.stringify(flags));
  }
  for(const changes of [{round:null},{combat:true},{draft:true},{rolling:true},{choices:['34']},{shopComplete:false},
    {funds:{checking:true}},{economy:{...b.economy,gold:null}},{tasks:{}},{economy:{...b.economy,levelHeld:true}}]){
    assert.equal(current(changes),null,JSON.stringify(changes));
  }
  const differentGold=current({economy:{...b.economy,gold:38}});
  assert.equal(differentGold.facts,offer.facts);
  assert.notEqual(differentGold.key,offer.key);
  assert.notEqual(current({funds:{protect:80}}).key,offer.key);
  assert.notEqual(current({round:'3-3'}).key,offer.key);
  const marked={...b.tasks,'19':{marked:true,ready:true}};
  other.heroes.push({heroId:'19',heroName:'额外成员'});
  assert.equal(current({tasks:marked}),null);
  marked['19'].reading={done:true,stale:true};
  assert.equal(current({tasks:marked}),null);
  marked['19'].reading.stale=false;
  assert.equal(current({tasks:marked}),null);
  Object.assign(marked['19'].reading,{source:'panel',id:'19'});
  assert.ok(current({tasks:marked}));
  other.heroes.pop();
  other.conditions=[{type:'hex',value:'31'}];
  assert.equal(current({augments:['31']}),null);
  assert.ok(current({augments:['31'],observedAugments:['31']}));
}
console.log('PASS • 锁阵与变阵确认、手动强化隔离、有效期和忽略去重');
