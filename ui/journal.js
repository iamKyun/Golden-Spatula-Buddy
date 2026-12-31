'use strict';
// Only small summaries are persisted. Never store OCR strings, account/player names, pixels or API replies.
const Journal=(()=>{
  const key='buddyRounds2',patchKey='buddyPatch2';
  const read=(k,d)=>{try{return JSON.parse(localStorage.getItem(k))??d;}catch{return d;}};
  let warned=false;
  function write(k,v){
    try{localStorage.setItem(k,JSON.stringify(v));}catch{
      if(!warned){warned=true;toast('本地空间不足，本次复盘仅保留在内存');}
    }
  }
  let saved=read(key,[]),session=null,changes=[],focus=0,turn=0,dirty=true,personal=new Map();
  if(!Array.isArray(saved))saved=[];
  function library(db){
    const snap={set:db.set,version:db.version,rows:db.comps.map(c=>[c.name,Math.round(c.top4Rate*10)/10])};
    const old=read(patchKey,null);
    if(old&&old.version===snap.version&&old.set===snap.set)changes=old.changes||[];
    else if(old?.rows&&old.set===snap.set){
      const prev=new Map(old.rows),cur=new Map(snap.rows);
      changes=snap.rows.map(([name,value])=>({name,delta:prev.has(name)?Number((value-prev.get(name)).toFixed(1)):null}))
        .filter(c=>c.delta==null||Math.abs(c.delta)>=1).sort((a,b)=>Math.abs(b.delta??99)-Math.abs(a.delta??99))
        .map(c=>c.name+(c.delta==null?' · 新收录':' · 前四率 '+(c.delta>0?'+':'')+c.delta+' 个百分点'))
        .concat([...prev.keys()].filter(n=>!cur.has(n)).map(n=>n+' · 本次未收录')).slice(0,6);
      if(!changes.length)changes=['阵容样本已更新'];
      toast('版本 '+db.version+' · '+changes[0]);
    }else if(old?.set!==undefined&&old.set!==snap.set){
      changes=['新赛季 S'+snap.set+' · 已切换阵容库'];toast(changes[0]);
    }
    write(patchKey,{...snap,changes});dirty=true;
    refresh(db.set);
  }
  function refresh(set){
    Notebook.invalidate();
    personal=new Map();
    for(const game of saved){
      const row=game.turns.at(-1);
      if(game.set!==set||!row?.locked||row.id==='imported')continue;
      const v=personal.get(row.id)||{name:row.team,games:0,places:[],often:{}};
      v.games++;if(game.place)v.places.push(game.place);
      for(const tip of new Set(game.turns.flatMap(t=>t.tips)))v.often[tip]=(v.often[tip]||0)+1;
      personal.set(row.id,v);
    }
  }
  function preference(id){
    const v=personal.get(id);
    if(!v||v.games<2)return '';
    const repeated=Object.entries(v.often).find(([,n])=>n>=2)?.[0];
    return repeated?'之前多次出现「'+repeated+'」，本局提前检查':'本赛季使用过 '+v.games+' 次';
  }
  function memories(since){
    const groups=new Map();
    for(const game of saved){
      if(game.set!==db.set||game.date<=since)continue;
      const last=game.turns.at(-1);
      if(!last||(!last.locked&&!last.commit))continue;
      const id=last.localId||last.id;
      if(id==='imported')continue;
      const c=Lineup.find(id);
      if(!c||(!last.roster&&game.version!==db.version)||last.roster&&last.roster!==Mains.stamp(c))continue;
      const v=groups.get(id)||{id,name:c.name,games:0,places:[],often:{}};
      v.games++;
      if(Number.isInteger(game.place)&&game.place>=1&&game.place<=8)v.places.push(game.place);
      for(const tip of new Set(game.turns.filter(t=>(t.localId||t.id)===id).flatMap(t=>t.tips)))v.often[tip]=(v.often[tip]||0)+1;
      groups.set(id,v);
    }
    return [...groups.values()].sort((a,b)=>b.games-a.games);
  }
  function observe(plan){
    const {b,r,play,route}=plan;
    if(!$('#recordGames').checked||!b.round||!/^([1-9])-[1-7]$/.test(b.round)||b.combat||b.draft||b.rolling)return;
    if(!session)session={date:Date.now(),version:db.version,set:db.set,turns:[]};
    const arr=session.turns,last=arr.at(-1),same=last?.round===b.round;
    const before=same?arr.at(-2):last;
    if(before&&!Number.isFinite(E.age(b.round,before.round)))return;
    const {hp,gold,level}=b.economy;
    const events=E.unique([...(same?last.events:[]),...b.events.filter(e=>e.kind!=='move').map(e=>(
      {buy:'买入',upgrade:'升星',sell:'疑似卖出'}[e.kind]||'变化')+' '+short(heroes[e.id]?.name||''))]).slice(-6);
    const tips=[];
    if(before&&E.age(b.round,before.round)===1){
      if(before.level===level&&level<route.target&&gold!=null&&before.gold>=gold+16&&hp>45)tips.push('升人口前花费较多');
      if(play.gear.assigned.some(g=>g.type==='craft'&&before.craft?.includes(g.equipId)))tips.push('可合装备跨回合闲置');
      if(before.level===level&&level<route.target&&route.cost&&gold>=50+route.cost)tips.push('有余钱升级');
    }
    if(E.damage(b.round,hp,before)>=12)tips.push('单轮掉血较多');
    const row={round:b.round,level,hp,gold,id:r.c.compId,team:r.c.name,locked:!!b.lock,
      localId:r.c.archive?.sourceId||r.c.archive?.id,roster:Mains.stamp(r.c),
      commit:r.matched.length>=Math.max(3,Math.ceil(E.playable(r.c).length*.6)),
      move:play.immediate,events,tips,craft:play.gear.assigned.filter(g=>g.type==='craft').map(g=>g.equipId),
      names:b.units.slice(0,18).map(id=>short(heroes[id]?.name||'')),augments:b.augments.map(id=>db.hex[id]).filter(Boolean)};
    if(same){
      for(const k of ['level','hp','gold'])row[k]??=last[k];
      if(!row.names.length)row.names=last.names;
      if(JSON.stringify(row)===JSON.stringify(last))return;
      arr.pop();
    }
    arr.push(row);if(arr.length>64)arr.shift();dirty=true;
  }
  function finish(place){
    if(!session)return;
    const valid=Number.isInteger(place)&&place>=1&&place<=8;
    if(valid||session.turns.length>=2){
      saved=[{...session,place:valid?place:null},...saved].slice(0,40);
      write(key,saved);refresh(session.set);
    }
    session=null;focus=0;turn=0;dirty=true;
  }
  function discard(){session=null;dirty=true;}
  function clear(){
    Notebook.invalidate();
    session=null;saved=[];personal.clear();write(key,[]);focus=0;turn=0;dirty=true;
  }
  const pct=v=>v.places.length?Math.round(v.places.filter(n=>n<=4).length/v.places.length*100)+'% 前四 · '+v.places.length+' 局有名次':'暂无名次';
  function paint(force=false){
    if(tab!=='review'||(!force&&!dirty))return;
    dirty=false;
    const pane=$('#review'),all=session?[session,...saved]:saved;
    const game=all[focus]||all[0],rounds=game?.turns.slice().reverse()||[],point=rounds[turn]||rounds[0];
    const stats=[...personal.values()].sort((a,b)=>b.games-a.games).slice(0,5);
    const header='<div class="reviewHead"><div><small>本机记录 · '+saved.length+' / 40</small><h1>对局复盘</h1></div>'+
      action('clearReview','trash','清除复盘和本机偏好','','outline',null,'清空复盘')+'</div>';
    const versions=changes.length?'<div class="versionMoves"><b>'+esc(db.version)+' 版本变化</b>'+changes.map(t=>'<span>'+esc(t)+'</span>').join('')+'</div>':'';
    const statsView=stats.length?'<section class="recordStats">'+stats.map(s=>'<div><b>'+esc(s.name)+' × '+s.games+'</b><small>'+pct(s)+'</small></div>').join('')+'</section>':'';
    if(!game){
      pane.innerHTML=header+versions+'<div class="blank"><h2>暂无对局</h2>'+($('#recordGames').checked?'实时读盘后自动记录每轮局势':'已关闭本机复盘')+'</div>';return;
    }
    const recent=all.map((g,i)=>'<option value="'+i+'" '+(g===game?'selected':'')+'>'+esc((g===session?'进行中 · ':new Date(g.date).toLocaleString('zh-CN')+' · ')+g.turns.at(-1).team+' · '+(g.place?'第 '+g.place+' 名':'名次未知'))+'</option>').join('');
    const notes=E.unique(rounds.flatMap(r=>r.tips)).slice(0,4);
    const row=point;
    const list=rounds.map((r,n)=>'<div class="reviewRow '+(r===row?'current':'')+'"><b>'+esc(r.round)+'</b><span>'+esc(r.team)+'</span><small>'+(r.level??'–')+' 级 · '+(r.gold??'–')+' 金 · '+(r.hp??'–')+' 血</small>'+
      action('reviewTurn','route','查看 '+r.round+' 回合',String(n),'text',null,'查看')+'</div>').join('');
    const at=pane.scrollTop;
    pane.innerHTML=header+versions+statsView+'<select id="reviewSelect" aria-label="本机对局">'+recent+'</select>'+
      '<section class="reviewFocus"><small>S'+game.set+' · '+esc(game.version)+'</small><h2>'+esc(row.round+'　'+row.team)+'</h2>'+
      '<b>'+esc(row.move)+'</b><p>'+esc(row.names.join(' · ')||'未确认持有')+'</p><p>'+esc(row.augments.join(' · '))+'</p><p>'+esc(row.events.join(' · '))+'</p>'+
      (row.tips.length?'<strong>'+esc(row.tips.join(' · '))+'</strong>':'')+'</section>'+
      (notes.length?'<p class="reviewNotes">本局可复查　'+esc(notes.join(' · '))+'</p>':'')+list;
    $('#reviewSelect').onchange=e=>{focus=+e.target.value;turn=0;paint(true);};
    pane.scrollTop=at;
  }
  function select(n){turn=n;paint(true);$('#review').scrollTop=0;}
  return {observe,finish,discard,library,paint,preference,memories,clear,select,active:()=>!!session};
})();
