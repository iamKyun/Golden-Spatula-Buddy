'use strict';
const Settings=(()=>{
  let goal='balance';
  const visible=()=>!$('#settingsPage').hidden;
  function read(key){
    try{return localStorage.getItem(key);}catch{return null;}
  }
  function save(key,value){
    try{localStorage.setItem(key,value);}catch{toast('无法保存偏好，本次使用仍生效');}
  }
  function showOverlayState(){
    const enabled=$('#hudEnabled').checked;
    for(const button of $$('button[data-do="hud"]')){
      Actions.set(button,enabled?'eye':'eyeOff','局内浮层');
      button.setAttribute('aria-pressed',String(enabled));
      button.dataset.tip=enabled?'隐藏局内浮层':'显示局内浮层';
    }
    $('#rapidShop').disabled=!enabled;
    $('#fieldMarks').disabled=!enabled;
    return enabled;
  }
  function syncOverlay(){
    const enabled=showOverlayState();
    if(native)send('overlay',{enabled,fast:$('#rapidShop').checked,theme:document.documentElement.dataset.theme});
  }
  function init(){
    for(const id of ['hudEnabled','rapidShop']){
      const el=$('#'+id);
      el.checked=read(id)!=='no';
      el.onchange=()=>{save(id,el.checked?'yes':'no');syncOverlay();};
    }
    showOverlayState();
    $('#themeChoices').addEventListener('change',()=>queueMicrotask(syncOverlay));
    for(const id of ['autoRead','autoArchive','fieldMarks','speakTips','autoScout','recordGames']){
      const el=$('#'+id);
      el.checked=id==='speakTips'?read(id)==='yes':read(id)!=='no';
      el.onchange=()=>{
        save(id,el.checked?'yes':'no');
        if(id==='autoArchive')Roster.sync();
        if(id==='speakTips'&&!el.checked)send('voice');
        if(id==='recordGames'&&!el.checked)Journal.finish();
        if(db)render(true);
      };
    }
    const mini=$('#autoMini'),delay=$('#interval');
    mini.checked=read('autoMini')==='yes';
    mini.onchange=()=>{
      save('autoMini',mini.checked?'yes':'no');
      miniOnMatch=live&&mini.checked;
      setStatus();
    };
    const stored=read('yikeInterval');
    if([...delay.options].some(o=>o.value===stored))delay.value=stored;
    interval=Number(delay.value)/1000;
    delay.onchange=()=>{
      interval=Number(delay.value)/1000;
      save('yikeInterval',delay.value);
      send('interval',{value:Number(delay.value)});
      setStatus();
    };
    const selected=read('yikeGoal');
    const choice=$$('#goals input').find(el=>el.value===selected);
    if(choice){choice.checked=true;goal=choice.value;}
    $('#goalName').textContent=$('#goals input:checked').getAttribute('aria-label');
    $('#goals').onchange=e=>{
      $('#goalName').textContent=e.target.getAttribute('aria-label');
      goal=e.target.value;
      save('yikeGoal',goal);
      render(true);
    };
    for(const button of $$('.settingsSide [data-pane]')){
      button.append(button.getAttribute('aria-label'));
      button.onclick=()=>select(button.dataset.pane);
    }
  }
  function resetConfirmation(){
    const button=$('#forgetSamples');
    button.disabled=!db;
    delete button.dataset.yes;
    Actions.set(button,'erase','清除本季校准样本');
    const reset=$('#aiForm [data-coach=resetConfig]');
    if(reset){delete reset.dataset.yes;Actions.set(reset,'trash','删除接口和密钥');}
  }
  function select(section){
    for(const button of $$('.settingsSide [data-pane]')){
      const current=button.dataset.pane===section;
      if(current)button.setAttribute('aria-current','page');
      else button.removeAttribute('aria-current');
      $('#'+button.dataset.pane+'Pane').hidden=!current;
    }
    resetConfirmation();
    if(section==='ai'&&!$('#aiBase'))refreshAI();
    if(section==='data')refreshData();
    $('.settingsBody').scrollTop=0;
  }
  function refreshAI(){
    if(visible())$('#aiForm').innerHTML=Coach.settings();
  }
  function vision({set,phase,detail,percent}){
    if(!db||db.set!==set)return;
    const row=$('#visionRow'),bar=$('#visionProgress'),button=$('#syncVision');
    const downloading=phase==='downloading'&&Number.isFinite(percent);
    row.dataset.phase=phase;
    bar.hidden=!downloading;
    if(downloading)bar.value=percent;
    $('#visionStatus').textContent='S'+set+' · '+detail+(downloading?' '+bar.value+'%':'');
    button.disabled=['checking','downloading','installing','deferred'].includes(phase);
    Actions.set(button,'refresh',phase==='error'?'重试更新视觉增强包':'检查视觉增强包更新');
  }
  function refreshData(){
    if(!visible())return;
    $('#forgetSamples').disabled=!db;
    if($('#dataPane').hidden)return;
    $('#dataStatus').textContent=db?'S'+db.set+' · '+db.version+'　'+$('#source').textContent:'暂无本地数据';
    $('#sync').disabled=progress;
    Coach.showKnowledge();
  }
  function open(){
    if(visible()||compact||dialog.open)return;
    $('main').hidden=true;
    $('#settingsPage').hidden=false;
    const button=$('#settingsButton');
    Actions.set(button,'back',tab==='library'?'返回阵容库':'返回对局');
    button.setAttribute('aria-expanded','true');
    $$('header nav button').forEach(el=>{el.classList.remove('on');el.removeAttribute('aria-current');});
    select('general');
  }
  function close(){
    if(!visible())return;
    // Never keep an unsaved credential or a pending search after leaving settings.
    $('#aiForm').replaceChildren();
    Coach.clearLookup();
    $('#settingsPage').hidden=true;
    $('main').hidden=false;
    const button=$('#settingsButton');
    Actions.set(button,'cog','设置');
    button.setAttribute('aria-expanded','false');
    const current=$('header nav [data-id="'+tab+'"]');
    current.classList.add('on');
    current.setAttribute('aria-current','page');
    if(document.activeElement===document.body&&document.body.matches(':focus-visible'))button.focus({preventScroll:true});
    Timeline.resized();
  }
  return {init,syncOverlay,open,close,visible,refreshAI,refreshData,vision,resetConfirmation,get goal(){return goal;}};
})();
