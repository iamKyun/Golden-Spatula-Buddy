'use strict';
// A synthetic second season deliberately reuses both display names and IDs.
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const R=require('../ui/season-rules'),E=require('../ui/engine'),S=require('../ui/synergy');
const P=require('../ui/playbook'),T=require('../ui/tempo');
const {db,turn}=require('./rounds.cjs');
const source=require('../src-tauri/season-rules.json');
for(const [season,r] of Object.entries(source)){
  assert.ok(/^[1-9]\d*$/.test(season));
  assert.equal(typeof r.plans,'boolean');
  const tags=[...r.traits.stars,...r.traits.extraEvidence];
  assert.ok(tags.every(x=>typeof x==='string'&&x.trim()));
  assert.equal(new Set(tags).size,tags.length);
  for(const rows of Object.values(r.economy)){
    assert.equal(rows.length,new Set(rows.map(a=>a.id)).size);
    assert.ok(rows.every(a=>/^\d+$/.test(a.id)&&a.name&&Number.isInteger(a.value)&&a.value>=0));
  }
  for(const [cost,rgb] of Object.entries(r.pcShopColors||{})){
    assert.match(cost,/^[1-9]\d*$/);
    assert.ok(Array.isArray(rgb)&&rgb.length===3&&rgb.every(c=>Number.isInteger(c)&&c>=0&&c<=255));
  }
  if(!r.shop)continue;
  const {copies,types,rates,patch,source:label}=r.shop;
  assert.ok(patch.startsWith(season+'.')&&label.includes(patch));
  for(const list of [copies,types]){
    assert.equal(list.length,5);
    assert.ok(list.every(n=>Number.isInteger(n)&&n>=1));
  }
  for(const [level,row] of Object.entries(rates)){
    assert.ok(+level>=1&&+level<=10);
    assert.equal(row.length,copies.length);
    assert.ok(row.every(n=>Number.isInteger(n)&&n>=0));
    assert.equal(row.reduce((n,x)=>n+x),100);
  }
}
assert.ok(Object.isFrozen(R.shop(db).rates[8]));
assert.deepEqual(E.shopRates(db,8),[15,20,32,30,3]);
for(const version of ['19.2','19.2e','19.2Z'])assert.equal(R.shop({...db,version}),source['19'].shop);
for(const version of ['19.21','19.3','19.2old',19.2,null])assert.equal(E.shopRates({...db,version},8),undefined);
for(const invalid of ['0','2|1','2|2','2|3|','+1','-1','1|02','256',null,2,''])assert.deepEqual(R.tiers(invalid),[]);
assert.deepEqual(R.tiers('1|2|5'),[1,2,5]);
const art={...db,heroes:[{id:'a',traits:['K/DA','合奏','唯一','错档']},{id:'b',traits:['K/DA','合奏','错档']}],
  traits:[{name:'K/DA',numList:'3|5'},{name:'合奏',numList:'2|3'},{name:'唯一',numList:'1'},{name:'错档',numList:'2|2'}]};
const squad=['a','a','b'];
assert.deepEqual(S.activeTraits(art,squad,{a:2,b:1}),['K/DA']);
const level={shop:[],units:['a','b'],economy:{level:2},choices:[],tasks:{},traits:{},pieces:[
  ['a',null,2,200,200,99],['b',1,1,0,0,99]]};
