'use strict';
const assert=require('node:assert/strict');
const Mains=require('../ui/mains'),LockOffer=require('../ui/lock-offer');

// Two teams from a synthetic patch. Neither a player's records nor a live
// provider are needed to exercise the exact Mains → LockOffer contract.
function sample(){
  const heroes=Array.from('甲乙丙丁戊己庚辛壬癸子丑',(name,i)=>({id:String(i+1),name,price:2,traits:[]}));
  function team(compId,ids){
    return {compId,name:'阵容'+compId,traits:[],sampleCount:300,top4Rate:50,topRate:15,avgPlacement:4.5,
      heroes:ids.map((n,i)=>({heroId:String(n),heroName:heroes[n-1].name,isCarry:i===0,isCore:i<3,
        isSubCarry:i===1,heroType:0,price:2})),
      conditions:[],equips:[{heroId:String(ids[0]),equipId:'20'}],augments:['通用经济']};
  }
  const a=team('71',[1,2,3,4,5,6,7,8]),z=team('72',[9,10,11,12,5,6,7,8]);
  const db={set:28,version:'28.3a',heroes,comps:[a,z],traits:[],
    items:[{id:'20',type:'成型装备',name:'圆盾',synthesis1:'21',synthesis2:'22'},
      {id:'21',type:'散件',name:'铁片'},{id:'22',type:'散件',name:'木片'}],
    hex:{31:'专属舞步',32:'通用经济'},augments:[{id:'31',name:'专属舞步'},{id:'32',name:'通用经济'}]};
  const b={round:'4-2',economy:{level:7,gold:32,hp:72,timer:25},goal:'balance',
    pieces:[['1',null,2,98,180,96],['2',null,1,152,180,93],['3',null,1,230,180,94],['4',2,1,201,321,97]],
    units:['1','2','3','4'],shop:[],traits:{},items:['20'],observedItems:['20'],
    augments:[],observedAugments:[],choices:[],rivals:[],tasks:{}};
  const rows=Mains.decide(db,b,db.comps).rows;
  const offer=()=>LockOffer.propose(db,b,rows);
  return {a,z,db,b,rows,offer};
}

{
  const {db,b,rows,offer}=sample(),before=JSON.stringify({db,b,rows});
  const out=offer();
  assert.deepEqual(Object.keys(out).sort(),['detail','id','name','reason','signature']);
  assert.equal(out.id,'71');
  assert.equal(out.name,'阵容71');
  assert.ok(out.reason.length<=24);
  assert.match(out.reason,/甲 2 星.*4\/8/);
  assert.match(out.detail,/圆盾.*甲.*戊、己/);
  assert.equal(JSON.stringify({db,b,rows}),before);
  b.round='4-3';b.shop=['5','6','1'];b.economy.gold=66;b.economy.timer=16;
  b.units.reverse();b.pieces.reverse();b.pieces[0][1]=6;
  assert.deepEqual(offer(),out);
  b.pieces.push(['2',4,1,260,321,95]);
  assert.deepEqual(offer(),out);
  b.units.push('5');b.pieces.push(['5',5,1,330,321,95]);
  assert.notEqual(offer().signature,out.signature);
  assert.match(offer().detail,/己、庚/);
}

