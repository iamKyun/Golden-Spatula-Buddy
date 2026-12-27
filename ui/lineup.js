'use strict';
// A manually completed target belongs to this game only. Never add it to the synced database.
const Lineup=(()=>{
  let custom=null, generation=0;
  const form=()=>$('#lineupForm');
  const find=id=>id==='imported'?custom:db?.comps.find(c=>c.compId===id);
  function close(){
    generation++;
    if(form().matches(':popover-open'))form().hidePopover();
    form().reset();
    $('#lineupFaces').replaceChildren();
    $('#importCode').setAttribute('aria-expanded','false');
  }
  function reset(){close();custom=null;}
  function resolve(){
    if(mismatch)return {error:'赛季不符，当前目标未更改'};
    const result=E.resolveCode($('#lineupCode').value,db);
    const names=$('#lineupNames');
    names.hidden=!result.code;
    if(!result.code)return result;
    if(custom?.gameCode===result.code&&!names.value.trim())return {team:custom};
    if(!names.value.trim())return {error:'此码未收录，请补充本赛季弈子，主 C 在前'};
    return E.customTeam(result.code,names.value,db);
  }
  function preview(){
    const {team,error}=resolve();
    $('#lineupApply').disabled=!team;
    $('#lineupInfo').textContent=team?team.name+' · '+E.playable(team).length+' 人':error;
    $('#lineupFaces').innerHTML=team?E.playable(team).map(h=>image('h',h.heroId)).join(''):'';
    return team;
  }
  function apply(team){
    if(!team||mismatch)return;
    close();
    custom=team.imported?team:null;
    lastHUD='';
    Settings.close();
    Coach.select(team.compId,true);
  }
  function open(text=''){
    if(!db||mismatch){toast(mismatch?'赛季不符，当前目标未更改':'请先同步阵容库');return;}
    const {team}=E.resolveCode(text,db);
    if(team){apply(team);return;}
    form().reset();
    $('#lineupCode').value=text;
    preview();
    form().showPopover();
    $('#importCode').setAttribute('aria-expanded','true');
    const box=$('#lineupNames').hidden?$('#lineupCode'):$('#lineupNames');
    box.focus();box.select();
  }
  async function read(){
    const token=++generation;
    if(!db||mismatch)return open();
    const text=native?await native.core.invoke('clipboard_code').catch(()=>''):'';
    if(token===generation)open(text||'');
  }
  function init(){
    $('#lineupClose').onclick=close;
    form().addEventListener('beforetoggle',e=>{
      if(e.newState==='closed'){
        generation++;
        form().reset();
        $('#lineupFaces').replaceChildren();
        $('#lineupInfo').textContent='';
        $('#importCode').setAttribute('aria-expanded','false');
      }
    });
    $('#lineupCode').oninput=()=>{$('#lineupNames').value='';preview();};
    $('#lineupNames').oninput=preview;
    form().onsubmit=e=>{e.preventDefault();apply(preview());};
  }
  function refresh(next){
    close();
    if(custom&&custom.heroes.some(u=>!next.heroes.some(h=>h.id===u.heroId&&h.name===u.heroName&&h.price===u.price)))custom=null;
  }
  function copy(id){
    if(id==='imported'&&custom)send('copyImport',{code:custom.gameCode});
    else send('copy',{id});
  }
  return {init,read,open,find,reset,close,refresh,copy,get custom(){return custom;},release(){generation++;custom=null;}};
})();
