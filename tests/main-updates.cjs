'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const Engine=require('../ui/engine');
const old={id:'12',list:'13,21,45'},other={id:'2',list:'21,31'},local={id:'mine-1',list:'21,45'};
const candidate={name:'新攻略',kind:'guide',compId:'900',heroes:['45','13','21'].map(heroId=>({heroId})),conditions:[]};
const data={set:19,provider:'datatft',heroes:['13','21','31','45'].map(id=>({id})),comps:[candidate]};
const initial={entries:[other,old,local],fixed:'12'},backup=JSON.stringify(initial);
const Mains=require('../ui/mains');
const match=(db=data,state=initial)=>Mains.replacements(db,state);
assert.deepEqual(match(),[{entry:old,candidate,fixed:true}]);
assert.equal(JSON.stringify(initial),backup);
for(const db of [
  {...data,provider:undefined},{...data,heroes:data.heroes.slice(1)},
  {...data,comps:[candidate,{...candidate,compId:'901'}]},
  {...data,comps:[candidate,{...candidate,compId:old.id}]},
  ...[{archive:{}},{kind:'roster'},{imported:true},{conditions:[{type:'hex'}]},
    {heroes:[{heroId:'45'},{heroId:'21'},{heroId:'31'}]},
    {heroes:[...candidate.heroes,{heroType:1,heroId:'31'}]}].map(change=>({...data,comps:[{...candidate,...change}]}))
])assert.deepEqual(match(db),[]);
for(const extra of [{...old,id:'16'},old,{id:'900',list:'45,21,13'}]){
  assert.deepEqual(match(data,{entries:[old,extra]}),[]);
}
assert.deepEqual(match(data,{entries:[{...old,id:'mine-1'}]}),[]);
assert.equal(match(data,{entries:[old,{...old,id:'mine-1'}]}).length,1);
const exclusive={...candidate,conditions:[{type:'hex',value:'99'}]};
assert.equal(match({...data,comps:[exclusive]},{...initial,fixed:'2'})[0].candidate,exclusive);

// Exercise the actual click handler with isolated season storage.
let saved,fail=false,calls=0;
const runtime={Engine,tab:'live',db:data,localStorage:{
  getItem:key=>key==='buddyMains1:19'?backup:null,
  setItem(key,raw){assert.equal(key,'buddyMains1:19');if(fail)throw Error('full');saved=JSON.parse(raw);}
},LiveDesk:{remember:()=>null},boardNow:()=>({lock:'2'}),renderList:b=>{calls++;assert.equal(b.lock,'2');},toast(){}};
const session=vm.runInNewContext(fs.readFileSync(require.resolve('../ui/mains'),'utf8')+'\nMains',runtime);
session.read();
const click={dataset:{old:'12',id:'900'},isConnected:true,closest:()=>true};
session.replaceMain({...click,isConnected:false});
session.replaceMain({...click,closest:()=>false});
session.replaceMain({...click,dataset:{old:'12',id:'999'}});
runtime.db={...data,set:20};session.replaceMain(click);
runtime.db={...data,comps:[{...candidate,heroes:candidate.heroes.slice(1)}]};session.replaceMain(click);
runtime.db=data;fail=true;session.replaceMain(click);
assert.equal(saved,undefined);assert.equal(calls,0);assert.equal(session.fixed,'12');
fail=false;assert.equal(session.replaceMain(click),'main');
assert.deepEqual(saved,{entries:[other,{id:'900',list:old.list},local],fixed:'900'});
assert.equal(session.replaceMain(click),undefined);
assert.equal(calls,1);
console.log('PASS • 旧主玩按完整名单核对，手动替换保留顺序与固定选择，冲突、过期或写入失败不改目标');
