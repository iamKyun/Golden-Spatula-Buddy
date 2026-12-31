'use strict';
// One accessible name per control, shared with the visible hover / focus hint.
const Actions=(()=>{
  const paths={
    volume:'M3 9h4l5-4v14l-5-4H3zM16 9a5 5 0 0 1 0 6m3-9a9 9 0 0 1 0 12',
    moon:'M20 14.5A9 9 0 0 1 9.5 4 9 9 0 1 0 20 14.5zM17 3v5m-2.5-2.5h5',
    display:'M5 4h14q2 0 2 2v10q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM12 18v3m-4 0h8M3 14h18',
    info:'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M12 11v6m0-10v.2',
    shop:'M5 8h14l2 13H3L5 8zM8 10V7a4 4 0 0 1 8 0v3',
    swap:'M3 7h17l-4-4m5 14H4l4 4',
    importCode:'M12 3v12m-5-5 5 5 5-5M4 14v5q0 2 2 2h12q2 0 2-2v-5',
    swords:'M3 3l5 1 13 13-4 4L4 8 3 3M14 19l5-5M21 3l-5 1-2 2m-4 8-7 7m7-3-5-5m16-10-1 5-2 2',
    library:'M4 4h4v16H4zM11 4v16m3-15 4-1 3 15-4 1z',
    play:'M9 7l8 5-8 5zM3 8V5q0-2 2-2h3M16 3h3q2 0 2 2v3M21 16v3q0 2-2 2h-3M8 21H5q-2 0-2-2v-3',
    scanTeam:'M3 8V4h5m8 0h5v4m0 8v4h-5m-8 0H3v-4M14.5 10a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0M7.5 17c0-5 9-5 9 0',
    camera:'M3 7h4l2-3h6l2 3h4v13H3zM16 13a4 4 0 1 1-8 0 4 4 0 0 1 8 0',
    calibrate:'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M12 1v5m0 12v5M1 12h5m12 0h5M14 12a2 2 0 1 1-4 0 2 2 0 1 1 4 0',
    route:'M4 4h16v16H4zM4 9h16M9 9v11m4-4 2-3 2 1',
    edit:'M5 15l11-11a2 2 0 0 1 3 0l1 1a2 2 0 0 1 0 3L9 19l-6 2zM14 6l4 4',
    erase:'M3 13l10-10 8 8-9 9H8zM7 9l8 8m-3 3h9',
    trash:'M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15m-8 4v7m4-7v7',
    arrowDown:'M12 4v15m-7-7 7 7 7-7',
    folder:'M3 19V5h7l2 2h9v4H7l-4 8h15l4-8',
    minus:'M4 12h16',
    lock:'M5 10h14v11H5zM8 10V7a4 4 0 1 1 8 0v3m-4 4v3',
    unlock:'M5 10h14v11H5zM8 10V7a4 4 0 1 1 8 0m-4 7v3',
    noCopy:'M6 6v10q0 2 2 2h9M10 6h8v7M8 3h13v13M3 3l18 18',
    chart:'M4 20h16M6 16v-5m6 5V4m6 12V8',
    layers:'M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5',
    people:'M13 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0M2 20v-2c0-5 14-5 14 0v2M17 4a4 4 0 0 1 0 8m1 3q4 0 4 5',
    person:'M16 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0M4 20v-2c0-5 16-5 16 0v2',
    personOK:'M13 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0M2 20v-2c0-5 14-5 14 0v2M16 10l2 2 4-5',
    gear:'M5 3h14l2 6-9 12L3 9zM3 9h18m-9 12L8 9l4-6 4 6z',
    hex:'M12 2l9 5v10l-9 5-9-5V7zM13 6l-5 7h4l-1 5 5-7h-4z',
    save:'M4 3h13l4 4v14H3V3zM8 3v6h8V3M8 21v-7h8v7',
    plug:'M8 3v5m8-5v5M5 8h14v2a7 7 0 0 1-14 0zM12 17v4',
    power:'M12 2v9m-5-6a9 9 0 1 0 10 0',
    timer:'M20 14a8 8 0 1 1-16 0 8 8 0 0 1 16 0M10 2h4m-2 4V2m6 6 2-2m-8 4v4l3 2',
    medal:'M7 3h10v5a5 5 0 0 1-10 0zM7 5H3v1q0 5 5 5m9-6h4v1q0 5-5 5m-4 2v7m-5 1h10',
    balance:'M12 3v17m-5 1h10M3 6h18M6 6l-4 9h8zm12 0-4 9h8z',
    star:'m12 2 3 6.5 7 .8-5.2 5 1.4 7-6.2-3.5-6.2 3.5 1.4-7L2 9.3l7-.8z',
    sword:'M4 20 18 6m-2-2 5-1-1 5L10 18l-4-4zM4 12l8 8',
    sun:'M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l2 2m10 10 2 2M5 19l2-2M17 7l2-2',
    cross:'M9 3h6v6h6v6h-6v6H9v-6H3V9h6z',
    wait:'M6 3h12M6 21h12M7 3v5l10 8v5M17 3v5L7 16v5'
  };
  let owner,timer,tip,keyboard=false;
  // Only observe the active button's ancestors while a tooltip is actually visible.
  const observer=new MutationObserver(()=>{
    if(!owner?.isConnected||!owner.getClientRects().length)hide();
  });
  function hide(){
    clearTimeout(timer);
    observer.disconnect();
    if(tip)tip.hidden=true;
    owner=null;
  }
  function show(el){
    if(!el.isConnected||!el.getClientRects().length)return hide();
    const text=el.dataset.tip||el.getAttribute('aria-label');
    if(!text)return hide();
    // A popover sits above every ordinary z-index, including the document tooltip.
    const host=el.closest(':popover-open')||document.body;
    if(tip.parentElement!==host)host.append(tip);
    tip.textContent=text;
    tip.hidden=false;
    const rect=el.getBoundingClientRect(),w=tip.offsetWidth,h=tip.offsetHeight;
    const below=rect.bottom+8;
    const y=below+h<innerHeight-6?below:rect.top-h-8;
    tip.style.left=Math.round(Math.max(6,Math.min(innerWidth-w-6,rect.left+(rect.width-w)/2)))+'px';
    tip.style.top=Math.round(Math.max(6,Math.min(innerHeight-h-6,y)))+'px';
    for(let p=el.parentElement;p&&p!==document.body;p=p.parentElement)observer.observe(p,{childList:true});
  }
  function hint(el,immediate=false){
    if(owner===el&&!immediate)return;
    hide();
    if(!el)return;
    owner=el;
    if(immediate)show(el);
    else timer=setTimeout(()=>show(el),230);
  }
  function install(){
    tip=$('#buttonTip');
    for(const button of $$('button[data-glyph]')){
      button.innerHTML=content(button.dataset.glyph,button.getAttribute('aria-label'),button.dataset.caption);
    }
    const target=e=>e.target.closest('button[aria-label]:not([data-pane]),label[data-tip],#callCount[data-tip],#railLog [data-tip],#matchPanel [data-tip],.dataCredits a');
    document.addEventListener('pointerover',e=>{
      const el=target(e);
      if(el)hint(el);
    });
    document.addEventListener('pointerout',e=>{
      if(owner&&!owner.contains(e.relatedTarget))hide();
    });
    document.addEventListener('keydown',()=>keyboard=true,true);
    document.addEventListener('pointerdown',()=>keyboard=false,true);
    document.addEventListener('focusin',e=>{
      if(keyboard&&e.target.matches(':focus-visible'))hint(target(e),true);
    });
    for(const type of ['pointerdown','keydown','focusout','scroll','click'])document.addEventListener(type,()=>{if(owner)hide();},true);
    window.addEventListener('resize',hide);
    window.addEventListener('blur',hide);
  }
  // Omitted captions keep compact tools icon-only. An empty one follows
  // the accessible name, including changes such as Save -> Confirm.
  const artwork={mainAdd:'main-add.png',mainRemove:'main-remove.png'};
  function content(glyph,label,caption){
    const image=artwork[glyph];
    const symbol=image?'<img class="actionArt" src="'+image+'" alt="" width="18" height="18" draggable="false">':icon(glyph);
    return symbol+(caption==null?'':'<span class="actionLabel">'+esc(caption||label)+'</span>');
  }
  function set(el,glyph,label,caption=el.dataset.caption){
    if(el.dataset.glyph===glyph&&el.getAttribute('aria-label')===label&&el.dataset.caption===caption)return;
    if(caption!=null)el.dataset.caption=caption;
    if(el.dataset.glyph!==glyph||caption!=null){
      const count=el.querySelector('.count');
      el.innerHTML=content(glyph,label,caption);
      if(count)el.append(count);
    }
    el.dataset.glyph=glyph;
    el.setAttribute('aria-label',label);
    if(owner===el)hide();
  }
  function button(attrs,glyph,label,number,caption){
    const badge=number==null?'':'<span aria-hidden="true" class="count">'+esc(number)+'</span>';
    const text=caption==null?'':' data-caption="'+esc(caption)+'"';
    return '<button '+attrs+' data-glyph="'+glyph+'" aria-label="'+esc(label)+'"'+text+'>'+content(glyph,label,caption)+badge+'</button>';
  }
  return {paths,install,set,button,hint,hide};
})();
