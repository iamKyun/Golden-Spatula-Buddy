'use strict';
// Read only the season's saved teams. Never treat a transfer as an editor
// draft, a match selection, a new strategy or an instruction to the coach.
const RosterTransfer=(()=>{
  const record=o=>o!==null&&typeof o==='object'&&!Array.isArray(o);
  const text=(s,n)=>typeof s==='string'&&s.length<=n;
  const only=(o,keys)=>record(o)&&Object.keys(o).every(k=>keys.includes(k));
  const flags=['edited','local','portraits','unitsEdited','estimated','pinned','favorite'];
  const fields=['id','set','version','original','sourceTitle','title','units','carry','notes','changed','stages','tasks',
    'boards','loadouts','updated','sources','buildVersion',...flags];
  function valid(row,{season,cards,items,topics,readStage,teamFor}){
    const card=id=>typeof id==='string'&&Object.hasOwn(cards,id)&&!!cards[id]?.name;
    const gear=ids=>Array.isArray(ids)&&ids.length<=3&&ids.every(id=>typeof id==='string'&&Object.hasOwn(items,id)&&!!items[id]?.name);
    const slot=p=>only(p,['id','name','row','col','stars','items'])&&gear(p.items)&&[0,1,2,3,4].includes(p.stars)&&
      Number.isInteger(p.row)&&p.row>=1&&p.row<=4&&Number.isInteger(p.col)&&p.col>=1&&p.col<=7&&
      (p.id===null?p.name==='':card(p.id)&&cards[p.id].name===p.name);
    if(!only(row,fields)||row.set!==season||!text(row.id,80)||!/^mine-[a-z0-9-]+$/.test(row.id)||
      !text(row.title,40)||!row.title.trim()||!text(row.version,32)||!text(row.sourceTitle,40)||!text(row.original,512)||
      !Number.isSafeInteger(row.updated)||row.updated<0||flags.some(k=>k in row&&typeof row[k]!=='boolean')||
      !Array.isArray(row.units)||!row.units.length||row.units.length>Formation.capacity||
      row.units.some(u=>!Array.isArray(u)||u.length!==2||!card(u[0])||cards[u[0]].name!==u[1])||
      new Set(row.units.map(u=>u[0])).size!==row.units.length||row.carry!==null&&row.carry!==row.units[0][0]||
      !only(row.notes,topics)||Object.values(row.notes).some(s=>!text(s,800))||
      !Array.isArray(row.changed)||row.changed.some(t=>!topics.includes(t))||
      !record(row.tasks)||Object.entries(row.tasks).some(([id,s])=>!card(id)||!text(s,180))||
      !only(row.stages,['0','1','2']))return false;
    if('loadouts' in row&&(!record(row.loadouts)||Object.entries(row.loadouts).some(([id,v])=>!card(id)||!gear(v))))return false;
    if('buildVersion' in row&&!text(row.buildVersion,32))return false;
    if('sources' in row&&(!Array.isArray(row.sources)||row.sources.length>8||!row.buildVersion||row.sources.some(s=>
      !only(s,['title','url'])||!text(s.title,256)||!text(s.url,2048)||!s.url.startsWith('https://'))))return false;
    for(const [index,s] of Object.entries(row.stages)){
      if(!only(s,['index','population','slots','priority','temporary'])||s.index!==+index||!gear(s.priority)||
        !Array.isArray(s.slots)||s.slots.length>Formation.capacity||!s.slots.every(slot)||
        ('temporary' in s&&!Array.isArray(s.temporary)))return false;
      const ids=s.slots.map(p=>p.id).filter(id=>id&&!s.temporary?.includes(id));
      if(!readStage(s,ids))return false;
    }
    if('boards' in row&&(!only(row.boards,['0','1','2'])||Object.values(row.boards).some(b=>
      !only(b,['index','population','slots','priority','level','carry'])||!gear(b.priority)||
      !Array.isArray(b.slots)||!b.slots.every(slot))))return false;
    // Reuse the normal editor's checks for unique cells, carry, levels and
    // the relationship between the late board and the final roster.
    return !!teamFor(row);
  }
  function plan(incoming,existing,context){
    if(!Array.isArray(incoming)||incoming.length>200)throw Error('旧版阵容表格式不支持');
    const seen=new Set(existing.map(r=>r?.id)),added=[];
    let skipped=0,invalid=0;
    for(const row of incoming){
      if(!valid(row,context)){invalid++;continue;}
      if(seen.has(row.id)||context.removed(row.id)){skipped++;continue;}
      seen.add(row.id);
      added.push(row);
    }
    if(existing.length+added.length>200)throw Error('合并后超过 200 套，请先整理本季阵容');
    return {added,skipped,invalid};
  }

  let busy=false;
  async function start(automatic=false){
    if(!native||!db||busy)return;
    const set=db.set,button=$('#importRosters'),status=$('#transferStatus'),hint=status.textContent;
    const show=message=>{status.textContent=message;toast(message);};
    busy=button.disabled=true;
    status.textContent=automatic?'正在检查安装时选择的旧版目录…':'请选原程序目录，读取阵容约需几秒…';
    try{
      const rows=await native.core.invoke('read_rosters',{set,automatic});
      if(rows===null){status.textContent=hint;return;}
      if(db.set!==set)throw Error('赛季已变化，未导入旧阵容');
      const {added,skipped,invalid}=Roster.merge(rows);
      if(added.length){
        if(tab!=='library'||mode!=='mine')$('nav [data-id="library"]').classList.add('rosterNew');
        render(true);
      }
      show('S'+set+' 已导入 '+added.length+' 套'+(skipped?'，已存在或已删除 '+skipped+' 套':'')+
        (invalid?'，未通过核对 '+invalid+' 套':'')+(added.length?' · 阵容库 → 自定义阵容':''));
    }catch(error){show(error?.message||String(error));}
    finally{busy=false;button.disabled=!db;}
  }
  return {plan,start};
})();
