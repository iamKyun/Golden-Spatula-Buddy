'use strict';
// Buttons that change a target or save data play at the successful action,
// which may come back from disk or a later board scan.
const Sounds=(()=>{
  const operations=[['tap','点击按钮'],['switch','切换页面'],['main','加入主玩'],
    ['star','收藏阵容'],['lock','锁定阵容'],['release','取消锁定'],['nap','暂停识别'],['wake','恢复识别']];
  const match=[['buy','买牌'],['deploy','换人'],['restore','换回'],['equip','分配装备'],
    ['position','调整站位'],['hold','停手'],['level','升人口'],['roll','刷新商店']];
  const cues=new Set(operations.map(([cue])=>cue));
  const actions=new Set(['tab','live','mainToggle','mainFix','starRoster','pinRoster',
    'useRoster','playComp','switchComp','importCode','scanTarget']);
  const separate=new Set(['rosterSave','rosterApply','lineupApply','uiSounds','cueSounds',
    'voicePreview','uiSoundPreview','cueSoundPreview','corgiVoice','corgiVoicePreview']);
  let toggle,character,lockVersion=0;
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
      el.dataset.coach==='lock'||el.dataset.pref==='cueSounds')return;
    play('tap');
  }
  // Auditioning a sample never changes a preference or starts a live cue.
  function samples(prefix,options){
    const sample=document.getElementById(prefix+'Sample');
    let index=0;
    document.getElementById(prefix+'Preview').onclick=()=>{
      const [cue,label]=options[index];
      sample.textContent=label+' · '+(index+1)+'/'+options.length;
      index=(index+1)%options.length;
      send('previewSound',{cue});
    };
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
    document.getElementById('voicePreview').onclick=()=>{
      document.getElementById('voiceSample').textContent='血量危险，先稳血。';
      // This is a Windows narration sample. The sound mixer keeps character
      // speech out of its way for the same duration.
      const role=document.getElementById('corgiVoicePreview');
      role.disabled=true;
      clearTimeout(voiceTimer);
      voiceTimer=setTimeout(()=>{role.disabled=false;},2400);
      send('previewVoice');
    };
  }
  let voiceTimer;
  return {init,play,locked,stopSalute};
})();