function reject(label,change){
  const s=sample();
  change(s);
  assert.equal(s.offer(),null,label);
}
reject('no alternative',({rows})=>rows.pop());
reject('close scores',({rows})=>rows[1].score=rows[0].score-.05);
reject('a higher-scoring third candidate',({rows})=>rows.push({...rows[1],score:rows[0].score+.2}));
reject('locked',({b})=>b.lock='71');
for(const flag of ['combat','rolling','draft','manual','previewOnly'])reject(flag,({b})=>b[flag]=true);
reject('unreadable identity',({b})=>b.pieces[0][5]=81);
reject('missing star',({b})=>b.pieces[0][2]=0);
reject('duplicate coordinate',({b})=>b.pieces[0][3]=b.pieces[1][3]);
reject('duplicate bench slot',({b})=>b.pieces.push(['',2,0,0,0,0]));
reject('duplicate hero is not an extra member',({b})=>b.pieces[3][0]='2');
reject('shop and typed ID are not an owned carry',({b})=>{b.pieces.shift();b.shop=['1'];});
reject('positions need a matching ownership ID',({b})=>b.units.shift());
reject('a bench by itself is insufficient',({b})=>b.pieces.forEach((p,i)=>p[1]=i));
reject('another carry',({a})=>a.heroes[2].isCarry=true);
reject('no primary carry',({a})=>a.heroes[0].isCarry=false);
reject('name from another season',({a})=>a.heroes[0].heroName='旧形态');
reject('ambiguous member ID',({db})=>db.heroes.push({...db.heroes[0],name:'另一形态'}));
reject('ambiguous item ID',({db})=>db.items.push({...db.items[0],name:'另一个盾'}));
reject('carry blocked',({b})=>b.tasks['1']={blocked:true,ready:true});
reject('unresolved carry task',({b})=>b.tasks['1']={ready:false});
reject('unfinished support unlock',({db})=>db.heroes[4].unlock='完成任务后解锁');
reject('shop sighting cannot unlock a missing member',({b})=>{
  b.shop=['5'];b.tasks['5']={ready:true,reading:{id:'5',done:true,source:'seen'}};
});
reject('manual confirmation is not a task record',({b})=>{
  b.confirmed=['5'];b.tasks['5']={ready:true,marked:true};
});
reject('two recent rivals sharing the carry',({b})=>{
  b.rivals=Array.from({length:2},()=>({units:['1'],observed:'4-1',inferred:true}));
});
reject('known pressure',({rows})=>rows[0].pressure=1.5);
reject('no observed inventory',({b})=>delete b.observedItems);
reject('observed item no longer owned',({b})=>b.items=[]);
reject('components do not make a completed item',({b})=>b.items=b.observedItems=['21','22']);
reject('a component listed as a recommended item',({b,a})=>{
  a.equips[0].equipId='21';b.items=b.observedItems=['21'];
});
reject('recommendation for another holder',({a})=>a.equips[0].heroId='2');
reject('a prior or popular score cannot decide a shared roster',({z,a,rows})=>{
  z.heroes=structuredClone(a.heroes);rows[0].score=999;
});
reject('a lower count can still have higher coverage',({z,a,rows})=>{
  z.heroes=structuredClone(a.heroes.slice(0,3));rows[0].score=999;
});
reject('generic popular augment is not a dedicated condition',({b})=>{
  b.items=[];b.observedAugments=b.augments=['32'];
});
reject('candidate is not selected',({a,b})=>{a.conditions=[{type:'hex',value:'31'}];b.choices=['31'];});
reject('missing automatic confirmation',({a,b})=>{
  a.conditions=[{type:'hex',value:'31'}];b.augments=['31'];delete b.observedAugments;
});
reject('manual selection does not match observed subset',({a,b})=>{
  a.conditions=[{type:'hex',value:'31'}];b.augments=['31','32'];b.observedAugments=['32'];
});
reject('observed choice not retained',({a,b})=>{
  a.conditions=[{type:'hex',value:'31'}];b.observedAugments=['31'];b.augments=[];
});
reject('unconfirmed icon group',({a,b})=>{
  a.conditions=[{type:'hex',value:'31'}];b.observedAugments=b.augments=['31'];b.uncertainHex=[['31','32']];
});
reject('augment ID and name disagree',({db,a,b})=>{
  a.conditions=[{type:'hex',value:'31'}];b.observedAugments=b.augments=['31'];db.hex[31]='旧名';
});
{
  const {a,b,rows,db,offer}=sample();
  b.pieces[0][2]=1;
  assert.ok(offer(),'a second core is a real commitment, not an extra carry');
  a.heroes.slice(1).forEach(h=>{h.isCore=false;h.isSubCarry=false;});
  assert.equal(offer(),null);
  b.pieces[0][2]=2;b.pieces[0][1]=3;
  assert.ok(offer(),'a verified carry on the bench can still be counted');
  const vm=require('node:vm'),context={Engine:require('../ui/engine')};
  vm.runInNewContext(require('node:fs').readFileSync(require.resolve('../ui/lock-offer'),'utf8'),context);
  assert.equal(context.LockOffer.propose(db,b,rows).signature,offer().signature);
}
{
  const {db,b,a,offer}=sample();
  b.tasks['5']={ready:true,reading:{id:'5',done:true,source:'panel'}};
  b.rivals=[{units:['1'],observed:'2-1',inferred:true},{units:['1'],observed:'4-3',inferred:true}];
  b.items=[];a.conditions=[{type:'hex',value:'31'}];b.augments=b.observedAugments=['31'];
  assert.match(offer().detail,/专属舞步/);
  b.tasks['5'].reading.stale=true;
  assert.equal(offer(),null);
  b.tasks={};a.compId='mine-choice';a.imported=true;
  a.archive={id:a.compId,set:db.set,carry:'1',units:a.heroes.map(h=>[h.heroId,h.heroName])};
  a.conditions=[];b.items=['20'];db.comps.shift();
  assert.equal(offer().id,a.compId);
  a.archive.set--;
  assert.equal(offer(),null);
  a.archive.set++;a.compId=a.archive.id='mine-current';
  assert.equal(offer(),null);
}
