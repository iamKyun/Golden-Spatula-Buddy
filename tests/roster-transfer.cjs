'use strict';
const assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
const key='buddyGameRosters1:19';
const db={set:19,version:'19.2d',heroes:[{id:'1',name:'测试甲',traits:[]},{id:'2',name:'测试乙',traits:[]}],items:[{id:'3',name:'装备甲'}]};
const slot=(id,row,col,items=[])=>({id,name:db.heroes[Number(id)-1].name,row,col,stars:2,items});
const sample={
  id:'mine-sample',set:19,version:'19.2c',title:'手改阵容',sourceTitle:'旧标题',original:'1,2',
  units:[['1','测试甲'],['2','测试乙']],carry:'1',loadouts:{1:['3'],2:[]},changed:['我的备注'],
  notes:{我的备注:'第一行\n第二行'},tasks:{},edited:true,unitsEdited:true,updated:123,local:true,pinned:true,favorite:true,
  stages:{2:{index:2,population:2,slots:[slot('2',1,1,['3']),slot('1',3,7)],priority:['3']}},
  boards:{
    0:{index:0,population:0,carry:null,level:0,slots:[],priority:[]},
    2:{index:2,population:2,carry:'1',level:8,slots:[slot('1',4,7,['3']),slot('2',1,2)],priority:[]}
  },
  sources:[{title:'资料',url:'https://example.org/article'}],buildVersion:'19.2c'
};
function reader(initial){
  const store=new Map(initial!==undefined?[[key,initial]]:[]);
  let writes=0;
  const ctx={
    db,heroes:Object.fromEntries(db.heroes.map(h=>[h.id,h])),items:{3:db.items[0]},
    E:require('../ui/engine'),Season:require('../ui/season'),tab:'live',toast(){},render(){},
    Mains:{change(){}},Notebook:{invalidate(){}},
    localStorage:{getItem:k=>store.get(k)??null,setItem:(k,v)=>{store.set(k,v);writes++;}}
  };
  vm.createContext(ctx);
  for(const file of ['formation','roster-transfer','roster'])vm.runInContext(fs.readFileSync(require.resolve('../ui/'+file+'.js'),'utf8'),ctx);
  const roster=vm.runInContext('Roster',ctx);
  roster.load();
  return {store,roster,ctx,get writes(){return writes;}};
}
{
  const app=reader(),{roster,store}=app;
  const other={...sample,id:'mine-ocr',carry:null,boards:{},pinned:false,local:false};
  assert.equal(roster.merge([sample,other]).added.length,2);
  assert.equal(app.writes,1);
  assert.deepEqual(JSON.parse(store.get(key)),[sample,other]);
  assert.deepEqual([...store.keys()],[key]);
  roster.load();
  assert.equal(roster.find(sample.id).heroes[0].position,'4,7');
  assert.equal(roster.find(other.id).heroes[0].isCarry,false);
  assert.equal(roster.merge([{...sample,title:'旧版修改'},other]).skipped,2);
  assert.equal(roster.find(sample.id).name,sample.title);
  assert.equal(app.writes,1);
  roster.handle('deleteRoster',other.id,{dataset:{yes:'1'}});
  roster.load();
  assert.equal(roster.merge([other]).skipped,1);
  assert.equal(roster.count,1);
  assert.deepEqual(JSON.parse(store.get(key)),[sample]);
}
{
  const {roster,store}=reader();
  const badVersion={...sample,buildVersion:{}};
  delete badVersion.sources;
  const bad=[null,[],{...sample,set:20},{...sample,profile:'ignored'},{...sample,units:[['1','错名']]},
    badVersion,{...sample,stages:{2:{...sample.stages[2],slots:[slot('1',{toString:null},1),slot('2',3,7)]}}},
    {...sample,units:[sample.units[0],sample.units[0]]},{...sample,loadouts:{1:['404']}},
    {...sample,notes:{我的备注:{}}},{...sample,stages:{2:{...sample.stages[2],slots:[slot('1',3,7),slot('2',3,7)]}}},
    {...sample,boards:{2:{...sample.boards[2],level:55}}},{...sample,boards:{2:{...sample.boards[2],carry:'2'}}},
    {...sample,sources:[{url:'file:///private',title:'无效'}]}];
  assert.equal(roster.merge(bad).invalid,bad.length);
  assert.equal(store.size,0);
  assert.throws(()=>roster.merge(Array(201).fill(sample)),/格式不支持/);
  const partial=roster.merge([...bad,sample,sample]);
  assert.equal(partial.skipped,1);
  assert.equal(partial.added.length,1);
  assert.equal(partial.invalid,bad.length);
}
{
  const broken=reader('{');
  assert.throws(()=>broken.roster.merge([sample]),/无法读取/);
  assert.equal(broken.store.get(key),'{');
  const app=reader();
  app.store.set(key,JSON.stringify([sample]));
  assert.throws(()=>app.roster.merge([sample]),/记录有变化/);
  assert.equal(app.writes,0);
  app.store.delete(key);
  app.ctx.localStorage.setItem=()=>{throw Error('QuotaExceededError');};
  assert.throws(()=>app.roster.merge([sample]),/空间不足/);
  assert.equal(app.roster.count,0);
  const full=reader(JSON.stringify(Array.from({length:200},(_,i)=>({...sample,id:'mine-'+i}))));
  assert.throws(()=>full.roster.merge([sample]),/200 套/);
  assert.equal(full.writes,0);
}