const opening=c=>P.swaps(c,level,{c:{heroes:[{heroId:'a'},{heroId:'b'}]}},null,[],[]).breakpoint;
assert.deepEqual(opening(art).gains,['3K/DA']);
const low=turn('pair',{shopComplete:true,hp:13,gold:12});
assert.ok(low.timing.pair_reserve);
for(const extra of [{uncertainHex:[['1003']]},{investmentGroup:true},{augments:['1003']}]){
  // The missing name in this library bars an effect. It cannot grant an exception either.
  const risky=turn('pair',{shopComplete:true,hp:13,gold:12,...extra});
  assert.equal(risky.timing.pair_reserve,undefined);
}
const preview=turn('pair',{shopComplete:true});
assert.ok(P.planChoices(db,preview));
const screen={match:true,round:'2-3',augmentIcons:[['20009','30009']]};
const tracker=T.tracker();
tracker.observe(db,screen);tracker.observe(db,screen);
assert.equal(tracker.values(screen.round).investmentGroup,true);
for(const set of [20,'19',null,0,undefined]){
  const other={...art,set,plans:true};
  assert.deepEqual(S.activeTraits(other,squad,{a:2,b:1}),['合奏']);
  assert.deepEqual(opening(other).gains,['2合奏']);
  assert.equal(R.shop(other),undefined);
  assert.equal(P.planChoices(other,preview),undefined);
  assert.equal(T.funds(other,{augments:['30009'],investmentGroup:true}).protect,0);
  assert.equal(R.pairRisk(other,['30009']),false);
  tracker.observe(other,screen);tracker.observe(other,screen);
  assert.equal(tracker.values(screen.round).investmentGroup,false);
  assert.equal(tracker.values(screen.round).checkingInvestment,false);
}
const missing={...db,hex:{'20009':'同编号其他强化','30009':'投资++'}};
assert.equal(T.funds(missing,{investmentGroup:true}).protect,0);
assert.equal(T.funds(missing,{augments:['20009']}).protect,0);
assert.equal(R.pairRisk(missing,['20009']),true);
assert.equal(T.funds(missing,{augments:['30009']}).protect,80);
const forms={set:19,heroes:[{id:'5550',name:'阿卡丽·K/DA',price:5},{id:'5551',name:'阿卡丽·真实伤害',price:5}]};
assert.equal(R.opposite(forms,'5550'),'5551');
assert.equal(R.opposite(forms,'5551'),'5550');
assert.equal(R.opposite({...forms,set:20},'5550'),'');
assert.equal(R.opposite({set:19,heroes:[forms.heroes[0],{id:'5551',name:'其他'}]},'5550'),'');
assert.equal(R.formConflict(forms,['5550','5550']),'');
assert.match(R.formConflict(forms,['5550','5551']),/不能同时上场/);

// A complete render or one surviving bar can include a copy. Preserve
// occupancy, recognition evidence for other cards, and real bench slots.
const player={...forms,heroes:[{id:'7560',name:'洛',price:7},{id:'4561',name:'梅尔',price:4}]};
const actor=(name,x,slot=null)=>({name,x,y:550,slot,star:1,confidence:99});
const crop=[actor('7560',400),actor('7560',475),actor('4561',550),actor('4561',625)];
const owned={units:['7560','4561'],pieces:E.readPieces(player,crop)};
assert.equal(owned.pieces.length,4);
assert.deepEqual(owned.pieces[0],['',null,1,400,550,0]);
assert.equal(E.verifiedStar(owned.pieces[0],owned),null);
assert.equal(E.mergeStar(owned,'7560'),0);
assert.equal(E.mergeStar(owned,'4561'),2);
assert.equal(crop[0].name,'7560');
assert.equal(R.fieldCopy(player,crop[0]),true);
assert.equal(R.fieldCopy({...player,set:20},crop[0]),false);
assert.equal(R.fieldCopy({...player,heroes:[{id:'7560',name:'其他'}]},crop[0]),false);
const bench=[actor('7560',350,0),actor('7560',425,1)];
assert.equal(E.mergeStar({...owned,pieces:E.readPieces(player,bench)},'7560'),2);
assert.equal(E.mergeStar({...owned,pieces:E.readPieces(player,[crop[0],bench[1]])},'7560'),0);
assert.equal(E.mergeStar({...owned,pieces:E.readPieces({...player,set:20},crop)},'7560'),2);

// Exercise the WebView branch with an independent, invented rule set.
const custom=structuredClone(source['19']);
custom.economy.reserve.forEach(r=>{r.value=70;});
custom.traits={stars:['合奏'],extraEvidence:['K/DA']};
const sandbox=vm.createContext({__BUDDY_RULES__:{900:custom}});
for(const js of ['season-rules','tempo'])vm.runInContext(fs.readFileSync(require.resolve('../ui/'+js+'.js'),'utf8'),sandbox);
const synthetic={...art,set:900};
assert.equal(sandbox.Tempo.funds(synthetic,{investmentGroup:true}).protect,70);
assert.equal(sandbox.Tempo.reward(80,70),2);
assert.equal(sandbox.SeasonRules.traitWeight(synthetic,'合奏',3),3);
assert.equal(sandbox.SeasonRules.traitWeight(synthetic,'K/DA',3),0);
assert.equal(sandbox.SeasonRules.supportsPlans(synthetic),true);
assert.equal(sandbox.SeasonRules.supportsPlans(db),false);
console.log('PASS • 赛季切换、补丁概率表、星级与人数、图标同名和投资规则隔离');
