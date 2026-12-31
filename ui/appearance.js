'use strict';
// Run before the first stylesheet. The preference and the currently painted
// scheme are separate so a system change never replaces a manual selection.
(()=>{
  const root=document.documentElement;
  const system=window.matchMedia('(prefers-color-scheme: dark)');
  const allowed=['system','light','dark'];
  let mode='system';
  try{
    const saved=localStorage.getItem('appearance');
    if(allowed.includes(saved))mode=saved;
  }catch{}
  function apply(){
    root.dataset.appearance=mode;
    root.dataset.scheme=mode==='system'?(system.matches?'dark':'light'):mode;
  }
  apply();
  system.addEventListener('change',()=>{if(mode==='system')apply();});
  document.addEventListener('DOMContentLoaded',()=>{
    const modes=document.getElementById('appearanceModes');
    if(!modes)return;
    for(const input of modes.querySelectorAll('input[type=radio][name=appearance]')){
      input.checked=input.value===mode;
      input.addEventListener('change',()=>{
        if(!input.checked||!allowed.includes(input.value))return;
        mode=input.value;
        apply();
        try{localStorage.setItem('appearance',mode);}
        catch{if(typeof toast==='function')toast('无法保存界面模式，本次使用仍生效');}
      });
    }
  },{once:true});
})();
