'use strict';
// Only the main window can read or replace profile/rosters.json. The native
// side owns the path, the schema check, and the revision of the file on disk.
const RosterFile=(()=>{
  const migrated='buddyRosterFile1Migrated';
  const empty=()=>({records:[],imported:[]});
  let invoke,report,revision=null,created=false,problem='',pending=0;
  let saved={schema:1,seasons:{}},current=saved,tail=Promise.resolve(true);
  function legacy(storage){
    const seasons={};
    for(let i=0;i<storage.length;i++){
      const key=storage.key(i);
      const match=/^buddyGameRosters1:([1-9]\d{0,3})(?::import:(mine-[a-z0-9-]{1,80}))?$/.exec(key);
      if(!match)continue;
      const [,set,id]=match,value=storage.getItem(key);
      const season=seasons[set]??=empty();
      if(id){
        if(value)season.imported.push(id);
      }else{
        const rows=JSON.parse(value);
        if(!Array.isArray(rows)||rows.length>200||rows.some(r=>r?.set!==Number(set)))throw Error();
        season.records=rows;
      }
    }
    return {schema:1,seasons};
  }
  async function open(call,storage,onError){
    invoke=call;
    report=onError;
    try{
      const file=await invoke('read_rosters');
      let data=file.data;
      revision=file.revision;
      if(data===null&&revision===null){
        // A later removal of the file must not bring back already deleted rows.
        created=!storage.getItem(migrated);
        data=created?legacy(storage):{schema:1,seasons:{}};
        revision=await invoke('write_rosters',{revision:null,data});
      }
      saved=current=data;
      // Keep the previous version's keys intact for a rollback.
      try{storage.setItem(migrated,'yes');}catch{}
      return true;
    }catch{
      problem='无法打开自定义阵容，原数据已保留。请检查 profile/rosters.json 的格式和读写权限后重启';
      report(problem);
      return false;
    }
  }
  const season=set=>current.seasons[set]||empty();
  function save(set,records,imported=season(set).imported){
    if(problem||!revision)return false;
    // A burst of page observations can arrive before the previous write
    // completes. Each subsequent observation must include those pending edits.
    const next={records:structuredClone(records),imported:[...imported]};
    const data={schema:1,seasons:{...current.seasons,[set]:next}};
    current=data;
    pending++;
    tail=tail.then(async ok=>{
      try{
        if(!ok)return false;
        revision=await invoke('write_rosters',{revision,data});
        saved=data;
        return true;
      }catch(error){
        current=saved;
        problem=typeof error==='string'&&error?error:'自定义阵容未保存，请检查 profile/rosters.json 后重启';
        report(problem);
        return false;
      }finally{pending--;}
    });
    return tail;
  }
  // A copied file owns every season, including empty ones. Only previously
  // registered templates may supply exact corrections after the first run.
  const templates=rows=>rows.filter(r=>created||season(r.set).imported.includes(r.id));
  return {open,season,save,templates,flush:()=>tail,
    get problem(){return problem;},get pending(){return pending>0;}};
})();
