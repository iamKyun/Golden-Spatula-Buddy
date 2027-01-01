'use strict';
// Buttons that change a target or save data play at the successful action,
// which may come back from disk or a later board scan.
const Sounds=(()=>{
  const operations=[['tap','点击按钮'],['switch','切换页面'],['main','加入主玩'],
    ['star','收藏阵容'],['lock','锁定阵容'],['release','取消锁定'],['nap','暂停识别'],['wake','恢复识别']];
  // Short captions accompany the exact packaged line during previews only.
  const match=[['buy','买牌','来牌啦！'],['deploy','换人','该上场啦！'],['restore','换回','换回来吧。'],
    ['equip','分配装备','记得给装备。'],['position','调整站位','调一下站位。'],['hold','停手','先别刷了。'],
    ['level','升人口','可以升人口了。'],['roll','刷新商店','可以搜牌了。']];
  const cues=new Set(operations.map(([cue])=>cue));
  const actions=new Set(['tab','live','mainToggle','mainFix','replaceMain','starRoster','pinRoster',
    'useRoster','playComp','switchComp','confirmTeam','importCode','scanTarget']);
  const separate=new Set(['rosterSave','rosterApply','lineupApply','uiSounds','cueSounds','speakTips',
    'voicePreview','uiSoundPreview','cueSoundPreview','corgiVoice','corgiVoicePreview']);
  let toggle,character,lockVersion=0,voices=null;
  function play(cue){
    if(!toggle?.checked||!cues.has(cue))return;
    send('sound',{cue},()=>{});
  }
  function stopSalute(cancelAnimation=true){
    ++lockVersion;
    if(cancelAnimation)Motion.cancelLock();
    send('stopSalute',{},()=>{});
  }
  function locked(){
    const version=++lockVersion;
    Motion.locked(()=>{
      // Decoding may finish after a pause, an unlock or a second selection.
      if(version!==lockVersion)return;
      if(character?.checked)send('sound',{cue:toggle.checked?'salute':'saluteVoice'},()=>{});
      else play('lock');
    });
  }
  function clicked(event){
    if(!toggle?.checked)return;
    // A handler can replace the clicked icon or the whole button before bubbling.
    const el=event.composedPath().find(node=>node.tagName==='BUTTON');
    if(!el||el.disabled||separate.has(el.id)||actions.has(el.dataset.do)||
      el.dataset.coach==='lock'||['cueSounds','speakTips'].includes(el.dataset.pref))return;
    play('tap');
  }
  // Auditioning a sample never changes a preference or starts a live cue.
  function samples(prefix,options,command='previewSound'){
    const sample=document.getElementById(prefix+'Sample');
    sample.textContent='';
    let index=0;
    document.getElementById(prefix+'Preview').onclick=()=>{
      if(!options.length)return;
      const [cue,label,line]=options[index];
      const caption=command==='previewVoice'?'「'+line+'」':label;
      sample.textContent=caption+' · '+(index+1)+'/'+options.length;
      index=(index+1)%options.length;
      send(command,{cue});
    };
  }
  // Only installed clips can be auditioned. Live playback belongs entirely
  // to the native overlay after it validates and displays an action.
  function catalog(ids){
    const available=new Set(Array.isArray(ids)?ids:[]);
    const next=match.filter(([id])=>available.has(id));
    if(voices?.length===next.length&&next.every((entry,i)=>voices[i]===entry))return false;
    voices=next;
    samples('voice',voices,'previewVoice');
    return true;
  }
  function voiceState(enabled){
    const count=voices?.length||0;
    const pending=voices===null?'正在检查柯基语音':'局内语音待收录，可单独开启局内提示音';
    document.getElementById('gameVoiceState').textContent=count?'':voices===null?'检查中':'待收录';
    document.getElementById('voicePreview').disabled=!count;
    document.getElementById('speakTips').disabled=!enabled||!count;
    document.getElementById('voiceHint').textContent=!count?pending:!enabled?
      '开启 AI 置顶后可用，仍可试听':'已收录 '+count+' 种柯基提醒。'+
        (count===match.length?'与提示音同时开启时优先播放语音':'两项都开时，缺少语音的场景用提示音');
  }
  function init(){
    toggle=document.getElementById('uiSounds');
    character=document.getElementById('corgiVoice');
    document.addEventListener('click',clicked);
    samples('uiSound',operations);
    samples('cueSound',match);
    document.getElementById('corgiVoicePreview').onclick=()=>{
      send('previewSound',{cue:'saluteVoice'});
    };
  }
  return {init,play,locked,stopSalute,catalog,voiceState};
})();
