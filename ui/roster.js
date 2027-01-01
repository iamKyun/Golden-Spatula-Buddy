'use strict';
// Game-page OCR belongs to this device and season. It never extends the ranked pool.
const Roster=(()=>{
  const topics=['运营思路','阵容分析','前期过渡','中期运营','后期运营','搜牌节奏','九羁绊','换人顺序','史密奇上场','装备分析','强化符文','站位分析','克制分析','我的备注'];
  const form=()=>$('#rosterForm');
  const sync=()=>send('archiveLineups',{enabled:$('#autoArchive').checked});
  const deleted=new Set();
  let season,records=[],teams=[],draft=null,unreadable='';
  const phase=Formation.names;
  let incoming,opened=false;
  function prepare(data){incoming=data;}
  function firstPinned(){
    if(opened)return false;
    opened=true;
    return !!teams[0]?.archive.pinned;
  }
  const latest=a=>a?.stages?.[2]||a?.stages?.[1]||a?.stages?.[0];
  const slotFor=(row,id)=>{
    const stage=row?.boards?.[2]||latest(row);
    return stage&&!stage.temporary?.includes(id)?stage.slots.find(s=>s.id===id):null;
  };
  function gearFor(loadouts,id,slot){
    const gear=loadouts?.[id];
    return (Array.isArray(gear)?gear:slot?.items||[]).filter(i=>typeof i==='string'&&items[i]?.name).slice(0,3);
  }
  function stagesFor(a){
    return Object.values({...a.stages,...a.boards}).filter(s=>s.slots.length);
  }
  function teamFor(row){
    if(row?.set!==db.set||!/^mine-[a-z0-9-]+$/.test(row.id)||!Array.isArray(row.units)||
      !row.units.every(u=>Array.isArray(u)&&typeof u[0]==='string'&&heroes[u[0]]?.name===u[1])||
      !row.units.length||typeof row.title!=='string'||!row.notes)return;
    const {team}=E.customTeam('',row.units.map(u=>u[1]).join(' '),db,true);
    if(!team||team.heroes.some((h,i)=>h.heroId!==row.units[i][0])||
      (row.carry&&team.heroes[0].heroId!==row.carry))return;
    if(!row.stages||!row.tasks||!Array.isArray(row.changed)||Object.values(row.stages).some(stage=>
      ![0,1,2].includes(stage?.index)||!Array.isArray(stage.priority)||!Array.isArray(stage.slots)||
      stage.slots.some(s=>!Array.isArray(s?.items)||s.id!==null&&heroes[s.id]?.name!==s.name)))return;
    if(row.boards){
      for(const [key,board] of Object.entries(row.boards)){
        if(!['0','1','2'].includes(key)||!Formation.valid(board,+key,heroes,items))return;
        if(key==='2'&&(board.carry!==row.carry||board.population!==row.units.length||
          row.units.some(([id])=>!Formation.piece(board,id))))return;
      }
    }
    if(!row.carry)team.heroes[0].isCarry=team.heroes[0].isCore=false;
    for(const h of team.heroes){
      const slot=slotFor(row,h.heroId);
      if(slot)h.position=slot.row+','+slot.col;
      if(slot?.stars)h.heroStarNum=slot.stars;
      const gear=gearFor(row.loadouts,h.heroId,slot);
      if(gear.length>=2)h.isCore=true;
      for(const equipId of gear)team.equips.push({heroId:h.heroId,equipId});
    }
    return {...team,compId:row.id,name:row.title,archive:row};
  }
  function refresh(rows){
    records=rows;
    const rank=a=>Number(!!a.pinned)*2+Number(!!a.favorite);
    teams=records.map(teamFor).filter(Boolean).sort((a,b)=>rank(b.archive)-rank(a.archive));
  }
  // Rust may return JSON object keys in a different order. Array order,
  // especially board positions and items, still matters for exact corrections.
  const canonical=value=>JSON.stringify(value,(_,v)=>v&&typeof v==='object'&&!Array.isArray(v)?
    Object.fromEntries(Object.keys(v).sort().map(k=>[k,v[k]])):v);
  function load(){
    if(db.set!==season){deleted.clear();opened=false;}
    season=db.set;
    if(draft&&draft.set!==season)form().hidePopover();
    unreadable=RosterFile.problem;
    try{refresh(RosterFile.season(season).records);}
    catch{unreadable='阵容格式有误，请检查 profile/rosters.json 后重启';refresh([]);}
    if(!unreadable&&incoming)for(const row of Array.isArray(incoming)?incoming:[incoming])if(row)importLocal(row);
  }
  // Local imports can populate this player's profile on startup. Never
  // resurrect a deleted row, overwrite player edits, or change a match lock.
  // A local gear correction must name the old items and the exact slot.
  // Keep the original import marker even when the player deleted the record.
  function correctGear(data){
    if(data.version!==db.version||!Array.isArray(data.gearFixes)||!Array.isArray(data.pages))return;
    const row=find(data.id)?.archive;
    if(!row?.local||row.version!==db.version||JSON.stringify(row.units)!==JSON.stringify(data.units))return;
    const stages={...row.stages};
    let changed=false;
    for(const fix of data.gearFixes.slice(0,9)){
      if(![0,1,2].includes(fix?.index)||!Array.isArray(fix.before)||!heroes[fix.id])continue;
      const current=stages[fix.index],page=data.pages.slice(0,3).find(p=>p?.stage?.index===fix.index);
      const next=page&&observation(page)?.stage;
      const slot=next?.slots.find(p=>p.id===fix.id);
      if(!current||!slot?.items.length||slot.items.length!==page.stage.slots.find(p=>p.id===fix.id)?.items?.length)continue;
      const previous={...next,slots:next.slots.map(p=>p===slot?{...p,items:fix.before}:p)};
      if(canonical(previous)!==canonical(current)||canonical(next)===canonical(current))continue;
      stages[fix.index]=next;
      changed=true;
    }
    if(changed)store({...row,stages});
  }
  // A revised split board may arrive after the player has already made the
  // same two substitutions by hand. Keep their ordering, carry and loadouts.
  function correctFinish(data){
    const fix=data.finishFix,row=find(data.id)?.archive;
    if(!fix||!row?.local||row.boards?.[2]||row.version!==db.version||data.version!==db.version||!row.stages[2]||
      !Array.isArray(data.pages)||!Array.isArray(fix.changes)||fix.changes.length!==2)return;
    const page=observation(data.pages.find(p=>p?.stage?.index===2)),stage=page?.stage;
    if(!stage||!Season.split95(db,page.ids,stage.temporary||[]))return;
    const swaps=new Map();
    for(const change of fix.changes){
      if(!Array.isArray(change)||change.length!==2)return;
      const [before,after]=change;
      if(!heroes[before]?.name||!page.ids.includes(after)||page.ids.includes(before)||
        stage.temporary.includes(before)||swaps.has(before))return;
      swaps.set(before,after);
    }
    if(new Set(swaps.values()).size!==2)return;
    const signature=ids=>ids.slice().sort().join(',');
    const next=signature(page.ids),previous=signature(page.ids.filter(id=>![...swaps.values()].includes(id)).concat([...swaps.keys()]));
    const current=signature(row.units.map(([id])=>id));
    if(row.original!==previous||![previous,next].includes(current)||data.units.length!==page.ids.length||
      !data.units.every(u=>Array.isArray(u)&&heroes[u[0]]?.name===u[1])||
      signature(data.units.map(u=>u[0]))!==next)return;
    const replace=id=>swaps.get(id)||id;
    const slots=row.stages[2].slots.map(p=>swaps.has(p.id)?{...p,id:replace(p.id),name:heroes[replace(p.id)].name}:p);
    // No positional guesses. Every slot, star, item and temporary ID must agree.
    if(canonical({...row.stages[2],slots})!==canonical(stage))return;
    if(current===previous&&(swaps.has(row.carry)||[...swaps.keys()].some(id=>row.loadouts?.[id]?.length)))return;
    const units=row.units.map(u=>swaps.has(u[0])?[replace(u[0]),heroes[replace(u[0])].name]:u);
    const notes={...row.notes},topic='换人顺序';
    if(!row.changed.includes(topic)&&typeof fix.beforeNote==='string'&&notes[topic]===fix.beforeNote&&
      typeof data.notes?.[topic]==='string'&&data.notes[topic].trim())notes[topic]=data.notes[topic].slice(0,800);
    store({...row,original:next,units,notes,stages:{...row.stages,2:stage}});
  }
  function importLocal(data){
    if(data.schema!==1||data.set!==db.set||!/^mine-[a-z0-9-]{1,48}$/.test(data.id)||typeof data.title!=='string'||
       !Array.isArray(data.units)||!data.units.length||data.units.length>Formation.capacity||typeof data.version!=='string')return;
    const {imported}=RosterFile.season(season);
    try{
      if(imported.includes(data.id)){
        correctFinish(data);
        return correctGear(data);
      }
      if(records.some(r=>r?.id===data.id)){
        RosterFile.save(season,records,[...imported,data.id]);
        return;
      }
      const units=data.units;
      if(units.some(u=>!Array.isArray(u)||u.length!==2||typeof u[0]!=='string'||!heroes[u[0]]||heroes[u[0]].name!==u[1])||
          new Set(units.map(u=>u[0])).size!==units.length||data.carry!==units[0][0])return;
      const stages={};
      if(data.version===db.version&&Array.isArray(data.pages))for(const page of data.pages.slice(0,3)){
        const current=observation(page);
        if(current?.stage)stages[current.stage.index]=current.stage;
      }
      const notes=Object.fromEntries(topics.filter(t=>typeof data.notes?.[t]==='string'&&data.notes[t].trim())
        .map(t=>[t,data.notes[t].slice(0,800)]));
      const original=units.map(u=>u[0]).sort().join(',');
      if(stages[2]&&!units.every(([id])=>stages[2].slots.some(p=>p.id===id&&!stages[2].temporary?.includes(id))))return;
      const row={id:data.id,set:db.set,version:data.version.slice(0,20),original,sourceTitle:'',title:data.title.trim().slice(0,40),
        units,carry:data.carry,notes,stages,tasks:{},changed:[],edited:true,unitsEdited:true,local:true,
        estimated:!!data.estimated,pinned:data.pinned===true,favorite:data.favorite===true,updated:Date.now()};
      if(row.title)store(row,false,[...imported,row.id]);
    }catch{toast('未能处理本机阵容模板，已有记录保留');}
  }
  const find=id=>teams.find(c=>c.compId===id);
  // Only a saved record ID can identify an edit destination. An unrelated
  // import or a deleted snapshot may be saved as a new local record.
  const source=c=>c?.archive&&find(c.archive.sourceId||c.archive.id);
  function store(row,remove=false,imported,{report=toast,paint=true}={}){
    if(unreadable){report(unreadable);return false;}
    const rows=records.filter(r=>r?.id!==row.id);
    if(!remove){
      if(!teamFor(row)){report('请核对本赛季弈子和装备，阵容未保存');return false;}
      rows.unshift(row);
    }
    if(rows.length>200&&!remove){report('本赛季已收录 200 套，请先整理自定义阵容');return false;}
    const write=RosterFile.save(season,rows,imported);
    if(!write){report('阵容文件尚未就绪，未保存');return false;}
    refresh(rows);
    Notebook.invalidate();
    if(paint&&tab==='library')renderList(boardNow());
    return write;
  }
  function readStage(s,ids){
    const temporary=s?.temporary??[];
    if(!Array.isArray(temporary)||temporary.some(id=>typeof id!=='string'||!heroes[id]?.name))return;
    const all=[...ids,...temporary];
    if(!s||![0,1,2].includes(s.index)||s.population!==all.length||new Set(all).size!==all.length||!Array.isArray(s.slots)||
       s.slots.length>all.length+3||new Set(s.slots.map(k=>k?.row+','+k?.col)).size!==s.slots.length)return;
    const middle=temporary.length===9&&Season.split95(db,ids,temporary);
    const slots=[];
    for(const p of s.slots){
      if(!p||!Number.isInteger(p.row)||p.row<1||p.row>4||!Number.isInteger(p.col)||p.col<1||p.col>7||
        (p.id!==null&&!all.includes(p.id)))return;
      if(temporary.length&&(s.index!==2||!p.id||(!middle&&p.col===4)||temporary.includes(p.id)!==(p.col<=4)))return;
      slots.push({id:p.id,name:heroes[p.id]?.name||'',row:p.row,col:p.col,stars:[1,2,3,4].includes(p.stars)?p.stars:0,
        items:Array.isArray(p.items)?p.items.filter(id=>items[id]?.name).slice(0,3):[]});
    }
    if(all.some(id=>slots.filter(s=>s.id===id).length!==1))return;
    return {index:s.index,population:all.length,slots,...(temporary.length?{temporary}:{}),priority:Array.isArray(s.priority)?s.priority.filter(id=>items[id]?.name).slice(0,3):[]};
  }
  function observation(data){
    const ids=data?.ids;
    if(!db||data?.set!==db.set||data.version!==db.version||!Array.isArray(ids)||ids.length<(data.stage?2:3)||ids.length>12||
      new Set(ids).size!==ids.length||ids.some(id=>typeof id!=='string'||!heroes[id]?.name)||
      (data.carry&&!ids.includes(data.carry)))return;
    const stage=readStage(data.stage,ids);
    if(data.stage&&!stage)return;
    const original=ids.slice().sort().join(',');
    const title=typeof data.title==='string'?data.title.trim().slice(0,40):'';
    return {ids,stage,original,title};
  }
  async function receive(data){
    if(unreadable)return;
    const current=observation(data);
    if(!current||data.folded!==undefined)return;
    const {ids,stage,original,title}=current;
    if(deleted.has(original+'|'+title))return;
    const same=teams.map(c=>c.archive).filter(r=>!r.local&&r.original===original);
    if(stage?.index===2&&teams.some(c=>c.archive.local&&c.archive.original===original&&c.archive.stages[2]))return;
    let old=same.find(r=>r.sourceTitle===title)||(same.length===1&&(!title||!same[0].sourceTitle)?same[0]:null);
    if(stage&&!old&&title){
      // Changing the stage replaces the visible units. Merge different stages
      // only for a single unambiguous title. Preserve same-title variants.
      const matches=teams.map(c=>c.archive).filter(r=>!r.local&&r.sourceTitle===title&&r.stages);
      const exact=matches.filter(r=>r.stages[stage.index]?.slots.filter(p=>p.id&&!r.stages[stage.index].temporary?.includes(p.id)).map(p=>p.id).sort().join(',')===original);
      if(exact.length===1)old=exact[0];
      else if(matches.length===1&&!matches[0].stages[stage.index]){
        const prior=matches[0];
        const shared=Object.values(prior.stages).some(s=>s.slots.filter(p=>ids.includes(p.id)).length>=2);
        const sameNote=Object.values(data.notes||{}).some(s=>s.length>=8&&Object.values(prior.notes).includes(s));
        if(shared||sameNote)old=prior;
      }
      else if(matches.length>1&&stage.index<2)return;
    }
    if(!title&&same.length>1&&!old)return;
    const stages={...old?.stages},tasks={...old?.tasks};
    if(stage)stages[stage.index]=stage;
    const upgrade=!!stage&&(!latest(old)||stage.index>latest(old).index);
    const promote=upgrade&&!old?.unitsEdited;
    const candidate=(!stage||stage.index===latest({stages})?.index)&&data.carry;
    const carry=(promote?candidate:old?.carry||(!old?.unitsEdited&&candidate))||null;
    const units=old&&!promote?old.units:ids.map(id=>[id,heroes[id].name]);
    for(const [id,body] of Object.entries(data.tasks||{})){
      if(heroes[id]?.unlock&&typeof body==='string'&&body.trim())tasks[id]=body.trim().slice(0,180);
    }
    const notes={...old?.notes};
    for(const topic of topics){
      const text=data.notes?.[topic];
      if(typeof text!=='string'||!text.trim()||topic==='我的备注'||old?.changed?.includes(topic))continue;
      const note=text.trim().slice(0,400);
      if(!notes[topic]||note.startsWith(notes[topic]))notes[topic]=note;
    }
    const row={
      ...(old?.pinned?{pinned:true}:{}),...(old?.favorite?{favorite:true}:{}),
      id:old?.id||'mine-'+crypto.randomUUID(),set:db.set,version:old?.version||db.version,
      original:!old||promote?original:old.original,sourceTitle:old?.sourceTitle||title,
      title:old?.edited?old.title:title||old?.title||heroes[ids[0]].name+'等 '+ids.length+' 人',
      units:units.slice().sort((a,b)=>Number(b[0]===carry)-Number(a[0]===carry)),
      carry,notes,portraits:!!data.portraits&&(!old||old.portraits),
      boards:old?.boards,loadouts:old?.loadouts,edited:!!old?.edited,changed:old?.changed||[],stages,tasks,unitsEdited:!!old?.unitsEdited
    };
    if(old&&canonical(row)===canonical({...old,updated:undefined}))return;
    row.updated=Date.now();
    if(!await store(row)||row.set!==season||!find(row.id))return;
    if(tab!=='library'||mode!=='mine')$('nav [data-id="library"]').classList.add('rosterNew');
    toast((old?'已补充':'已收录')+' · '+row.title+'　阵容库 / 自定义阵容');
  }
  // A scan always snapshots the current game. User edits in the library
  // and omissions from the collection preview cannot substitute a different team.
  function target(data,active){
    const current=observation(data);
    if(!current)return;
    const {ids,stage,title,original}=current;
    if(!title||!data.portraits||(stage?stage.index!==2||data.folded!==undefined:
      data.folded!==false||ids.length>10))return;
    const all=[...ids,...(stage?.temporary||[])];
    if(active&&active.some(id=>!all.includes(id)))return;
    const saved=teams.map(t=>t.archive).find(r=>r.original===original&&r.sourceTitle===title&&r.carry&&ids.includes(r.carry));
    const custom=teams.find(t=>t.archive.local&&t.archive.pinned&&t.archive.version===db.version&&
      t.heroes.length===ids.length&&t.heroes.every(h=>ids.includes(h.heroId))&&Season.blueprint95(db,t))?.archive;
    const record=custom||(saved?.units.length===ids.length&&saved.units.every(([id])=>ids.includes(id))?saved:null);
    const marked=data.carry||saved?.carry||(custom&&!custom.estimated&&custom.carry);
    const order=active||ids;
    const weight=id=>{
      if(!stage)return 0;
      const slot=stage.slots.find(s=>s.id===id);
      return (slot?.items.length||0)*100+(slot?.stars||0)*10+(heroes[id].price||0);
    };
    const priority=id=>order.includes(id)?order.indexOf(id):order.length;
    const carry=marked||ids.slice().sort((a,b)=>weight(b)-weight(a)||priority(a)-priority(b))[0];
    const units=ids.slice().sort((a,b)=>Number(b===carry)-Number(a===carry)).map(id=>[id,heroes[id].name]);
    const notes=Object.fromEntries(topics.filter(t=>t!=='我的备注'&&typeof data.notes?.[t]==='string')
      .map(t=>[t,data.notes[t].slice(0,400)]));
    const row={id:'mine-current',sourceId:record?.id,set:db.set,version:db.version,title,units,carry,estimated:!marked,
      notes:custom?{...notes,...custom.notes}:notes,portraits:true,stages:{...custom?.stages,...(stage?{2:stage}:{})},tasks:{},
      local:!!custom,changed:[],updated:Date.now()};
    const team=teamFor(row);
    if(team&&stage)for(const h of team.heroes){
      if(stage.slots.find(s=>s.id===h.heroId)?.items.length>=2)h.isCore=true;
    }
    return team;
  }
  function search(text){
    if(tab==='library'&&mode==='mine'&&!Guide.active()&&!Settings.visible())$('nav [data-id="library"]').classList.remove('rosterNew');
    return !text?teams:teams.filter(c=>[c.name,Season.blueprint95(db,c)?'史密斯95 史密奇95 卡奇丽95'+(Season.isRemix(c)?' 卡奇丽2.0 海之歌 芸阿娜 艾希 史密奇 十五 九五':''):'',...Object.values(c.archive.notes),...c.traits.map(t=>t.name),
      ...c.heroes.flatMap(h=>[h.heroName,short(h.heroName),...(heroes[h.heroId].aliases||[])])].join(' ').toLowerCase().includes(text));
  }
  function flags(c,showText=false){
    const a=c.archive;
    return [['starRoster','star','收藏',a.favorite],['pinRoster','pin','置顶',a.pinned]].map(([type,glyph,label,on])=>
      Actions.button('class="text rosterFlag" data-do="'+type+'" data-id="'+esc(c.compId)+'" aria-pressed="'+!!on+'"',
        glyph,(on?'取消':'')+label+' · '+c.name,null,showText?(on?'已':'')+label:undefined)).join('');
  }
  function html(rows,query){
    if(!rows.length){
      const hint=unreadable?esc(unreadable):query?'试试弈子名或运营关键词':
        '直接粘贴攻略图，或点右上角「一图流导入」。'+
        ($('#autoArchive').checked&&live?'也可以在游戏里打开阵容详情，停留几秒即可自动收录。':'');
      return '<div class="blank"><h2>'+(query?'未找到阵容':'自定义阵容')+'</h2>'+hint+'</div>';
    }
    return (unreadable?'<p class="smallnote" role="alert">'+esc(unreadable)+'</p>':'')+'<div class="rosterTable">'+rows.map(c=>{
      const a=c.archive,n=Object.keys(a.notes).length;
      const stages=stagesFor(a).map(s=>phase[s.index]).join(' / ');
      const meta=[a.version,c.heroes.length+' 人',stages||(a.local?'手动创建':'游戏识别'),n?n+' 条思路':'',a.edited?'已编辑':'',!a.carry?'主 C 待核对':''];
      return '<article class="rosterRow'+(a.pinned?' pinned':'')+'" data-do="detail" tabindex="0" data-comp="'+c.compId+'" data-id="'+c.compId+'">'+
        '<div class="rosterBar"><div><h3>'+esc(c.name)+'</h3><small>'+esc(meta.filter(Boolean).join(' · '))+'</small></div>'+
        Mains.button(c)+flags(c,true)+action('editRoster','edit','编辑阵容和思路',c.compId,'text',null,'编辑')+
        action('deleteRoster','trash','删除本机阵容',c.compId,'text',null,'删除')+
        action('useRoster','swords','本局使用 · '+c.name,c.compId,'copy',null,'本局使用')+'</div>'+
        '<div class="lineup">'+c.heroes.map(h=>face(h,false,false,h.isCarry)).join('')+'</div>'+
        (n?'<p>'+esc(a.notes['运营思路']||a.notes['我的备注']||Object.values(a.notes)[0])+'</p>':'')+'</article>';
    }).join('')+'</div>';
  }
  function notes(c,section){
    const a=c.archive;
    if(!a)return '';
    const special=Season.blueprint95(db,c);
    const sources=special?'<div class="rosterSources"><span>参考 · S19 '+esc(a.version)+'</span>'+
      [['smeech-rule','解锁条件'],['smeech-tempo','运营节奏'],['smeech-bench','留牌思路']].map(([id,title])=>
        '<span>'+title+'</span>'+action('source','link','查看'+title,id,'text')).join('')+'</div>':'';
    const origin=a.loadouts?'本机整理 · 自定义出装':a.local?special?'站位与装备取自游戏 · 换人按羁绊推算':'本机整理':a.changed.length?'本机整理':'游戏画面识别';
    const body=topics.filter(t=>a.notes[t]).map(t=>'<div class="rosterNote"><b>'+t+'</b><p>'+esc(a.notes[t])+'</p></div>').join('');
    const tasks=Object.entries(a.tasks).filter(([id])=>heroes[id]?.unlock).map(([id,desc])=>'<div class="rosterNote"><b>'+esc(heroes[id].name)+'</b><p>'+esc(desc)+'</p></div>').join('');
    return (body?section(special?'运营路线':'阵容笔记',origin)+body:'')+sources+
      (a.sources?.length?'<div class="rosterSources">构筑参考 · '+esc(a.buildVersion)+Notebook.sources(a.sources)+'</div>':'')+
      (tasks?'<details class="rosterTasks"><summary>解锁条件 · 游戏画面识别</summary>'+tasks+'</details>':'');
  }
  function positions(c,section,grid,equipment){
    const a=c.archive,list=stagesFor(a),stage=list.at(-1);
    const current=!a.boards?.[2]&&(a.loadouts||a.unitsEdited||!stage)?equipment(c,c.heroes,'自定义阵容'):'';
    if(!stage)return current;
    function diagram(s,personal){
      const units=s.slots.map(p=>{
        const h=heroes[p.id]?.name===p.name?heroes[p.id]:null;
        return {archived:true,heroId:h?.id||'',heroName:h?.name||'额外占位',heroStarNum:p.stars,price:h?.price,
          isCarry:p.id===s.carry,position:p.row+','+p.col};
      });
      const equips=s.slots.flatMap(p=>p.items.map(equipId=>({heroId:p.id,equipId})));
      const priority=s.priority.filter(id=>items[id]).map(id=>'<span title="'+esc(items[id].name)+'">'+image('i',id,'item')+'</span>').join('');
      return grid(units)+(priority?'<div class="rosterPriority">优先装备'+priority+'</div>':'')+
        equipment({equips,archive:a},units,personal?'自定义出装':'收录时出装');
    }
    const original=Object.values(a.stages).filter(s=>a.boards?.[s.index]).map(s=>'<details class="originalFormation"><summary>'+
      phase[s.index]+' · 收录原图'+(s.temporary?.length?'（左侧解锁参考，右侧成型）':'')+'</summary>'+diagram(s,false)+'</details>').join('');
    return current+section('阶段站位',stage.temporary?.length?'左侧解锁参考 · 右侧成型':'')+'<div id="rosterStages">'+
      list.map(s=>{
        const personal=!!a.boards?.[s.index];
        const tabs=list.map(t=>action('rosterStage','people',phase[t.index]+' · '+(t.temporary?.length?'任务组与成型组':t.population+' 人口'),
          t.index,'filter '+(t.index===s.index?'active':''),t.population-(t.temporary?.length||0),phase[t.index])).join('');
        return '<div data-phase="'+s.index+'" '+(s===stage?'':'hidden')+'><div class="quick">'+tabs+'<span class="smallnote">'+
          phase[s.index]+' · '+(personal?Formation.threshold(s)+' 级起':'游戏收录')+(s.carry?' · 主 C '+esc(heroes[s.carry].name):'')+'</span></div>'+diagram(s,personal)+'</div>';
      }).join('')+'</div>'+original;
  }
  function showStage(index){
    const stages=$$('#rosterStages [data-phase]');
    if(stages.some(s=>+s.dataset.phase===index))stages.forEach(s=>s.hidden=+s.dataset.phase!==index);
  }
  const board=()=>draft.boards[draft.index];
  const history=()=>draft.history[draft.index];
  function change(mutate,select=draft.selected,typing=false){
    const previous=board(),next=structuredClone(previous);
    mutate(next);
    if(!Formation.valid(next,draft.index,heroes,items))return;
    const changed=canonical(previous)!==canonical(next);
    if(changed){
      history().push(previous);
      if(history().length>30)history().shift();
      draft.boards[draft.index]=next;
    }
    draft.selected=select;
    renderBoard(typing);
    return changed;
  }
  function stage(index){
    const previous=draft.index;
    draft.index=index;draft.selected=board().carry;$('#rosterText').open=false;
    renderBoard();
    if(draft.picker==='notes')focusPhaseNote();
    if(index!==previous)Motion.pulse($('#rosterStageTabs input:checked+small'));
  }
  // Only animate the changed detail after the board is redrawn. The hex
  // itself remains stationary for pointer capture, hit testing and drops.
  const selectedPart=part=>$('#rosterBoardEditor [aria-pressed=true] '+part);
  function selectPiece(id){
    const changed=draft.selected!==id;
    draft.selected=id;
    renderBoard();
    if(changed)Motion.pulse(selectedPart('.hexTile img'));
  }
  function setCarry(id){
    if(!change(b=>{b.carry=id;},id||draft.selected))return;
    if(id)Motion.sparkle(selectedPart('.carryMark'));
    else Motion.pulse($('#rosterCarry svg'));
  }
  function place(id,point){
    if(!heroes[id])return;
    if(board().population>=Formation.capacity&&!Formation.piece(board(),id)&&!(point&&Formation.at(board(),point.row,point.col))){
      $('#rosterInfo').textContent='棋盘已满，拖到已有弈子上可替换';
      return;
    }
    const from=Formation.piece(board(),id);
    if(!change(b=>Formation.place(b,heroes[id],point),id))return;
    const portrait=selectedPart('.hexTile img');
    if(from&&point)Motion.enter(portrait,5*Math.sign(from.col-point.col),5*Math.sign(from.row-point.row));
    else Motion.pulse(portrait);
  }
  function equip(item,id=draft.selected){
    const unit=Formation.piece(board(),id);
    if(!unit||unit.items.length>=3){
      $('#rosterInfo').textContent=unit?'装备已满，点击装备可卸下':'先在棋盘选中接收装备的弈子';
      return;
    }
    if(change(b=>Formation.piece(b,id).items.push(item),id)){
      Motion.sparkle(selectedPart('.unitGear img:last-child'),'peach');
    }
  }
  function renderPool(){
    const kind=draft.picker;
    if(kind!=='h'&&kind!=='i')return;
    const pool=$('#rosterPool'),query=$('#rosterQuery').value.trim().toLowerCase();
    const list=kind==='h'?db.heroes.slice().sort((a,b)=>a.price-b.price):
      db.items.slice().sort((a,b)=>Number(b.type==='成型装备')-Number(a.type==='成型装备'));
    const matches=list.filter(o=>(kind!=='h'||!draft.cost||o.price===draft.cost)&&
      (!query||[o.name,o.baseName,o.type,o.price,...(o.aliases||[]),...(o.traits||[])].join(' ').toLowerCase().includes(query)));
    const worn=kind==='i'?Formation.piece(board(),draft.selected)?.items:null;
    pool.innerHTML=matches.map(o=>{
      const disabled=kind==='h'&&Formation.piece(board(),o.id);
      const count=worn?.filter(id=>id===o.id).length;
      const title=(disabled?'已上场 · ':kind==='h'?'上场 · ':'装备 · ')+o.name+
        (kind==='h'?' · '+o.price+' 费 · '+o.traits.join('、'):count?' · 已装备 '+count+' 件':'');
      return '<div class="rosterChoice"><button type="button" data-kind="'+kind+'" data-choice="'+esc(o.id)+'" style="--price:'+
        (accent[o.price]||'var(--frame)')+'" aria-label="'+esc(title)+'"'+(disabled?' disabled':'')+
        (count?' data-equipped="'+count+'"':'')+'>'+image(kind,o.id)+
        (disabled?icon('check'):'')+'</button><small>'+esc(o.name)+'</small></div>';
    }).join('')||'<span class="smallnote">没有匹配结果</span>';
  }
  function focusPhaseNote(){
    const field=$('#rosterFields [data-note="'+Formation.topics[draft.index]+'"]');
    for(const label of $$('#rosterFields label'))label.classList.toggle('phaseNote',label===field?.parentNode);
    $('#rosterFields').scrollTop=0;
  }
  function pick(kind){
    draft.picker=kind;
    $('#rosterPicker').hidden=kind!=='h'&&kind!=='i';
    $('#rosterCosts').hidden=kind!=='h';
    $('#rosterFields').hidden=kind!=='notes';
    $('#studio').hidden=kind!=='ai';
    $('#rosterTools input[value="'+kind+'"]').checked=true;
    $('#rosterEquip').setAttribute('aria-expanded',String(kind==='i'));
    const input=$('#rosterQuery');
    input.value='';draft.cost=0;$('#rosterCosts input').checked=true;
    input.placeholder=kind==='h'?'搜索弈子、羁绊或费用':'搜索装备名或类型';
    renderPool();$('#rosterPool').scrollTop=0;
    if(kind==='notes')focusPhaseNote();
  }
  function traitPreview(slots){
    const counts=new Map(),stars=new Map();
    for(const p of slots)stars.set(p.id,Math.max(stars.get(p.id)||1,p.stars||1));
    for(const [id,star] of stars)for(const name of new Set(heroes[id]?.traits))
      counts.set(name,(counts.get(name)||0)+SeasonRules.traitWeight(db,name,star));
    return [...counts].map(([name,n])=>{
      const t=traitMap[name],need=SeasonRules.tiers(t?.numList),unit=SeasonRules.traitUnit(db,name);
      const badge=n?n+(unit==='星'?unit:''):'待核对';
      const hint=!n?'需额外条件，仅凭站位无法判断':need.length?need.join(' / ')+' '+unit:'档位待核对';
      return {t,name,n,active:need.length>0&&n>=need[0],badge,hint};
    }).sort((a,b)=>b.active-a.active||b.n-a.n).map(({t,name,active,badge,hint})=>
      '<span class="'+(active?'active':'')+'" title="'+esc(name+' · '+hint)+'">'+(t?image('t',t.id):icon('hex'))+
      '<b>'+badge+'</b>'+esc(name)+'</span>').join('');
  }
  function cell(row,col){
    const p=Formation.at(board(),row,col),coords='第 '+row+' 排第 '+col+' 格';
    const attrs='type="button" data-row="'+row+'" data-col="'+col+'"';
    if(!p)return '<button '+attrs+' aria-label="'+coords+' · 空位"><span class="hexTile">'+icon('plus')+'</span></button>';
    const carry=p.id===board().carry;
    const title=p.name+(carry?' · 主 C':'')+(p.stars?' · '+p.stars+' 星':'')+' · '+coords+(p.items.length?' · '+p.items.map(i=>items[i].name).join('、'):'');
    return '<button '+attrs+' data-board-unit="'+p.id+'" aria-label="'+esc(title)+'" aria-pressed="'+(p.id===draft.selected)+
      '" style="--price:'+(accent[heroes[p.id].price]||accent[0])+'"><span class="hexTile" data-name="'+esc(p.name)+'">'+image('h',p.id)+'</span>'+
      (carry?'<i class="carryMark"></i>':'')+(p.stars?'<span class="unitStars">'+icon('star').repeat(p.stars)+'</span>':'')+
      '<span class="unitGear">'+p.items.map(i=>image('i',i)).join('')+'</span></button>';
  }
  function selection(){
    const {slots,carry}=board(),p=Formation.piece(board(),draft.selected);
    $('#rosterEmpty').hidden=!!p;$('#rosterBuild').hidden=!p;
    if(!p)return;
    $('#rosterPortrait').innerHTML=image('h',p.id);
    $('#rosterHolder').innerHTML=slots.map(s=>'<option value="'+s.id+'">'+esc(s.name)+'</option>').join('');
    $('#rosterHolder').value=p.id;
    $('#rosterHolder').title=p.name;
    $('#rosterCarry').setAttribute('aria-pressed',String(carry===p.id));
    Actions.set($('#rosterCarry'),'sword',carry===p.id?'取消本阶段主 C':'设为本阶段主 C · '+p.name,
      carry===p.id?'取消主 C':'设为主 C');
    Actions.set($('#rosterStar'),'star','目标星级 · '+(p.stars||'不限')+'，点击切换');
    $('#rosterStar').dataset.stars=p.stars||'';
    $('#rosterGear').innerHTML=[0,1,2].map(n=>p.items[n]?
      '<button type="button" data-unequip="'+n+'" aria-label="卸下 · '+esc(items[p.items[n]].name)+'">'+image('i',p.items[n])+'</button>':
      Actions.button('type="button" data-add-gear','gearAdd','为'+p.name+'添加装备')).join('');
  }
  function validate(){
    const last=draft.boards[2],missing=!last.slots.length,title=$('#rosterTitle').value.trim();
    const populated=draft.boards.filter(b=>b.population);
    const overlap=populated.some((b,i)=>i>0&&Formation.threshold(populated[i-1])>=Formation.threshold(b));
    const invalid=!!unreadable||!!draft.error||missing||!title||overlap;
    $('#rosterSave').disabled=invalid||draft.use&&!last.carry;
    $('#rosterApply').disabled=invalid||!last.carry||mismatch;
    $('#rosterInfo').textContent=unreadable||draft.error||(overlap?'请让前期、中期、后期的启用等级依次升高':missing?'请先在后期棋盘放置弈子':!title?'请填写阵容名':
      last.carry?'后期主 C · '+heroes[last.carry].name+'　·　'+last.population+' 人':'在后期选中弈子，点「设为主 C」');
  }
  function renderBoard(typing=false){
    const b=board(),{slots,carry}=b;
    if(!Formation.piece(b,draft.selected))draft.selected=carry||slots[0]?.id||null;
    for(const input of $$('#rosterStageTabs input')){
      const index=+input.dataset.stageEdit;
      input.checked=draft.index===index;
      input.nextElementSibling.textContent=draft.boards[index].population;
    }
    $('#rosterBoardCopy').disabled=!draft.boards[draft.index-1]?.population;
    $('#rosterBoardUndo').disabled=!history().length;
    $('#rosterBoardClear').disabled=!slots.length;
    $('#rosterBoardHint').textContent=slots.length?'拖动换位 · 右键下场':'将右侧弈子拖入空格';
    $('#rosterCount').textContent=String(slots.length);
    const level=$('#rosterLevel');
    level.options[0].textContent='自动 · '+Formation.threshold({...b,level:0})+' 级起';
    level.value=b.level||0;
    $('#rosterBoardEditor').innerHTML=[1,2,3,4].map(row=>'<div class="formationRow">'+
      [1,2,3,4,5,6,7].map(col=>cell(row,col)).join('')+'</div>').join('');
    $('#rosterTraits').innerHTML=traitPreview(slots)||'<span>上场后显示羁绊</span>';
    $('#rosterChosenLabel').textContent=phase[draft.index]+(slots.length?' · 点头像选主 C':'阵容');
    $('#rosterFaces').innerHTML=slots.map(p=>'<span class="rosterUnit'+(p.id===carry?' carry':'')+'"><button type="button" data-unit="'+p.id+
      '" aria-pressed="'+(p.id===carry)+'" aria-label="'+esc(p.name)+' · 选为主 C">'+image('h',p.id)+'</button>'+
      Actions.button('type="button" data-drop="'+p.id+'"','close','下场 · '+p.name)+'</span>').join('');
    if(!typing)$('#rosterUnits').value=slots.map(p=>p.name).join(' ');
    draft.error='';selection();renderPool();validate();
  }
  // Poster imports always start a fresh draft. Recheck the catalogue in case
  // a data sync completed while the player was looking at the preview.
  function checkedPoster(value){
    if(draft||form().inert)throw new Error('请先完成当前的阵容编辑');
    if(!value||value.set!==db.set||value.set!==season||value.version!==db.version)throw new Error('赛季或版本已变化，请重新识别');
    if(!Array.isArray(value.boards)||value.boards.length!==3||
      !Array.from(value.boards).every((b,i)=>b===null||b?.level&&Formation.valid(b,i,heroes,items)))throw new Error('棋盘资料已变化，请重新识别');
    return PosterDraft.read({...value,boards:value.boards.filter(Boolean).map(Formation.wire)},db);
  }
  function editPoster(value){
    edit(null,false,checkedPoster(value));
    return true;
  }
  // Both entry points construct the same record. Only the editor can supply
  // an existing ID, changed notes, a game observation or an AI proposal.
  function editedRow({id,base,boards:stages,history,proposal,notes:initial},title,fields){
    const final=stages[2],carry=final.carry;
    const {team}=E.customTeam('',final.slots.map(p=>p.name).join(' '),db,true);
    if(!team)throw new Error('请核对本赛季的弈子名称和形态');
    const old=id?find(id)?.archive:{id:'mine-'+crypto.randomUUID(),set:db.set,version:db.version,local:true,
      units:[],sourceTitle:'',original:team.heroes.map(h=>h.heroId).sort().join(','),notes:base?.notes||{},
      changed:base?.changed||[],stages:base?.stages||{},tasks:base?.tasks||{}};
    if(!old)throw new Error('原阵容已删除，请重新打开');
    if(!id&&records.some(r=>r.id===old.id))throw new Error('新阵容编号冲突，请重试');
    const notes={...old.notes},changed=new Set(old.changed);
    for(const [t,value] of fields){
      const s=value.trim();
      if((initial?.[t]||'')===s)continue;
      if(s)notes[t]=s;else delete notes[t];
      changed.add(t);
    }
    const units=team.heroes.map(h=>[h.heroId,h.heroName]).sort((a,b)=>Number(b[0]===carry)-Number(a[0]===carry));
    const boards={...old.boards};
    for(const b of stages.filter(Boolean)){
      if(history?.[b.index].length||(!id&&(b.population||base?.boards?.[b.index]))||proposal&&!proposal.keep)boards[b.index]=b;
    }
    const unitsEdited=old.unitsEdited||!!boards[2]||old.carry!==carry||JSON.stringify(old.units)!==JSON.stringify(units);
    const row={...old,unitsEdited,title:title.trim(),units,carry,notes,edited:true,changed:[...changed],updated:Date.now()};
    // Never replace game-page observations with placements made in the editor.
    if(Object.keys(boards).length)row.boards=boards;
    if(boards[2])row.loadouts=Object.fromEntries(boards[2].slots.map(p=>[p.id,p.items]));
    if(old.carry!==row.carry)delete row.estimated;
    if(proposal){row.sources=proposal.sources;row.buildVersion=db.version;}
    return row;
  }
  const posterSaves=new WeakMap();
  function fileError(){
    const reason=RosterFile.problem||unreadable;
    if(/其他位置修改|已更改/.test(reason))return '阵容文件已更改，请重启后再保存';
    if(/32 MiB/.test(reason))return '阵容文件超过 32 MiB，未保存';
    if(/不能使用链接/.test(reason))return '阵容文件和目录不能使用链接';
    if(/格式|损坏/.test(reason))return '阵容文件格式有误，请检查后重启';
    return '阵容未保存，请检查写入权限和剩余空间后重启';
  }
  async function commitPoster(value){
    // A failed previous write rolls the entire queue back. Never build on
    // the optimistic copy or retry against a stale season after waiting.
    while(RosterFile.pending)if(!await RosterFile.flush())throw new Error(fileError());
    if(RosterFile.problem||unreadable)throw new Error(fileError());
    const {boards,title,notes}=checkedPoster(value);
    const row=editedRow({boards},title,[['我的备注',notes]]);
    // The preview stays put until the native write succeeds. Its caller then
    // opens the personal list once, without an optimistic coach refresh.
    const write=store(row,false,undefined,{paint:false,report(message){throw new Error(message);}});
    if(!await write)throw new Error(fileError());
    return true;
  }
  async function savePoster(value){
    if(!value||typeof value!=='object')throw new Error('请先识别阵容');
    if(posterSaves.has(value))return posterSaves.get(value);
    const saving=commitPoster(value);
    posterSaves.set(value,saving);
    try{return await saving;}
    catch(error){posterSaves.delete(value);throw error;}
  }
  function edit(c,use,poster){
    const saved=source(c),base=saved?.archive||c?.archive;
    const roster=c?E.playable(c):[];
    const ids=base?base.units.map(u=>u[0]):roster.map(h=>h.heroId);
    const loadouts={...base?.loadouts};
    if(c&&!base)for(const {heroId,equipId} of c.equips||[]){
      if(items[equipId]&&ids.includes(heroId))(loadouts[heroId]??=[]).push(equipId);
    }
    const active=Lineup.custom;
    const locked=!!c&&boardNow().lock==='imported'&&(active===c||!!saved&&source(active)===saved);
    const carry=poster?poster.boards[2].carry:base?base.carry:roster.find(h=>h.isCarry)?.heroId;
    const boards=phase.map((_,i)=>{
      if(poster?.boards[i])return poster.boards[i];
      if(base?.boards?.[i])return structuredClone(base.boards[i]);
      const raw=base?.stages?.[i];
      const members=i===2?ids:raw?.slots.filter(p=>p.id&&!raw.temporary?.includes(p.id)).map(p=>p.id)||[];
      return Formation.build(i,members,heroes,i===2?carry:null,id=>{
        if(i!==2)return Formation.piece(raw,id);
        const h=roster.find(h=>h.heroId===id);
        const [row,col]=h?.position?.split(',').map(Number)||[];
        const p=slotFor(base,id)||{row,col,stars:h?.heroStarNum};
        return {...p,items:gearFor(loadouts,id,p)};
      });
    });
    draft={base,id:saved?.compId,set:db.set,posterVersion:poster?.version,use,notes:base?.notes||{},active:locked?active:null,
      boards,history:[[],[],[]],index:2,selected:carry,picker:'h',cost:0};
    $('#rosterHeading').textContent=poster?'核对识图阵容':!c?'新建阵容':use?'选择本局主 C':!saved?'另存为自定义阵容':'编辑阵容';
    $('#rosterSubtitle').textContent=poster?'S'+db.set+' · 保存后加入阵容库':locked?'本局锁定 · 另存不换阵':'S'+db.set+' · 自定义构筑';
    $('#rosterTitle').value=poster?.title||base?.title||c?.name||'';
    $('#rosterText').open=false;
    const fields=topics.filter(t=>draft.notes[t]||['运营思路','前期过渡','中期运营','后期运营','我的备注'].includes(t));
    $('#rosterFields').innerHTML=fields.map(t=>'<label>'+t+'<textarea rows="3" maxlength="800" data-note="'+t+'"></textarea></label>').join('');
    for(const el of $$('#rosterFields textarea'))el.value=poster&&el.dataset.note==='我的备注'?poster.notes:draft.notes[el.dataset.note]||'';
    Actions.set($('#rosterSave'),use?'swords':'save',use?'保存并设为本局目标':locked?'仅保存到阵容库':'保存阵容',
      use?'保存并用于本局':locked?'仅保存':'保存阵容');
    $('#rosterApply').hidden=use||!locked;
    $('#rosterMain').checked=!!saved&&Mains.has(saved);
    $('#rosterCosts').innerHTML=[0,...new Set(db.heroes.map(h=>h.price).sort((a,b)=>a-b))].map(n=>
      '<label style="--price:'+(n?accent[n]:'var(--light)')+'"><input type="radio" name="price" value="'+n+'">'+(n||'全部')+'</label>').join('');
    Studio.reset();
    pick(poster?.notes?'notes':'h');renderBoard();
    form().showPopover();
    $('#rosterFields').scrollTop=$('#studio').scrollTop=0;
    if(poster?.notes)$('#rosterFields').scrollTop=$('#rosterFields').scrollHeight;
  }
  async function handle(action,id,el){
    if(action==='buildTeam'){edit(null,false);pick('ai');$('#studioIdea').focus();return;}
    if(action==='newRoster'){edit(null,false);return;}
    const c=action==='editRoster'?Lineup.find(id):find(id);
    if(!c)return;
    if(action==='starRoster'||action==='pinRoster'){
      const prop=action==='starRoster'?'favorite':'pinned',on=!c.archive[prop];
      const row={...c.archive,updated:Date.now()};
      if(on)row[prop]=true;else delete row[prop];
      const mark=LiveDesk.remember(el);
      const saved=store(row);
      LiveDesk.restore(mark,true);
      const committed=await saved&&row.set===season&&find(id);
      if(committed&&!!committed.archive[prop]===on){
        if(el)Sounds.play(on?'star':'release');
        if(on&&mark?.tab===tab)Motion.reward(action,c.compId,mark.point);
        toast((on?'已':'已取消')+(prop==='favorite'?'收藏':'置顶')+' · '+c.name);
      }
      return;
    }
    if(action==='deleteRoster'){
      if(!el.dataset.yes){
        el.dataset.yes='1';Actions.set(el,'check','再次点击删除 · '+c.name,'确认删除');Actions.hint(el,true);
        setTimeout(()=>{if(el.isConnected){delete el.dataset.yes;Actions.set(el,'trash','删除本机阵容','删除');}},3500);
        return;
      }
      const write=store(c.archive,true);
      if(write){
        deleted.add(c.archive.original+'|'+c.archive.sourceTitle);
        for(const s of Object.values(c.archive.stages))deleted.add(s.slots.filter(p=>p.id).map(p=>p.id).sort().join(',')+'|'+c.archive.sourceTitle);
        if(!await write||c.archive.set!==season)return;
        Mains.change(id,'remove');
        render(true);
        toast('已删除 · '+c.name);
      }
      return;
    }
    const use=action==='useRoster';
    if(use&&mismatch)return toast('赛季不符，当前目标未更改');
    if(use&&c.archive.carry)return Lineup.useRoster(c);
    edit(c,use);
    if(use)Sounds.play('tap');
  }
  function init(){
    $('#rosterClose').onclick=()=>form().hidePopover();
    form().addEventListener('beforetoggle',e=>{if(e.newState==='closed'){Studio.cancel();draft=null;}});
    $('#rosterTitle').oninput=validate;
    $('#rosterLevel').innerHTML=Array.from({length:11},(_,n)=>'<option value="'+n+'">'+(n?n+' 级起':'自动')+'</option>').join('');
    $('#rosterLevel').onchange=e=>change(b=>{b.level=+e.target.value;});
    $('#rosterUnits').oninput=e=>{
      const raw=e.target.value,{team,error}=E.customTeam('',raw,db,true);
      if(raw.trim()&&error){draft.error=error;validate();return;}
      const ids=team?.heroes.map(h=>h.heroId)||[],b=board();
      const next=Formation.build(draft.index,ids,heroes,b.carry,id=>Formation.piece(b,id));
      change(target=>Object.assign(target,next),draft.selected,true);
    };
    $('#rosterPick').onclick=()=>{pick('h');$('#rosterQuery').focus();};
    $('#rosterEquip').onclick=()=>pick('i');
    $('#rosterDone').onclick=()=>pick('h');
    $('#rosterTools').onchange=e=>pick(e.target.value);
    $('#rosterCosts').onchange=e=>{draft.cost=+e.target.value;renderPool();$('#rosterPool').scrollTop=0;};
    $('#rosterQuery').oninput=()=>{renderPool();$('#rosterPool').scrollTop=0;};
    $('#rosterQuery').onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)e.preventDefault();};
    $('#rosterStageTabs').onchange=e=>stage(+e.target.dataset.stageEdit);
    $('#rosterBoardCopy').onclick=()=>{
      const prev=draft.boards[draft.index-1];
      if(prev?.population)change(b=>Object.assign(b,structuredClone(prev),{index:draft.index,level:b.level||0}),prev.carry);
    };
    $('#rosterBoardUndo').onclick=()=>{
      if(!history().length)return;
      draft.boards[draft.index]=history().pop();
      renderBoard();
    };
    $('#rosterBoardClear').onclick=()=>change(b=>{b.slots=[];b.carry=null;b.population=0;});
    const remove=id=>change(b=>Formation.remove(b,id));
    $('#rosterBoardRemove').onclick=()=>remove(draft.selected);
    $('#rosterHolder').onchange=e=>selectPiece(e.target.value);
    $('#rosterCarry').onclick=()=>setCarry(board().carry===draft.selected?null:draft.selected);
    $('#rosterStar').onclick=()=>{
      const p=Formation.piece(board(),draft.selected),stars=p.stars>=3?0:p.stars+1;
      if(!change(b=>{Formation.piece(b,draft.selected).stars=stars;}))return;
      if(stars===3)Motion.sparkle(selectedPart('.unitStars'));
      else Motion.pulse(stars?selectedPart('.unitStars'):$('#rosterStar svg'));
    };
    $('#rosterGear').onclick=e=>{
      const btn=e.target.closest('button');
      if(!btn)return;
      if(btn.hasAttribute('data-add-gear'))pick('i');
      else if(change(b=>Formation.piece(b,draft.selected).items.splice(+btn.dataset.unequip,1))){
        Motion.pulse($('#rosterGear [data-add-gear] svg'));
      }
    };
    $('#rosterPool').onclick=e=>{
      const el=e.target.closest('[data-choice]:not(:disabled)');
      if(!el)return;
      if(el.dataset.kind==='i')equip(el.dataset.choice);
      else place(el.dataset.choice);
    };
    $('#rosterFaces').onclick=e=>{
      const {drop,unit}=e.target.closest('button')?.dataset||{};
      if(drop)remove(drop);
      if(unit)setCarry(unit);
    };
    const point=el=>({row:+el.dataset.row,col:+el.dataset.col});
    $('#rosterBoardEditor').onclick=e=>{
      const el=e.target.closest('[data-row]');
      if(!el)return;
      if(el.dataset.boardUnit)selectPiece(el.dataset.boardUnit);
      else if(draft.selected)place(draft.selected,point(el));
    };
    $('#rosterBoardEditor').oncontextmenu=e=>{
      const el=e.target.closest('[data-board-unit]');
      if(el){e.preventDefault();remove(el.dataset.boardUnit);}
    };
    Formation.bindDrag(form(),({id,kind,placed},target)=>{
      if(!draft)return;
      if(kind==='i'){
        if(target.dataset.boardUnit)equip(id,target.dataset.boardUnit);
      }else if(target.dataset.row)place(id,point(target));
      else if(placed)remove(id);
    });
    form().onsubmit=async e=>{
      e.preventDefault();
      if(!draft||form().inert)return;
      const {active}=draft,carry=draft.boards[2].carry;
      if(draft.posterVersion&&draft.posterVersion!==db.version){
        $('#rosterInfo').textContent='赛季资料已更新，请重新识别';
        return;
      }
      validate();
      const apply=e.submitter===$('#rosterApply');
      if($('#rosterSave').disabled||draft.set!==db.set)return;
      if(apply&&(!active||active!==Lineup.custom||boardNow().lock!=='imported'||mismatch||!carry)){
        $('#rosterInfo').textContent='本局目标已变更，请仅保存到阵容库';
        return;
      }
      const use=draft.use||apply;
      if($('#rosterMain').checked&&!carry){$('#rosterInfo').textContent='请在后期选择主 C，再加入主玩阵容';return;}
      let row;
      try{
        const fields=Array.from($$('#rosterFields textarea'),el=>[el.dataset.note,el.value]);
        row=editedRow(draft,$('#rosterTitle').value,fields);
      }catch(error){$('#rosterInfo').textContent=error.message;return;}
      const editing=draft,prior=Lineup.custom,lock=boardNow().lock;
      const write=store(row);
      if(!write)return;
      form().inert=true;
      const ok=await write;
      form().inert=false;
      if(draft!==editing||row.set!==season)return;
      if(!ok){validate();return;}
      const saved=find(row.id);
      if(!saved)return;
      const cue=Mains.has(saved)!==$('#rosterMain').checked?Mains.change(row.id,'toggle'):'tap';
      if(draft.proposal&&$('#saveKnowledge').checked){
        const {notes}=row;
        const fields=Object.keys(draft.proposal.notes).filter(k=>notes[k]);
        if(fields.length)Notebook.remember(saved,{...draft.proposal,notes:Object.fromEntries(fields.map(k=>[k,notes[k]]))});
      }
      form().hidePopover();
      if(use&&!mismatch&&Lineup.custom===prior&&boardNow().lock===lock)Lineup.useRoster(saved);
      else{
        Sounds.play(cue);
        if(tab==='library'&&editing.posterVersion)showSavedPoster();else render(true);
        toast(active?'已保存到阵容库，本局仍用原阵容':'已保存 · '+row.title);
      }
    };
  }
  function snapshot(){
    if(!draft)return;
    const final=draft.boards[2];
    const units=final.slots.map(p=>p.id).sort((a,b)=>Number(b===final.carry)-Number(a===final.carry));
    return {units,gear:Object.fromEntries(final.slots.map(p=>[p.id,[...p.items]])),boards:draft.boards.map(b=>Formation.wire(b))};
  }
  function applyPlan(plan){
    if(!draft)return;
    if(!plan.keep){
      const boards=Formation.proposal(plan,heroes,items);
      if(!boards){$('#rosterInfo').textContent='三阶段棋盘不完整，原草稿已保留';return false;}
      for(const b of boards){
        const old=draft.boards[b.index];
        if(canonical(old)!==canonical(b)){
          const stack=draft.history[b.index];
          stack.push(old);if(stack.length>30)stack.shift();
          draft.boards[b.index]=b;
        }
      }
      if(!$('#rosterTitle').value.trim())$('#rosterTitle').value=plan.title||heroes[boards[2].carry].name+' · 自定义';
      stage(0);
    }
    for(const k of topics){
      if(!plan.notes[k]||k==='我的备注')continue;
      let el=$('#rosterFields [data-note="'+k+'"]');
      if(!el){
        const label=document.createElement('label');label.textContent=k;el=document.createElement('textarea');
        el.rows=2;el.maxLength=800;el.dataset.note=k;label.append(el);$('#rosterFields').append(label);
      }
      el.value=plan.notes[k];
    }
    draft.proposal=plan;$('#saveKnowledgeLabel').hidden=false;$('#saveKnowledge').checked=true;
    pick('notes');validate();$('#rosterInfo').textContent=plan.keep?'已更新运营，棋盘不变':'三阶段已摆好，切换棋盘核对后保存';
    return true;
  }
  return {init,sync,load,prepare,snapshot,applyPlan,editPoster,savePoster,all:()=>teams.slice(),firstPinned,flags,receive,observation,target,find,source,search,html,notes,positions,showStage,handle,get count(){return teams.length;}};
})();

