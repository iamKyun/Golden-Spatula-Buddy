'use strict';
// Game-page OCR belongs to this device and season. It never extends the ranked pool.
const Roster=(()=>{
  const topics=['运营思路','阵容分析','前期过渡','中期运营','后期运营','搜牌节奏','装备分析','强化符文','站位分析','克制分析','我的备注'];
  const form=()=>$('#rosterForm');
  const sync=()=>send('archiveLineups',{enabled:$('#autoArchive').checked});
  const deleted=new Set();
  let key='',records=[],teams=[],draft=null,unreadable=false;
  const phase=['前期','中期','后期'];
  const latest=a=>a?.stages?.[2]||a?.stages?.[1]||a?.stages?.[0];
  function teamFor(row){
    if(row?.set!==db.set||!/^mine-[a-z0-9-]+$/.test(row.id)||!Array.isArray(row.units)||
      !row.units.every(u=>Array.isArray(u)&&typeof u[0]==='string'&&heroes[u[0]]?.name===u[1])||
      !row.units.length||typeof row.title!=='string'||!row.notes)return;
    const {team}=E.customTeam('',row.units.map(u=>u[1]).join(' '),db);
    if(!team||team.heroes.some((h,i)=>h.heroId!==row.units[i][0])||
      (row.carry&&team.heroes[0].heroId!==row.carry))return;
    if(!row.stages||!row.tasks||!Array.isArray(row.changed)||Object.values(row.stages).some(stage=>
      ![0,1,2].includes(stage?.index)||!Array.isArray(stage.priority)||!Array.isArray(stage.slots)||
      stage.slots.some(s=>!Array.isArray(s?.items)||s.id!==null&&heroes[s.id]?.name!==s.name)))return;
    if(!row.carry)team.heroes[0].isCarry=team.heroes[0].isCore=false;
    const final=latest(row);
    for(const h of team.heroes){
      const slot=final?.slots.find(s=>s.id===h.heroId);
      if(!slot)continue;
      h.position=slot.row+','+slot.col;
      if(slot.stars)h.heroStarNum=slot.stars;
      for(const equipId of slot.items)if(items[equipId])team.equips.push({heroId:h.heroId,equipId});
    }
    return {...team,compId:row.id,name:row.title,archive:row};
  }
  function refresh(rows){
    records=rows;
    teams=records.map(teamFor).filter(Boolean);
  }
  function load(){
    const next='buddyGameRosters1:'+db.set;
    if(next!==key)deleted.clear();
    key=next;
    if(draft&&draft.set!==db.set)form().hidePopover();
    try{
      const rows=JSON.parse(localStorage.getItem(key)||'[]');
      unreadable=!Array.isArray(rows);
      refresh(unreadable?[]:rows);
    }catch{unreadable=true;refresh([]);}
  }
  const find=id=>teams.find(c=>c.compId===id);
  function store(row,remove=false){
    if(unreadable){toast('本机阵容表读取失败，已保留原数据');return false;}
    const rows=records.filter(r=>r?.id!==row.id);
    if(!remove){
      if(!teamFor(row))return false;
      rows.unshift(row);
    }
    if(rows.length>200&&!remove){toast('本赛季已收录 200 套，请先整理我的阵容');return false;}
    try{localStorage.setItem(key,JSON.stringify(rows));}
    catch{toast('本机存储空间不足，阵容未保存');return false;}
    refresh(rows);
    if(tab==='library'&&!compact)renderList(boardNow());
    return true;
  }
  function readStage(s,ids){
    if(!s||![0,1,2].includes(s.index)||s.population!==ids.length||!Array.isArray(s.slots)||
       s.slots.length>ids.length+3||new Set(s.slots.map(k=>k.row+','+k.col)).size!==s.slots.length)return;
    const slots=[];
    for(const p of s.slots){
      if(!Number.isInteger(p.row)||p.row<1||p.row>4||!Number.isInteger(p.col)||p.col<1||p.col>7||
        (p.id!==null&&!ids.includes(p.id)))return;
      slots.push({id:p.id,name:heroes[p.id]?.name||'',row:p.row,col:p.col,stars:[1,2,3,4].includes(p.stars)?p.stars:0,
        items:Array.isArray(p.items)?p.items.filter(id=>items[id]?.name).slice(0,3):[]});
    }
    if(ids.some(id=>slots.filter(s=>s.id===id).length!==1))return;
    return {index:s.index,population:ids.length,slots,priority:Array.isArray(s.priority)?s.priority.filter(id=>items[id]?.name).slice(0,3):[]};
  }
  function receive(data){
    const ids=data?.ids;
    if(!db||data?.set!==db.set||data.version!==db.version||!Array.isArray(ids)||ids.length<(data.stage?2:3)||ids.length>12||
      new Set(ids).size!==ids.length||ids.some(id=>typeof id!=='string'||!heroes[id]?.name)||
      (data.carry&&!ids.includes(data.carry)))return;
    const stage=readStage(data.stage,ids);
    if(data.stage&&!stage)return;
    const original=ids.slice().sort().join(',');
    const title=typeof data.title==='string'?data.title.trim().slice(0,40):'';
    if(deleted.has(original+'|'+title))return;
    const same=teams.map(c=>c.archive).filter(r=>r.original===original);
    let old=same.find(r=>r.sourceTitle===title)||(same.length===1&&(!title||!same[0].sourceTitle)?same[0]:null);
    if(stage&&!old&&title){
      // Changing the stage replaces the visible units. Merge different stages
      // only for a single unambiguous title. Preserve same-title variants.
      const matches=teams.map(c=>c.archive).filter(r=>r.sourceTitle===title&&r.stages);
      const exact=matches.filter(r=>r.stages[stage.index]?.slots.filter(p=>p.id).map(p=>p.id).sort().join(',')===original);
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
      id:old?.id||'mine-'+crypto.randomUUID(),set:db.set,version:old?.version||db.version,
      original:!old||promote?original:old.original,sourceTitle:old?.sourceTitle||title,
      title:old?.edited?old.title:title||old?.title||heroes[ids[0]].name+'等 '+ids.length+' 人',
      units:units.slice().sort((a,b)=>Number(b[0]===carry)-Number(a[0]===carry)),
      carry,notes,portraits:!!data.portraits&&(!old||old.portraits),
      edited:!!old?.edited,changed:old?.changed||[],stages,tasks,unitsEdited:!!old?.unitsEdited
    };
    if(old&&JSON.stringify(row)===JSON.stringify({...old,updated:undefined}))return;
    row.updated=Date.now();
    if(!store(row))return;
    if(tab!=='library'||mode!=='mine')$('nav [data-id="library"]').classList.add('rosterNew');
    toast((old?'已补充':'已收录')+' · '+row.title+'　阵容库 / 我的阵容');
  }
  function search(text){
    if(!compact&&!Guide.active()&&!Settings.visible())$('nav [data-id="library"]').classList.remove('rosterNew');
    return !text?teams:teams.filter(c=>[c.name,...Object.values(c.archive.notes),...c.traits.map(t=>t.name),
      ...c.heroes.flatMap(h=>[h.heroName,short(h.heroName),...(heroes[h.heroId].aliases||[])])].join(' ').toLowerCase().includes(text));
  }
  function html(rows,query){
    if(!rows.length){
      const hint=unreadable?'读取失败，已保留本机数据':query?'试试弈子名或运营关键词':
        !$('#autoArchive').checked?'在设置里开启自动收录阵容':!live?'开启实时识别后，在游戏里打开阵容详情':'在游戏里打开阵容详情，停留几秒即可自动收录';
      return '<div class="blank"><h2>'+(query?'未找到阵容':'我的阵容')+'</h2>'+hint+'</div>';
    }
    return '<div class="rosterTable">'+rows.map(c=>{
      const a=c.archive,n=Object.keys(a.notes).length;
      const stages=Object.keys(a.stages).map(i=>phase[i]).join(' / ');
      const meta=[a.version,c.heroes.length+' 人',stages||'游戏识别',n?n+' 条思路':'',a.edited?'已编辑':'',!a.carry?'主 C 待核对':''];
      return '<article class="rosterRow" data-do="detail" tabindex="0" data-comp="'+c.compId+'" data-id="'+c.compId+'">'+
        '<div class="rosterBar"><div><h3>'+esc(c.name)+'</h3><small>'+esc(meta.filter(Boolean).join(' · '))+'</small></div>'+
        action('editRoster','edit','编辑阵容和思路',c.compId,'text')+action('deleteRoster','trash','删除本机阵容',c.compId,'text')+
        action('useRoster','swords','本局使用 · '+c.name,c.compId,'copy')+'</div>'+
        '<div class="lineup">'+c.heroes.map(h=>face(h,false,false,h.isCarry)).join('')+'</div>'+
        (n?'<p>'+esc(a.notes['运营思路']||a.notes['我的备注']||Object.values(a.notes)[0])+'</p>':'')+'</article>';
    }).join('')+'</div>';
  }
  function notes(c,section){
    const a=c.archive;
    if(!a)return '';
    const body=topics.filter(t=>a.notes[t]).map(t=>'<div class="rosterNote"><b>'+t+'</b><p>'+esc(a.notes[t])+'</p></div>').join('');
    const tasks=Object.entries(a.tasks).filter(([id])=>heroes[id]?.unlock).map(([id,desc])=>'<div class="rosterNote"><b>'+esc(heroes[id].name)+'</b><p>'+esc(desc)+'</p></div>').join('');
    return (body?section('阵容笔记',a.changed.length?'本机整理':'游戏画面识别')+body:'')+
      (tasks?'<details class="rosterTasks"><summary>解锁条件 · 游戏画面识别</summary>'+tasks+'</details>':'');
  }
  function positions(c,section,grid,equipment){
    const a=c.archive,stage=latest(a);
    if(!stage)return '';
    return section('阶段站位','游戏画面识别')+'<div id="rosterStages">'+
      Object.values(a.stages).map(s=>{
        const units=s.slots.map(p=>{
          const h=heroes[p.id]?.name===p.name?heroes[p.id]:null;
          return {archived:true,heroId:h?.id||'',heroName:h?.name||'额外占位',heroStarNum:p.stars,price:h?.price,position:p.row+','+p.col};
        });
        const equips=s.slots.flatMap(p=>p.items.map(equipId=>({heroId:p.id,equipId})));
        const priority=s.priority.filter(id=>items[id]).map(id=>'<span title="'+esc(items[id].name)+'">'+image('i',id,'item')+'</span>').join('');
        return '<div data-phase="'+s.index+'" '+(s.index===stage.index?'':'hidden')+'>'+
          '<div class="quick">'+Object.values(a.stages).map(t=>action('rosterStage','people',phase[t.index]+' · '+t.population+' 人口',t.index,'filter '+(t.index===s.index?'active':''),t.population)).join('')+'<span class="smallnote">'+phase[s.index]+'</span></div>'+
          grid(units)+(priority?'<div class="rosterPriority">优先装备'+priority+'</div>':'')+equipment({equips,archive:a},units)+'</div>';
      }).join('')+'</div>';
  }
  function showStage(index){
    const stages=$$('#rosterStages [data-phase]');
    if(stages.some(s=>+s.dataset.phase===index))stages.forEach(s=>s.hidden=+s.dataset.phase!==index);
  }
  function preview(){
    const {team,error}=E.customTeam('',$('#rosterUnits').value,db);
    if(team&&!team.heroes.some(h=>h.heroId===draft.carry))draft.carry=null;
    $('#rosterFaces').innerHTML=team?team.heroes.map(h=>'<button type="button" data-unit="'+h.heroId+'" aria-pressed="'+
      (draft.carry===h.heroId)+'" aria-label="'+esc(h.heroName)+' · 选为主 C">'+image('h',h.heroId)+'</button>').join(''):'';
    $('#rosterInfo').textContent=error||(draft.carry?'主 C · '+heroes[draft.carry].name:'点击头像选主 C');
    $('#rosterSave').disabled=!team||(draft.use&&!draft.carry)||!$('#rosterTitle').value.trim();
    return team;
  }
  function edit(c,use){
    const a=c.archive;
    draft={id:a.id,set:a.set,carry:a.carry,use,notes:a.notes};
    $('#rosterHeading').textContent=use?'选择本局主 C':'编辑阵容';
    $('#rosterTitle').value=a.title;
    $('#rosterUnits').value=a.units.map(u=>u[1]).join(' ');
    const fields=topics.filter(t=>a.notes[t]||t==='我的备注'||t==='运营思路');
    $('#rosterFields').innerHTML=fields.map(t=>'<label>'+t+'<textarea rows="2" maxlength="800" data-note="'+t+'"></textarea></label>').join('');
    for(const el of $$('#rosterFields textarea'))el.value=a.notes[el.dataset.note]||'';
    Actions.set($('#rosterSave'),use?'swords':'save',use?'保存并设为本局目标':'保存阵容');
    preview();
    form().showPopover();
  }
  function handle(action,id,el){
    const c=find(id);
    if(!c)return;
    if(action==='deleteRoster'){
      if(!el.dataset.yes){
        el.dataset.yes='1';Actions.set(el,'check','再次点击删除 · '+c.name);Actions.hint(el,true);
        setTimeout(()=>{if(el.isConnected){delete el.dataset.yes;Actions.set(el,'trash','删除本机阵容');}},3500);
        return;
      }
      if(store(c.archive,true)){
        deleted.add(c.archive.original+'|'+c.archive.sourceTitle);
        for(const s of Object.values(c.archive.stages))deleted.add(s.slots.filter(p=>p.id).map(p=>p.id).sort().join(',')+'|'+c.archive.sourceTitle);
        toast('已删除 · '+c.name);
      }
      return;
    }
    const use=action==='useRoster';
    if(use&&mismatch)return toast('赛季不符，当前目标未更改');
    if(use&&c.archive.carry)return Lineup.useRoster(c);
    edit(c,use);
  }
  function init(){
    $('#rosterClose').onclick=()=>form().hidePopover();
    form().addEventListener('beforetoggle',e=>{if(e.newState==='closed')draft=null;});
    $('#rosterUnits').oninput=$('#rosterTitle').oninput=preview;
    $('#rosterFaces').onclick=e=>{
      const unit=e.target.closest('[data-unit]')?.dataset.unit;
      if(unit){draft.carry=unit;preview();}
    };
    form().onsubmit=e=>{
      e.preventDefault();
      if(!draft)return;
      const {id,use}=draft,old=find(id)?.archive,team=preview();
      if(!old||!team||$('#rosterSave').disabled)return;
      const notes={...old.notes},changed=new Set(old.changed);
      for(const el of $$('#rosterFields textarea')){
        const t=el.dataset.note,s=el.value.trim();
        if((draft.notes[t]||'')===s)continue;
        if(s)notes[t]=s;else delete notes[t];
        changed.add(t);
      }
      const units=team.heroes.map(h=>[h.heroId,h.heroName]).sort((a,b)=>Number(b[0]===draft.carry)-Number(a[0]===draft.carry));
      const unitsEdited=old.unitsEdited||old.carry!==draft.carry||JSON.stringify(old.units)!==JSON.stringify(units);
      const row={...old,unitsEdited,title:$('#rosterTitle').value.trim(),units,carry:draft.carry,notes,edited:true,changed:[...changed],updated:Date.now()};
      if(!store(row))return;
      form().hidePopover();
      if(use&&!mismatch)Lineup.useRoster(find(id));
      else toast(Lineup.custom?.archive?.id===id?'已保存，重新选用后更新本局目标':'已保存 · '+row.title);
    };
  }
  return {init,sync,load,receive,find,search,html,notes,positions,showStage,handle,get count(){return teams.length;}};
})();
