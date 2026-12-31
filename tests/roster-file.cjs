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
const marker='buddyRosterFile1Migrated';
const bucket=(records=[],imported=[])=>({records,imported});
const doc=(rows=[],ids=[])=>({schema:1,seasons:{19:bucket(rows,ids)}});
const clone=value=>JSON.parse(JSON.stringify(value));
function disk(initial=null){
  let data=clone(initial),version=initial===null?null:1;
  return {
    writes:0,fail:false,broken:false,
    get data(){return clone(data);},
    async invoke(command,args){
      if(command==='read_rosters'){
        if(this.broken)throw '格式错误';
        return {revision:version,data:clone(data)};
      }
      assert.equal(command,'write_rosters');
      assert.deepEqual(Object.keys(args).sort(),['data','revision']);
      this.writes++;
      if(this.fail||args.revision!==version)throw '文件已更改，请重启后再保存';
      data=clone(args.data);
      return ++version;
    }
  };
}
async function start(file,store=new Map()){
  const errors=[],actions=[],reads=[],effects=[];
  const storage={
    get length(){return store.size;},key:i=>[...store.keys()][i],
    getItem:k=>{reads.push(k);return store.get(k)??null;},setItem:(k,v)=>store.set(k,v)
  };
  const ctx={
    db:{...db},heroes:Object.fromEntries(db.heroes.map(h=>[h.id,h])),items:{3:db.items[0]},
    E:require('../ui/engine'),Season:require('../ui/season'),tab:'live',toast(){},render(){},structuredClone,
    LiveDesk:{remember:()=>({tab:'live',point:null}),restore(){}},Motion:{reward:(action,id)=>effects.push([action,id])},
    Mains:{change(...args){actions.push(args);}},Notebook:{invalidate(){}}
  };
  vm.createContext(ctx);
  for(const file of ['formation','roster-file','roster'])vm.runInContext(fs.readFileSync(require.resolve('../ui/'+file+'.js'),'utf8'),ctx);
  const [profile,roster]=vm.runInContext('[RosterFile,Roster]',ctx);
  const ok=await profile.open(file.invoke.bind(file),storage,msg=>{errors.push(msg);roster.load();});
  roster.load();
  return {ok,roster,profile,store,errors,reads,actions,effects,db:ctx.db};
}
async function test(){
  const old={...sample,set:18},removed='mine-removed';
  const source=new Map([[key,JSON.stringify([sample])],['buddyGameRosters1:18',JSON.stringify([old])],
    [key+':import:'+sample.id,'yes'],[key+':import:'+removed,'deleted'],
    ['buddyGameRosters1:20:import:mine-old','deleted'],['buddyGameRosters1:99999','bad'],
    ['buddyGameRosters1:019','[]'],['buddyGameRosters1:19:notes','private'],['buddyMains1:19','fixed'],
    ['buddySharedRosters1','share'],['coachText','78'],['hudEnabled','yes'],['journal','local']]);
  const untouched=new Map(source),file=disk();
  const a=await start(file,source);
  assert.ok(a.ok);
  assert.deepEqual(file.data,{schema:1,seasons:{18:bucket([old]),19:bucket([sample],[sample.id,removed]),20:bucket([],['mine-old'])}});
  assert.deepEqual(a.reads,[marker,...[...source.keys()].slice(0,5)]);
  assert.deepEqual(source,new Map([...untouched,[marker,'yes']]));
  assert.equal(file.writes,1);
  assert.equal(a.roster.find(sample.id).heroes[0].position,'4,7');
  assert.equal(a.roster.find(sample.id).equips.length,1);
  a.db.set=18;a.roster.load();
  assert.equal(a.roster.count,1);
  a.db.set=20;a.roster.load();
  assert.equal(a.roster.count,0);
  a.db.set=19;a.roster.load();
  // Several actions queued within one tick must be durable in the same order.
  const first=a.roster.handle('pinRoster',sample.id);
  const second=a.roster.handle('starRoster',sample.id);
  assert.ok(a.profile.pending);
  await Promise.all([first,second]);
  assert.ok(await a.profile.flush()&&!a.profile.pending);
  const changed={...sample};delete changed.pinned;delete changed.favorite;
  const saved=file.data.seasons[19].records[0];
  assert.deepEqual({...saved,updated:sample.updated},changed);
  assert.deepEqual(file.data.seasons[18].records,[old]);
  assert.deepEqual(source,new Map([...untouched,[marker,'yes']]));
  // Copy only this document to a destination with its own legacy data.
  const target=new Map([[key,'{'],['buddyMains1:19','other'],['coachText','91'],['journal','other']]);
  const copied=disk(file.data),b=await start(copied,target);
  assert.ok(b.ok);
  assert.equal(b.roster.count,1);
  assert.deepEqual(clone(b.roster.find(sample.id).archive),saved);
  assert.deepEqual(b.reads,[]);
  assert.equal(copied.writes,0);
  assert.equal(target.get('coachText'),'91');
  assert.equal(target.get('buddyMains1:19'),'other');
  assert.equal(target.get('journal'),'other');
  assert.equal(target.get(key),'{');
  const template={...sample,schema:1};
  assert.deepEqual(clone(b.profile.templates([template,{...template,id:'mine-new'}])),[template]);
  await b.roster.handle('deleteRoster',sample.id,{dataset:{yes:'1'}});
  assert.deepEqual(b.actions,[[sample.id,'remove']]);
  assert.deepEqual(copied.data.seasons[19],bucket([],[sample.id,removed]));
  const fresh=await start(copied,source);
  fresh.roster.prepare(fresh.profile.templates([template]));fresh.roster.load();
  assert.equal(fresh.roster.count,0);
  assert.equal(copied.writes,1);
  const absent=await start(disk(),source);
  assert.equal(absent.roster.count,0);
  assert.deepEqual(absent.reads,[marker]);
  assert.equal(absent.profile.templates([template]).length,0);
  // A blank document remains authoritative, including a season absent from it.
  for(const initial of [doc(),{schema:1,seasons:{}}]){
    const kept=disk(initial),app=await start(kept,new Map(untouched));
    assert.equal(kept.writes,0);
    assert.equal(app.roster.count,0);
    assert.deepEqual(app.reads,[]);
    assert.equal(app.profile.templates([template]).length,0);
  }
  // Missing, corrupt and externally changed are different states.
  const broken=disk(doc([sample]));broken.broken=true;
  const denied=await start(broken,new Map(untouched));
  assert.ok(!denied.ok&&denied.profile.problem);
  assert.equal(denied.profile.save(19,[]),false);
  assert.equal(broken.writes,0);
  assert.deepEqual(denied.reads,[]);
  assert.deepEqual(denied.store,untouched);
  for(const raw of ['{','null','{}',JSON.stringify([old]),JSON.stringify(Array(201).fill(sample))]){
    const file=disk(),invalid=await start(file,new Map([[key,raw]]));
    assert.ok(!invalid.ok&&invalid.profile.problem);
    assert.equal(file.writes,0);
    assert.deepEqual(invalid.store,new Map([[key,raw]]));
  }
  const failed=disk();failed.fail=true;
  const before=await start(failed,new Map(untouched));
  assert.ok(!before.ok&&!before.store.has(marker));
  assert.equal(failed.data,null);
  const conflict=disk(doc([sample])),left=await start(conflict),right=await start(conflict);
  await left.roster.handle('starRoster',sample.id);
  const diskBefore=conflict.data;
  const pin=right.roster.handle('pinRoster',sample.id);
  const remove=right.roster.handle('deleteRoster',sample.id,{dataset:{yes:'1'}});
  await Promise.all([pin,remove]);
  assert.equal(await right.profile.flush(),false);
  assert.equal(right.profile.pending,false);
  assert.equal(right.errors.length,1);
  assert.deepEqual(right.actions,[]);
  assert.equal(conflict.writes,2);
  assert.deepEqual(conflict.data,diskBefore);
  assert.deepEqual(clone(right.roster.find(sample.id).archive),sample);
  assert.equal(right.profile.save(19,[]),false);
  // A favorite is celebrated only after disk success, never after cancelling
  // a pending favorite or failing the write.
  const toggles=disk(doc([changed])),active=await start(toggles);
  await Promise.all([active.roster.handle('starRoster',sample.id),active.roster.handle('starRoster',sample.id)]);
  assert.deepEqual(active.effects,[]);
  await active.roster.handle('starRoster',sample.id);
  assert.deepEqual(active.effects,[['starRoster',sample.id]]);
  toggles.fail=true;
  await active.roster.handle('pinRoster',sample.id);
  assert.deepEqual(active.effects,[['starRoster',sample.id]]);
  assert.ok(!active.roster.find(sample.id).archive.pinned);
  // Existing private templates are eligible once on a clean first run.
  const seed=disk(),app=await start(seed);
  app.roster.prepare(app.profile.templates([template,template]));app.roster.load();
  assert.ok(await app.profile.flush());
  assert.equal(seed.data.seasons[19].records.length,1);
  assert.deepEqual(seed.data.seasons[19].imported,[sample.id]);
  assert.equal(seed.writes,2);
  console.log('PASS • 独立阵容文件、同目录升级、多赛季复制、删除保护和连续写入冲突');
}
test().catch(error=>{console.error(error);process.exitCode=1;});