// One player action authorizes one change. Ordinary collection events can
// never enter this path, even while the player is switching back to the game.
const TargetScan=(()=>{
  let sequence=Date.now(),request=0,until=0,timeout,applied=null,hint='';
  function buttons(){
    for(const el of $$('[data-do=scanTarget]')){
      el.setAttribute('aria-pressed',String(!!request));
      Actions.set(el,request?'close':'scanTeam',request?'取消识别本局阵容':'识别游戏内阵容并设为本局目标',
        request?'取消识别':'识别阵容');
    }
  }
  function cancel(){
    if(!request)return;
    clearTimeout(timeout);
    request=0;until=0;applied=null;hint='';
    buttons();send('scanTarget',{request:0});
    lastBoard='';
  }
  function toggle(){
    if(request){cancel();render(true);Sounds.play('tap');toast('已取消，目标未变');return;}
    if(!db||mismatch||source==='replay')return toast('请在当前赛季的实时对局中识别');
    Lineup.close();
    request=++sequence;
    until=Date.now()+30000;
    hint='30 秒内打开游戏「收藏阵容」，长名单请点「后期」';
    buttons();
    const token=request;
    timeout=setTimeout(()=>{
      if(request!==token)return;
      cancel();render(true);toast('未核对到完整阵容，目标未变');
    },30000);
    send('scanTarget',{request});
    if(tab!=='live')showTab('live');else render(true);
  }
  function observe(page,pick){
    if(!request||!live||source!=='live'||mismatch||Date.now()>=until)return;
    if(page==='checking')hint='正在核对头像，请停留片刻';
    if(page==='incomplete')hint='名单不完整，请展开阵容「后期」';
    if(page!=='read'||pick?.request!==request)return;
    const data=pick.record,current=Roster.observation(data);
    if(!current)return;
    if(data.folded===true){
      applied=current.ids;
      hint='已找到应用中的阵容，请打开「后期」查看完整名单';
    }else if(current.stage&&current.stage.index!==2){
      hint='这是过渡阵容，请切换到「后期」';
      if($('#autoArchive').checked)Roster.receive(data);
    }else{
      const team=Roster.target(data,data.folded===false?null:applied);
      if(!team){hint='请核对已应用的阵容，打开它的「后期」页';return;}
      cancel();
      if($('#autoArchive').checked)Roster.receive(data);
      signal='阵容详情 · 已锁定 '+team.name;
      Lineup.useRoster(team,true);
    }
  }
  return {toggle,cancel,observe,get pending(){return !!request;},get request(){return request;},get hint(){return hint;}};
})();
