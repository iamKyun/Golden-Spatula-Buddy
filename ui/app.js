'use strict';
const $=s=>document.querySelector(s);
const $$=s=>[...document.querySelectorAll(s)];
const E=Engine;
const esc=v=>String(v??'').replace(/[&<>"']/g,ch=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[ch]));
const paths={
  ...Actions.paths,
  cog:'m10 2-.6 2.3L7.5 5.4l-2.3-.6-2 3.5 1.7 1.8v3.8l-1.7 1.8 2 3.5 2.3-.6 1.9 1.1.6 2.3h4l.6-2.3 1.9-1.1 2.3.6 2-3.5-1.7-1.8v-3.8l1.7-1.8-2-3.5-2.3.6-1.9-1.1L14 2zM15.4 12a3.4 3.4 0 1 1-6.8 0 3.4 3.4 0 0 1 6.8 0',
  back:'M20 12H4m7-7-7 7 7 7',
  book:'M3 5q4-2 9 1 5-3 9-1v14q-4-2-9 1-5-3-9-1zM12 6v14',
  flag:'M5 21V4q3-2 7 0t7 0v10q-3 2-7 0t-7 0',
  level:'m4 12 8-7 8 7M4 19l8-7 8 7',
  heart:'M12 21 3 12C-2 4 7 0 12 7 17 0 26 4 21 12Z',
  grid:'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  settings:'M4 7h5m4 0h7M4 17h9m4 0h3M13 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M17 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0',
  pin:'m14 3 7 7m-1-1-5 5-1 5L5 10l5-1 5-5M9 15l-6 6',
  coins:'M19 8c0 2-3 3-7 3S5 10 5 8s3-3 7-3 7 1 7 3v8c0 2-3 3-7 3s-7-1-7-3V8m0 4c0 2 3 3 7 3s7-1 7-3',
  paste:'M9 5H6a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-3M9 3h6v4H9zM8 12h8M8 16h5',
  board:'M4 3h16q1 0 1 1v16q0 1-1 1H4q-1 0-1-1V4q0-1 1-1M3 9h18M3 15h18M9 3v18M15 3v18',
  reset:'M3 10a9 9 0 1 1 2 8M3 4v6h6',
  refresh:'M20 11a8 8 0 0 0-13-5L4 9m0-5v5h5m-5 4a8 8 0 0 0 13 5l3-3m-5 0h5v5',
  help:'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M9 9a3 3 0 0 1 6 0c0 2-3 2-3 5m0 3h.01',
  panel:'M4 4h16a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1M12 11h6v6h-6z',
  scan:'M3 8V5q0-2 2-2h3m8 0h3q2 0 2 2v3m0 8v3q0 2-2 2h-3m-8 0H5q-2 0-2-2v-3M3 12h18',
  eye:'M2 12q10-16 20 0-10 16-20 0M15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
  eyeOff:'M3 3l18 18M9.8 6.3A10 10 0 0 1 12 6q6 0 10 6a17 17 0 0 1-3.4 3.9M6.2 7.1A17 17 0 0 0 2 12q4 6 10 6a10 10 0 0 0 4.3-.9M9.9 9.9a3 3 0 0 0 4.2 4.2',
  spark:'M10 3q0 8 8 9-8 1-8 9-1-8-8-9 7-1 8-9m9-1v6m-3-3h6',
  shield:'M12 2q4 3 9 3v6q0 7-9 11-9-4-9-11V5q5 0 9-3M8 12l3 3 5-6',
  search:'M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0m-2 6 6 6',
  link:'M13 3h8v8m0-8-11 11m0-10H5q-2 0-2 2v13q0 2 2 2h13q2 0 2-2v-5',
  copy:'M10 8h9q2 0 2 2v9q0 2-2 2h-9q-2 0-2-2v-9q0-2 2-2M16 5q0-2-2-2H5q-2 0-2 2v9q0 2 2 2',
  close:'M6 6l12 12M6 18 18 6', plus:'M12 5v14M5 12h14',arrow:'M9 5l7 7-7 7',pause:'M8 4v16M16 4v16',check:'M4 12l6 6L20 6'
};
const icon=name=>'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="'+paths[name]+'"/></svg>';
$$('i[data-icon]').forEach(el=>el.outerHTML=icon(el.dataset.icon));
Actions.install();
const action=(type,glyph,name,id='',cls='',count)=>Actions.button(
  'class="'+cls+'" data-do="'+type+'" data-id="'+esc(id)+'"',glyph,name,count);
const native=window.__TAURI__;
if(native){
  const frame=native.window.getCurrentWindow();
  const buttons=$('.windowButtons');
  const max=$('#maxWindow');
  const maximizeGlyph=max.innerHTML;
  const restoreGlyph='<svg viewBox="0 0 16 16"><path d="M5.5 5V2.5h8v8H11"/><rect x="2.5" y="5.5" width="8" height="8" rx=".5"/></svg>';
  buttons.hidden=false;
  async function updateCaption(){
    const maximized=await frame.isMaximized();
    const label=maximized?'还原':'最大化';
    if(max.getAttribute('aria-label')===label)return;
    max.setAttribute('aria-label',label);
    max.innerHTML=maximized?restoreGlyph:maximizeGlyph;
  }
  const failed=e=>toast('窗口操作失败 · '+String(e));
  $('#minWindow').onclick=()=>frame.minimize().catch(failed);
  max.onclick=()=>frame.toggleMaximize().then(updateCaption).catch(failed);
  $('#closeWindow').onclick=()=>frame.close().catch(failed);
  let resizeTimer;
  window.addEventListener('resize',()=>{
    clearTimeout(resizeTimer);
    resizeTimer=setTimeout(()=>updateCaption().catch(failed),100);
  });
  updateCaption().catch(failed);
}
const send=(type,data={})=>{
  if(native)return native.core.invoke('dispatch',{msg:{type,...data}}).catch(e=>toast(String(e)));
  window.chrome.webview.postMessage({type,...data});
};
// Keep the app loaded even if the first library sync has not finished.
$('.dataCredits').addEventListener('click',event=>{
  const link=event.target.closest('a');
  if(!link)return;
  event.preventDefault();
  send('source');
});
const empty=()=>({units:[],shop:[],traits:{}});
let db, mismatch=0, heroes={},traitMap={},items={},live=false,tab='live',source='',signal='',res='',interval=2,manual=empty(),auto=empty(),state=null;
let excluded=empty(),mode='all',timer,picker='',cost=0,progress=false,lastHUD='',artRev=0;
let result=[],hovered=false,miniOnMatch=false,started=false;
const alias={'阿卡丽·K/DA':'K/DA阿卡丽','阿卡丽·真实伤害':'真伤阿卡丽',烈娜塔戈拉斯克:'烈娜塔',努努和威朗普:'努努',莫德凯撒:'莫德凯撒',蒙多医生:'蒙多',弗拉基米尔:'吸血鬼',厄运小姐:'女枪'};
const short=n=>alias[n]||n;
const names=a=>a.map(h=>short(h.heroName)).join('、');
const accent=['#8392a6','#8999aa','#45bd88','#589de8','#b489ed','#e8b151','#e8b151','#ed835e'];
const num=x=>x.toLocaleString('zh-CN');
const baseImage=native?'http://portrait.localhost/':'img/';
const image=(type,id,cls='')=>'<img class="'+cls+'" draggable="false" src="'+baseImage+db.set+'-'+type+esc(id)+'.png?v='+artRev+'" alt="">';
document.addEventListener('error',e=>{if(e.target.tagName==='IMG'){e.target.hidden=true;}},true);
function toast(text){
  clearTimeout(timer);
  const el=$('#toast');
  if($('#dialog').open)$('#dialog').append(el);else document.body.append(el);
  el.textContent=text;el.hidden=false;
  timer=setTimeout(()=>el.hidden=true,2850);
}
function boardNow(){
  const b=empty();
  b.units=E.unique([...manual.units,...auto.units.filter(id=>!excluded.units.includes(id))]).filter(id=>heroes[id]);
  b.shop=auto.shop.filter(id=>heroes[id]&&!excluded.shop.includes(id));
  b.traits={...Object.fromEntries(Object.entries(auto.traits).filter(([t])=>!excluded.traits[t])),...manual.traits};
  return Coach.merge(b);
}
function hasBoard(b){return !!(b.units.length||Object.keys(b.traits).length||b.items?.length||b.augments?.length||b.lock);}
function setStatus(){
  const waiting=live&&(!state || state.held || signal);
  $('#light').className=live?(waiting?'wait':'on'):(source?'on':'');
  $('#mode').textContent=source==='replay'?'对局回放':live?'实时识别 · '+interval+' 秒':({clipboard:'剪贴板截图',once:'单帧识别',paused:'已暂停'})[source]||'本地识别';
  $('#resolution').textContent=res;
  const hint=live?'备战时展开羁绊栏':'';
  const ready=state?.board?.match;
  $('#signal').textContent=mismatch?'赛季不符':live&&signal.startsWith('阵容详情 · ')?'阵容详情':signal?(live?'等待读盘':'未读到棋盘'):source==='paused'?'已暂停识别':ready?'已读盘':live?'等待游戏':'等待读盘';
  $('#explain').textContent=signal?signal.replace(/^阵容详情 · /,'')+(state?.held?' · 暂留上一帧结果':''):source==='paused'||ready?'':hint;
  if(TargetScan.pending){
    $('#signal').textContent='识别本局阵容';
    $('#explain').textContent=TargetScan.hint;
  }
  $('#explain').hidden=!$('#explain').textContent;
  $('#start').classList.toggle('stop',live);
  Actions.set($('#start'),live?'pause':'play',live?'暂停识别':'开始实时识别');
  $('#start').disabled=!db;
}
function block(title,kind,content,placeholder){
  const control=action('pick',content?'edit':'plus',content?'编辑'+(kind==='hero'?'持有弈子':'棋盘羁绊'):placeholder,kind,content?'':'addPiece');
  return '<div class="block"><div class="label">'+title+control+'</div>'+
    (content?'<div class="chipwrap">'+content+'</div>':'')+'</div>';
}
function piece(type,id,graphic,label,badge='',cls=''){
  return '<button data-do="'+type+'" data-id="'+esc(id)+'" class="piece '+cls+'" aria-label="'+esc(label)+'">'+
    graphic+(badge?'<span aria-hidden="true">'+esc(badge)+'</span>':'')+'</button>';
}
function heroButton(id,content,cls='heroHit',label=''){
  return '<button class="'+cls+'" data-do="hero" data-id="'+esc(id)+'" aria-label="'+esc((label||heroes[id]?.name||'英雄')+' · 查看出装')+'">'+content+'</button>';
}
function boardPiece(h,shop=false,owned=false){
  const cls=shop?'store':manual.units.includes(h.id)?'picked':'';
  const change=shop&&owned?'<span class="pieceHave">✓</span>':action(shop?'buy':'unit',shop?'plus':'close',(shop?'加入持有 · ':'移除 · ')+h.name,h.id,'pieceChange');
  return '<div class="piece boardPiece '+cls+'">'+heroButton(h.id,image('h',h.id))+change+'</div>';
}
function renderBoard(b){
  const traitChips=Object.entries(b.traits).map(([t,n])=>piece('remove-trait',t,
    traitMap[t]?image('t',traitMap[t].id,'traitIcon'):icon('hex'),'移除 '+t+(n?' · '+n+' 人':''),n,t in manual.traits?'picked':'')).join('');
  const unitChips=b.units.map(id=>boardPiece(heroes[id])).join('');
  const shop=b.shop.filter(id=>heroes[id]).map(id=>boardPiece(heroes[id],true,b.units.includes(id))).join('');
  const suggest=possible(b);
  // Show unidentified positions in a still image without adding them to held units.
  const crops=source==='clipboard'?(auto.pieces||[]):[];
  const unknown=crops.map((p,i)=>{
    if(p.name||!p.preview)return '';
    const where=p.slot==null?'场上':'备战席第 '+(p.slot+1)+' 格';
    return '<button class="cropCheck" data-coach="inspectCrop" data-id="'+i+'" aria-label="'+where+' · 核对弈子"><canvas width="40" height="48"></canvas></button>';
  }).join('');
  const field=crops.filter(p=>p.slot==null).length;
  const readings=Object.values(b.readings).filter(r=>r.source==='panel'&&(!r.done||r.fresh));
  const panel=readings.map(r=>{
    const title=short(heroes[r.id].name);
    const value=r.done?'已解锁':r.current+'/'+r.total;
    return '<div class="observedTask'+(r.stale?' stale':'')+'" data-do="hero" data-id="'+r.id+'">'+
      heroButton(r.id,image('h',r.id),'heroHit',title+' · '+value)+'<span>'+esc(title)+'</span>'+
      (r.stale?'<small>上次</small>':'')+'<b>'+value+'</b></div>';
  }).join('');
  $('#board').innerHTML=block('持有弈子'+(b.units.length?' · '+b.units.length:''),'hero',unitChips,'添加场上或备战席弈子')+
    (unknown?'<div class="block clipPositions"><div class="label">场上 '+field+' · 备战席 '+(crops.length-field)+'<small>待核对</small></div><div class="chipwrap">'+unknown+'</div></div>':'')+
    block('棋盘羁绊','trait',traitChips,'添加羁绊和人数')+
    (shop?'<div class="block"><div class="label">商店来牌</div><div class="chipwrap">'+shop+'</div></div>':'')+
    (panel?'<div class="block observedTasks"><div class="label">任务栏'+icon('scan')+'</div>'+panel+'</div>':'')+
    (suggest?'<details class="maybe"><summary>羁绊推测</summary><div class="chipwrap">'+suggest+'</div></details>':'');
  if(unknown)$$('.cropCheck').forEach(el=>Coach.drawPiece(el.firstElementChild,crops[+el.dataset.id]));
}
function possible(b){
  return E.possible(db.heroes,b)
    .map(h=>boardPiece(h,true)).join('');
}
function face(h,owned=false,buy=false,carry=false,pick=false){
  const id=h.heroId||h.id, name=h.heroName||h.name, unit=heroes[id];
  const label=name+' · '+h.price+' 费'+(unit?' · '+unit.traits.join(' / '):'')+(h.heroStarNum===3?' · 追三星':'')+(unit?.unlock?' · '+unit.unlock:'');
  const portrait='<div class="face" style="--price:'+accent[h.price]+'">'+image('h',id)+
    (carry?'<span class="badge" aria-label="主 C"></span>':'')+(owned?'<span class="tick">✓</span>':buy?'<span class="tick buy">+</span>':'')+'</div>';
  const picture=heroButton(id,portrait,'heroHit',label);
  const toggle=pick?action('unit',owned?'close':'plus',(owned?'移除 ':'添加 ')+name,id,'pickChange'):'';
  return '<div class="hero" data-do="hero" data-id="'+id+'">'+picture+toggle+'<div class="name '+(owned?'owned':'')+'">'+esc(short(name))+'</div></div>';
}
function traitsHTML(c,b,all=false){
  return '<div class="traits">'+c.traits.slice(0,all?99:4).map(t=>{
    const row=traitMap[t.name],interactive=all&&db.set===19&&row?.rule;
    const glyph=row?image('t',row.id,'traitIcon'):'';
    const control=interactive?'<button class="ruleIcon" aria-label="查看'+esc(t.name)+'机制">'+glyph+'</button>':glyph;
    const attrs=interactive?' data-do="rule" data-id="'+esc(row.id)+'"':'';
    return '<span class="'+(t.name in b.traits?'active':'')+'"'+attrs+'>'+control+esc((t.num||'')+' '+t.name)+'</span>';
  }).join('')+'</div>';
}
function stats(c){
  if(c.archive)return '<span class="smallnote">'+(c.archive.edited?'本机编辑':c.archive.portraits?'头像识别':'游戏识别')+' · '+esc(c.archive.version)+' · '+(c.archive.carry?(c.archive.estimated?'推测主 C ':'主 C ')+esc(c.heroes[0].heroName):'主 C 待核对')+'</span>';
  if(c.imported)return '<span class="smallnote">本局自选</span>';
  return '<div class="stats"><div class="stat">前四 <strong>'+c.top4Rate.toFixed(1)+'%</strong></div><div class="stat">登顶 <strong>'+c.topRate.toFixed(1)+'%</strong></div><div class="stat">均排 <strong>'+c.avgPlacement.toFixed(2)+'</strong></div></div>';
}
function requirements(c){return c.conditions.map(k=>db.hex[k.value]||k.tag||'特定强化符文').join('、');}
function headline(c,lead=false){
  return '<div class="rtitle"><span class="tier '+esc(c.tier)+'">'+esc(c.tier||'–')+'</span><h2 title="'+esc(c.name)+'" class="'+(c.name.length>9?'long':'')+'">'+esc(c.name)+'</h2>'+
    (lead?'<span class="mini-tag">首选</span>':'')+(!c.imported&&c.sampleCount<50?'<span class="mini-tag low">小样本</span>':'')+'</div>';
}
function nextStep(r){
  const c=r.c;
  if(!r.hasBoard)return '主力 '+names((E.playable(c).some(E.core)?E.playable(c).filter(E.core):E.playable(c)).slice(0,2));
  if(!r.missing.length)return '已集齐目标弈子';
  if(r.offer)return r.offer.focus;
  return '关注 '+names(r.missing.slice(0,3));
}
function why(r,b){
  const c=r.c;
  let lines=[];
  const key=E.playable(c).find(h=>h.isCarry);
  const gate=b.tasks?.[key?.heroId];
  if(gate&&!gate.ready)lines.push('<span class="gateHint">'+icon('lock')+esc(short(key.heroName))+' · '+esc(gate.label)+'</span>');
  if(r.required.length)lines.push('<span style="color:var(--gold)">需强化 · '+esc(requirements(c))+'</span>');
  if(r.contested.length)lines.push('<span class="warning">'+r.contested.length+' 家同行</span>');
  if(!lines.length&&r.gears.some(p=>p.type!=='part'))lines.push('<span class="held">装备契合</span>');
  if(r.hasBoard){
    let parts=[];
    if(r.matched.length)parts.push('已持有 '+r.matched.length+'/'+E.playable(c).length);
    if(!lines.length&&r.overlap.length)parts.push(r.overlap.slice(0,2).map(t=>esc(t.name)).join('、')+'契合');
    if(parts.length)lines.push('<span class="held">'+parts.join(' · ')+'</span>');
    else lines.push('暂无直接匹配');
    if(!gate||gate.ready||r.buying.length)lines.push('<span class="'+(r.buying.length?'buy':'')+'">'+esc(nextStep(r))+'</span>');
  }else{
    const carry=E.playable(c).find(h=>h.isCarry);
    if(c.imported)lines.push(esc(nextStep(r)));
    else lines.push((carry&&(!gate||gate.ready)?'主 C <em>'+esc(short(carry.heroName))+'</em>　':'')+num(c.sampleCount)+' 个样本');
  }
  return lines.join('　');
}
function copyButton(c,primary=false){
  return c.gameCode?action('copy','copy','复制阵容码 · '+c.name,c.compId,primary?'primary':'copy'):
    Actions.button('class="copy" disabled','noCopy','暂无阵容码');
}
function card(r,index,b){
  const c=r.c,lead=tab==='live'&&index===0;
  return '<article class="card '+(lead?'lead':'')+'" data-do="detail" data-id="'+c.compId+'" data-comp="'+c.compId+'" tabindex="0" aria-label="'+esc(c.name)+' 详情">'+
    '<div class="row">'+headline(c,lead&&r.hasBoard)+stats(c)+'</div>'+
    traitsHTML(c,b)+'<div class="lineup">'+E.playable(c).map(h=>face(h,b.units.includes(h.heroId),b.shop.includes(h.heroId),h.isCarry)).join('')+'</div>'+
    '<div class="cta"><div class="hint">'+why(r,b)+'</div>'+(Coach.inGame()?action('playComp',b.lock===c.compId?'check':'swords','本局使用 · '+c.name,c.compId,'outline'):'')+action('detail','route','运营与站位',c.compId,'text')+copyButton(c,lead)+'</div></article>';
}
function renderList(b,reset=false){
  const list=$('#list'),top=reset?0:list.scrollTop;
  const active=hasBoard(b);
  const isLib=tab==='library',mine=isLib&&mode==='mine';
  const coded=db.comps.filter(c=>c.gameCode).length;
  $('#sort').hidden=mine;
  $('#newRoster').hidden=!mine;
  $('#title').textContent=mine?'自定义阵容':isLib?'阵容库':(active?'对局推荐':'版本推荐');
  $('#sub').textContent=mine?'S'+db.set+' · 保存在本机':isLib?db.comps.length+' 套 · '+coded+' 套有码':active?(b.units.length+' 弈子 · '+Object.keys(b.traits).length+' 羁绊'):coded+' 套';
  $('#searchBox').hidden=!isLib;
  $('#sort option').textContent=isLib?'综合排序':active?'棋盘匹配':'综合排序';
  const sort=$('#sort').value;
  result=mismatch?[]:E.rank(db,b,{codesOnly:true,target:Lineup.custom});
  let rows=mine?[]:isLib?E.rank(db,empty(),{sort}):mismatch?[]:sort==='fit'?result:E.rank(db,b,{codesOnly:true,sort,target:Lineup.custom});
  let filters='',local='';
  if(isLib){
    const query=$('#search').value.trim().toLowerCase();
    rows=rows.filter(r=>{
      const c=r.c;
      return (mode==='all'||(mode==='code'&&c.gameCode)||(mode==='large'&&c.sampleCount>=50)||(mode==='other'&&!c.gameCode)) &&
        [c.name,...c.traits.map(t=>t.name),...c.heroes.flatMap(h=>[h.heroName,short(h.heroName),...(heroes[h.heroId]?.aliases||[])])].join(' ').toLowerCase().includes(query);
    });
    if(mine){rows=Roster.search(query);local=Roster.html(rows,query);}
    filters='<div class="quick">'+[['all','grid','全部'],['code','copy','有阵容码'],['large','chart','样本 ≥ 50'],['other','noCopy','暂无阵容码'],['mine','book','自定义阵容']].map(([id,g,n])=>action('filter',g,n,id,'filter '+(mode===id?'active':''),id==='mine'&&Roster.count?Roster.count:null)).join('')+'<span class="smallnote">'+rows.length+' 套</span></div>';
  } else if(active&&sort==='fit'){
    const matched=rows.filter(r=>r.matched.length||r.overlap.length||b.lock===r.c.compId||r.gears.length||r.common.length||r.c.conditions.length>r.required.length);
    if(matched.length)rows=matched;
    else filters='<div class="noticebar">暂无直接匹配，以下为其他可选阵容。</div>';
  }
  if(!isLib&&state?.held)filters+='<div class="noticebar">当前画面不完整，暂时保留最近一次识别。</div>';
  Coach.update(b,result);
  if(!compact&&tab==='review'){
    $('#heading').hidden=true;list.hidden=true;Journal.paint();
  }else if(!compact)Guide.observe(b,result[0]);
  if(!compact&&tab!=='review'&&!Guide.active()){
    if(mismatch&&!isLib){
      $('#title').textContent='已暂停推荐';
      $('#sub').textContent='当前阵容库 S'+db.set;
    }
    const html=mismatch&&!isLib?'<div class="blank"><h2>疑似 S'+mismatch+' 对局</h2>读到 S'+db.set+' 羁绊后自动恢复</div>':filters+(mine?local:rows.length?'<div class="cards">'+rows.map((r,i)=>card(r,i,b)).join('')+'</div>':'<div class="blank"><h2>未找到阵容</h2>换个弈子名，或调整筛选条件</div>');
    if(list._html!==html){list.innerHTML=html;list._html=html;list.scrollTop=top;}
  }
  const chosen=(isLib||b.lock?result:rows).filter(r=>!active||r.matched.length||r.overlap.length||b.lock===r.c.compId||r.gears.length||r.common.length||r.c.conditions.length>r.required.length).slice(0,3);
  const label=mismatch?'疑似 S'+mismatch+' · 已暂停推荐':(source==='paused'?'暂停 · ':state?.held?'上一帧 · ':live&&!active?'等待棋盘 · ':'')+(active?(b.units.length+' 弈子 · '+Object.keys(b.traits).length+' 羁绊'):'版本推荐');
  const hud={ids:chosen.map(r=>r.c.compId),notes:chosen.map(r=>r.required.length?'需强化 · '+requirements(r.c):nextStep(r)),label};
  if(chosen.length&&chosen[0].c.compId===result[0].c.compId)Coach.mini(hud);
  if(TargetScan.pending){hud.label='识别阵容中';hud.notes[0]=TargetScan.hint;}
  if(lastHUD!==JSON.stringify(hud)){
    lastHUD=JSON.stringify(hud);
    drawMini(chosen,hud);
  }
}
let compact=false, lastBoard='', miniRows=[];
function drawMini(chosen,hud){
  miniRows=chosen;
  const label=hud.label==='版本推荐'?'':hud.label;
  $('.miniTop b').hidden=!!label;
  $('#miniLabel').textContent=label;
  $('#miniList').innerHTML=chosen.length?chosen.map(({c},i)=>{
    const member=c.heroes.find(h=>h.isCarry)||c.heroes[0];
    return '<div class="miniRow" tabindex="0" data-do="detail" data-comp="'+c.compId+'" data-id="'+c.compId+'" aria-label="'+esc(c.name)+' 详情">'+heroButton(member.heroId,image('h',member.heroId))+'<b>'+esc(c.name)+'</b><span>'+(c.imported?'本局自选':'前四 '+c.top4Rate.toFixed(1)+'%')+'</span><small>'+esc(hud.notes[i])+'</small></div>';
  }).join(''):mismatch?'<div class="miniEmpty">当前资料为 S'+db.set+'<br>赛季匹配后自动恢复</div>':'<div class="miniEmpty">等待棋盘信息<br>展开助手补充弈子，或等待下一帧</div>';
  $('#miniCopy').disabled=!!chosen[0]?.c.imported&&!chosen[0].c.gameCode;
  if($('#miniCopy').disabled)Actions.set($('#miniCopy'),'noCopy','本机阵容暂无阵容码');
  else Actions.set($('#miniCopy'),chosen.length?'copy':'expand',chosen.length?'复制首选阵容码':'展开助手');
}
$('#mini').addEventListener('mousedown',e=>{
  if(e.button===0&&!e.target.closest('button,.miniRow')){e.preventDefault();send('drag');}
});
function render(reset=false){
  if(!db){setStatus();return;}
  const b=boardNow();
  const key=JSON.stringify([{...b,tasks:undefined,tours:undefined,economy:{...b.economy,timer:undefined}},manual,tab,source,signal,TargetScan.hint,live,res,interval,mismatch,state?.held,compact,artRev]);
  if(!reset&&lastBoard===key){Coach.tick();return;}
  lastBoard=key;
  if(!compact){setStatus();renderBoard(b);}
  renderList(b,reset);
}

const dialog=$('#dialog'),modal=$('#modal');
function showModal(html){
  modal.innerHTML=html;
  const heading=modal.querySelector('h2');
  heading.id='modalHeading';
  heading.tabIndex=-1;
  heading.autofocus=true;
  if(!dialog.open){
    $('#shade').hidden=false;
    // Keep the native window controls accessible while reading a guide.
    $$('main,footer,header nav,header .tools').forEach(el=>el.inert=true);
    dialog.show();
  }
  dialog.scrollTop=0;
}
function closeModal(force=false){
  if(!dialog.open)return;
  if(Guide.returnToPicker()&&force!==true)return;
  const edited=!!picker;
  $$('main,footer,header nav,header .tools').forEach(el=>el.inert=false);
  $('#shade').hidden=true;
  dialog.close();
  picker='';document.body.append($('#toast'));
  if(edited&&!compact&&force!==true)Guide.observe(boardNow(),result[0]);
}
$('#shade').onclick=closeModal;
document.addEventListener('keydown',event=>{
  if(event.key!=='Escape'||event.isComposing||event.defaultPrevented)return;
  if(event.target.id==='lookup'&&event.target.value)return;
  if(dialog.open){event.preventDefault();closeModal();}
  else if(Settings.visible()){event.preventDefault();Settings.close();}
  else if(Guide.active()&&!compact){event.preventDefault();Guide.back();}
});
const closeBtn=action('close','close','关闭','','icon');
function pick(kind){
  picker=kind;cost=0;
  showModal('<div class="popupTitle"><h2>'+(kind==='hero'?'持有弈子':'棋盘羁绊')+'</h2><span class="smallnote" id="pickerCount"></span>'+action('close','check','完成','','primary')+'</div>'+
    '<div class="costs"><input id="pickerInput" maxlength="32" placeholder="'+(kind==='hero'?'输入名称、别名或羁绊':'搜索羁绊')+'">'+(kind==='hero'?[0,1,2,3,4,5].map(n=>action('cost',n?'coins':'grid',n?n+' 费':'全部费用',n,'filter',n||null)).join(''):'')+'</div><div id="choices"></div>');
  $('#pickerInput').oninput=drawPicker;drawPicker();$('#pickerInput').focus();
}
function drawPicker(){
  const b=boardNow(),query=$('#pickerInput').value.trim().toLowerCase();
  const hero=picker==='hero';
  $('#pickerCount').textContent='已选 '+(hero?b.units.length:Object.keys(b.traits).length);
  $$('[data-do="cost"]').forEach(e=>e.classList.toggle('active',Number(e.dataset.id)===cost));
  const all=hero?db.heroes.filter(h=>(!cost||h.price===cost)&&[h.name,...h.aliases,short(h.name),...h.traits].some(n=>n.toLowerCase().includes(query)))
    :db.traits.filter(t=>t.name.toLowerCase().includes(query));
  $('#choices').innerHTML=all.length?'<div class="'+(hero?'pickWrap':'traitPicker')+'">'+all.map(h=>{
    if(hero)return face(h,b.units.includes(h.id),false,false,true);
    const has=h.name in b.traits;
    return '<div class="choice '+(has?'active':'')+'"><button data-do="trait" data-id="'+esc(h.name)+'" aria-label="'+esc((has?'移除 ':'添加 ')+h.name)+'">'+image('t',h.id,'traitIcon')+'</button><span>'+esc(h.name)+'</span>'+
      (has?'<select title="当前人数" data-trait="'+esc(h.name)+'">'+Array.from({length:16},(_,i)=>'<option value="'+i+'" '+(b.traits[h.name]===i?'selected':'')+'>'+(i||'未知')+'</option>').join('')+'</select>':'')+'</div>';
  }).join('')+'</div>':'<div class="blank">没有找到，请换个关键词</div>';
}
function toggleUnit(id,onlyAdd=false){
  if(!heroes[id])return;
  if(boardNow().units.includes(id)&&!onlyAdd){
    manual.units=manual.units.filter(k=>k!==id);excluded.units=E.unique([...excluded.units,id]);
  }else{
    manual.units=E.unique([...manual.units,id]);excluded.units=excluded.units.filter(k=>k!==id);
  }
  render(true);if(picker)drawPicker();
}
function toggleTrait(name){
  if(name in boardNow().traits){delete manual.traits[name];excluded.traits[name]=true;}
  else {manual.traits[name]=traitMap[name].num||1;delete excluded.traits[name];}
  render(true);if(picker)drawPicker();
}
function clearBoard(){
  TargetScan.cancel();
  Lineup.reset();
  Guide.reset();
  Coach.reset();
  mismatch=0;manual=empty();auto=empty();excluded=empty();state=null;signal='';source='';res='';
}
function showTab(id){
  const returning=Settings.visible()&&tab===id;
  Settings.close();
  if(!db||returning)return;
  if(Guide.active()&&tab===id){Guide.back();return;}
  Guide.leave();
  tab=id;
  if(id==='library'&&Roster.firstPinned())mode='mine';
  if(id==='library'&&$('nav [data-id="library"]').classList.contains('rosterNew')){mode='mine';$('#search').value='';}
  $('#review').hidden=tab!=='review';
  if(tab==='review')Journal.paint(true);
  else if(!Guide.active()){$('#heading').hidden=false;$('#list').hidden=false;}
  $('#sort').value='fit';
  $$('[data-do="tab"]').forEach(el=>{
    const selected=el.dataset.id===tab;
    el.classList.toggle('on',selected);
    if(selected)el.setAttribute('aria-current','page');else el.removeAttribute('aria-current');
  });
  render(true);
}
function start(){
  if(!db)return;
  miniOnMatch=$('#autoMini').checked;
  auto=empty();state=null;signal='';res='';
  send('start');
  if(tab!=='live')showTab('live');else render(true);
}
document.addEventListener('click',e=>{
  const el=e.target.closest('[data-do]');if(!el||el.disabled)return;
  const action=el.dataset.do,id=el.dataset.id;
  if(!db&&!['sync','settings','tab','source','close','expand','toggle','copyFirst','dock','fold','dockOpen','mini','hud'].includes(action))return;
  switch(action){
    case 'rosterStage':Roster.showStage(+id);break;
    case 'newRoster':case 'starRoster':case 'pinRoster':case 'useRoster':case 'editRoster':case 'deleteRoster':Roster.handle(action,id,el);break;
    case 'scanTarget':TargetScan.toggle();break;
    case 'importCode':TargetScan.cancel();Lineup.read();break;
    case 'forgetCode':Lineup.forget(el);break;
    case 'hud':$('#hudEnabled').click();break;
    case 'watch':Coach.toggleWatch(id,el);break;
    case 'settings':if(Settings.visible())Settings.close();else Settings.open();break;
    case 'tab':showTab(id);break;
    case 'live':TargetScan.cancel();if(live)send('stop');else start();break;
    case 'reviewTurn':Journal.select(+id);break;
    case 'clearReview':
      if(!el.dataset.yes){el.dataset.yes='1';Actions.set(el,'check','再次点击清除所有本机复盘');Actions.hint(el,true);break;}
      Journal.clear();Journal.paint(true);break;
    case 'clear':Journal.finish();clearBoard();if(live)send('clearSession');render(true);break;
    case 'pick':pick(id);break;
    case 'unit':toggleUnit(id);break;
    case 'buy':toggleUnit(id,true);break;
    case 'remove-trait':case 'trait':toggleTrait(id);break;
    case 'cost':cost=Number(id);drawPicker();break;
    case 'close':closeModal();break;
    case 'playComp':Coach.select(id);break;
    case 'switchComp':if(Coach.current()?.swap?.id===id)Coach.select(id);break;
    case 'detail':Guide.open(id);break;
    case 'guideBack':Guide.back();break;
    case 'guideJump':Guide.jump();break;
    case 'rule':Guide.rule(id);break;
    case 'hero':Guide.hero(id,el.closest('[data-comp]')?.dataset.comp);break;
    case 'stage':case 'plan':Guide.choose(action,Number(id));break;
    case 'filter':mode=id;renderList(boardNow(),true);break;
    case 'once':TargetScan.cancel();send('once');break;
    case 'mini':case 'dock':case 'dockOpen':case 'fold':case 'expand':case 'toggle':send(action);break;
    case 'copyFirst':if(miniRows.length)Lineup.copy(miniRows[0].c.compId);else send('expand');break;
    case 'paste':
      TargetScan.cancel();
      el.disabled=true;
      Actions.set(el,'wait','识别中…');
      native.core.invoke('dispatch',{msg:{type:'paste'}}).catch(error=>{endImport();toast(String(error));});
      break;
    case 'copy':Lineup.copy(id);break;
    case 'sync':case 'syncVision':case 'source':case 'heroSource':send(action,{id});break;
  }
});
document.addEventListener('change',e=>{
  if(e.target.dataset.trait){
    const t=e.target.dataset.trait;
    manual.traits[t]=+e.target.value;delete excluded.traits[t];
    render(true);
  }
});
Lineup.init();
Roster.init();
Settings.init();
$('#sort').onchange=()=>{if(db)renderList(boardNow(),true);};
$('#search').oninput=()=>{if(db)renderList(boardNow(),true);};
document.addEventListener('keydown',e=>{
  if(e.target.matches('input,select'))return;
  if(e.key==='Enter'&&e.target.matches('[data-do=detail]:not(button)'))Guide.open(e.target.dataset.id);
});
function endImport(){
  const button=$('#importShot');
  button.disabled=false;
  Actions.set(button,'paste','从剪贴板导入截图');
}
function frame(data){
  const f=data.frame;
  if(live&&data.source==='live'){
    // Keep a replay separate from both the previous and next live session.
    if(f.replay)data={...data,source:'replay'};
    if((source==='replay')!==Boolean(f.replay)){
      if(Journal.active())Journal.finish();
      clearBoard();
    }
  }
  if(!live&&source==='clipboard'&&data.source!=='clipboard')clearBoard();
  if(f.seasonMismatch&&f.seasonMismatch!==db.set){
    if(mismatch!==f.seasonMismatch){
      Journal.discard();
      clearBoard();
      mismatch=f.seasonMismatch;
    }
    source=data.source;res=f.width+' × '+f.height;
    signal='疑似 S'+mismatch+' · 当前资料为 S'+db.set;
    render();return;
  }
  if(mismatch){
    mismatch=0;
    if(f.finished){signal='已结算';render();return;}
  }
  if(live&&data.source==='live'){
    if(f.finished){
      TargetScan.cancel();
      if(Journal.active()||Coach.hasSession()||Lineup.custom){
        Journal.finish(f.place);clearBoard();source='live';signal='已结算 · 复盘已更新';render(true);
      }
      return;
    }
    if(f.scout){TargetScan.cancel();Coach.scouted(f);return;}
    if(f.draft){
      if(source!=='live'||!state?.board?.match||(!Journal.active()&&!Coach.hasSession()))return;
      Object.assign(f,{...state.board,round:f.round||auto.round,shop:[],choices:[],events:[],combat:false,draft:true,missions:[]});
    }
    if(f.match&&Coach.newGame(f)){Journal.finish();clearBoard();}
  }
  if(native&&live&&data.source==='live'&&f.match&&!f.lineupPage&&TargetScan.pending&&data.scanRequest===TargetScan.request&&data.serial){
    send('targets',{serial:data.serial,title:'本局阵容',heading:'识别本局阵容',step:'打开收藏阵容，查看后期详情',targets:[]});
  }
  if(live&&data.source==='live'&&f.lineupPage){
    // A guide is not an observation of any owned units or of the shop.
    if(state)state.held=true;
    source='live';res=f.width+' × '+f.height;
    signal='阵容详情 · '+({checking:'正在核对弈子和站位…',read:'已识别阵容',covered:'返回棋盘后继续分析',incomplete:'名单不完整，保持详情页清晰可见'})[f.lineupPage];
    const picking=TargetScan.pending&&data.scanRequest===TargetScan.request;
    TargetScan.observe(f.lineupPage,data.target);
    if(native&&picking&&data.serial){
      const locked=!TargetScan.pending&&Lineup.custom;
      send('targets',{serial:data.serial,title:'本局阵容',heading:locked?'已锁定 · '+locked.name:'识别本局阵容',
        step:locked?'返回棋盘，继续跟阵':TargetScan.hint,targets:[]});
    }
    render();return;
  }
  Coach.advance(data);
  if(f.choices?.length)Coach.overlay(f,auto);
  if(data.source==='clipboard') {TargetScan.cancel();state=null;live=false;lastBoard='';}
  source=data.source;res=f.width+' × '+f.height;
  state=E.stabilize(live&&source!=='replay'&&!f.lineupPage?state:null,f,Date.now());auto=state?.board||empty();
  signal=f.lineupPage?'截图中是阵容页，请使用对局棋盘':f.match?'':(data.source==='clipboard'?'截图中未找到棋盘，请用完整的 PC 版备战画面。':'备战时展开羁绊栏');
  if(tab==='library' && data.source==='clipboard')showTab('live');else render();
  if(live&&data.source==='live'&&f.match&&miniOnMatch&&!dialog.open&&!compact&&!Settings.visible()){
    miniOnMatch=false;send('mini');
  }
}
function receive(msg){
  const {type,data}=msg;
  if(Coach.receive(type,data))return;
  switch(type){
    case 'lineupSaved':if(live&&source==='live'&&!mismatch&&$('#autoArchive').checked)Roster.receive(data);break;
    case 'lineupRead':Lineup.receive(data);break;
    case 'appVersion':
      $('#appVersion').textContent='v'+data;
      $('#appVersion').title='金铲铲搭子 v'+data;
      break;
    case 'mini':{
      const body=document.body.classList,docked=['dock','fold','badge'].includes(data);
      body.toggle('dockBadge',data==='badge');
      body.toggle('dockFold',data==='fold'||data==='badge');
      if(docked&&body.contains('docked')){Timeline.resized();break;}
      Lineup.close();
      miniOnMatch=false;
      if(dialog.open)closeModal(true);
      Settings.close();
      compact=!!data;
      document.body.classList.toggle('compact',compact);
      body.toggle('docked',docked);
      $('#mini').hidden=data!==true;
      lastHUD='';render(true);Timeline.resized();if(!compact)Guide.resume();break;
    }
    case 'rosterImport':Roster.prepare(data);break;
    case 'library':
      TargetScan.cancel();
      if(db && (db.set!==data.set||db.version!==data.version)){Journal.finish();clearBoard();}
      if(dialog.open)closeModal(true);
      Lineup.refresh(data);
      db=data;
      Settings.vision({set:db.set,phase:'idle',detail:'自动匹配赛季模型'});
      Journal.library(db);
      heroes=Object.fromEntries(db.heroes.map(h=>[h.id,h]));
      traitMap=Object.fromEntries(db.traits.map(h=>[h.name,h]));
      items=Object.fromEntries(db.items.map(h=>[h.id,h]));
      Roster.load();
      $('#version').textContent='S'+db.set+'  ·  '+db.version;
      $('#source').textContent=num(db.battles)+' 局  ·  '+new Date(db.updated).toLocaleString('zh-CN',{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit'})+' 更新';
      lastHUD='';render(true);Settings.refreshData();
      if(!started){
        started=true;
        if(native&&$('#autoRead').checked&&!live&&!source){
          miniOnMatch=$('#autoMini').checked;
          send('autoStart');
        }
      }
      break;
    case 'art':artRev++;lastHUD='';render();break;
    case 'visionUpdate':Settings.vision(data);break;
    case 'progress':progress=!!data;$('#progress').textContent=data;$('#sync').disabled=progress;break;
    case 'error':
      if(live&&data==='等待金铲铲 PC 版启动'&&(mismatch||Coach.hasSession()||Journal.active())){
        Journal.finish();clearBoard();source='live';
      }
      if(live)state=E.stabilize(state,null,Date.now());else state=null;
      auto=state?.board||empty();res='';signal=data;
      render();break;
    case 'importDone':endImport();if(data)toast(data);break;
    case 'suspended':
      if(live){signal='切回游戏后继续识别';if(state)state.held=true;render();}
      break;
    case 'frame':frame(data);break;
    case 'live':
      if(!data)TargetScan.cancel();
      live=!!data;mismatch=0;
      if(live){state=null;auto=empty();signal='';source='live';}
      else if(source==='live'||source==='replay'){source='paused';signal='';}
      render();break;
    case 'copied':
      for(const el of $$('[data-do="copy"],#miniCopy')){
        if((el.id==='miniCopy'?miniRows[0]?.c.compId:el.dataset.id)!==data)continue;
        if(el.dataset.glyph==='check')continue;
        const original=el.getAttribute('aria-label');
        Actions.set(el,'check','已复制');
        setTimeout(()=>{if(el.isConnected&&el.dataset.glyph==='check')Actions.set(el,'copy',original);},1400);
      }
      break;
    case 'toast':toast(data);break;
  }
}
$('#list').innerHTML='<div class="blank"><h2>正在加载阵容</h2>可在「设置 → 数据与知识库」点击「更新数据」重试。</div>';
setStatus();
if(native){
  native.event.listen('buddy-message',ev=>receive(ev.payload)).then(()=>{Roster.sync();send('ready');Settings.syncOverlay();send('config');if(interval!==2)send('interval',{value:interval*1000});}).catch(e=>toast('连接失败 · '+String(e)));
}else{
  window.chrome.webview.addEventListener('message',ev=>receive(ev.data));
  Roster.sync();send('ready');
}
