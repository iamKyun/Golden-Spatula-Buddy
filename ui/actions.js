'use strict';
// One accessible name per control, shared with the visible hover / focus hint.
const Actions=(()=>{
  // Keep compact disclosure and binary marks in the current text color.
  const marks={
    arrow:'M9 5l7 7-7 7',arrowDown:'M12 4v15m-7-7 7 7 7-7',
    close:'M6 6l12 12M6 18 18 6',plus:'M12 5v14M5 12h14',minus:'M4 12h16',check:'M4 12l6 6L20 6'
  };
  const assets=[
    'sword','library','chart','spark','cog','board','scanTeam','importCode','grid','book',
    'balance','shield','medal','shop','volume','pause','play','pin','lock','unlock',
    'star','coins','heart','level','flag','moon','sun','display','settings','info',
    'gear','hex','person','people','folder','edit','erase','trash','save','paste',
    'copy','link','search','calibrate','route','refresh','swap','layers','plug','timer','back'
  ];
  // Build once from local names. Inline SVG preserves the different icon sizes
  // used in the timeline, toolbars and narrow layouts without adding a wrapper.
  const symbols=new Map(),controls=new Map();
  const picture=(name,cls='')=>'<image'+(cls?' class="'+cls+'"':'')+' href="icons/'+name+'.png" width="96" height="96"/>';
  const art=(name,body)=>'<svg class="glyphArt" data-art="'+name+'" viewBox="0 0 96 96" aria-hidden="true">'+body+'</svg>';
  for(const [name,d] of Object.entries(marks)){
    symbols.set(name,'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="'+d+'"/></svg>');
  }
  for(const name of assets)symbols.set(name,art(name,picture(name)));
  for(const [name,source] of Object.entries({scan:'scanTeam',camera:'scanTeam',reset:'refresh',wait:'timer',help:'book'})){
    symbols.set(name,symbols.get(source));
  }
  const slash='<path d="M13 13 83 83" stroke="#fff4e3" stroke-width="20" stroke-linecap="round"/>'+
    '<path d="M13 13 83 83" stroke="#dc4558" stroke-width="12" stroke-linecap="round"/>';
  symbols.set('noCopy',art('noCopy',picture('copy')+slash));
  symbols.set('power',art('power',picture('plug')+slash));
  const badge='<circle cx="72" cy="69" r="23" fill="#14865d" stroke="#fff" stroke-width="5"/>';
  symbols.set('personOK',art('personOK',picture('person')+badge+'<path d="m60 69 8 8 16-17" stroke="white" fill="none" stroke-width="7"/>'));
  symbols.set('cross',art('cross',picture('heart')+badge+'<path d="M72 55v28M58 69h28" stroke="white" stroke-width="8"/>'));
  // A full-size action uses its subject plus a shared badge. Keep a bare
  // plus only on a cell, portrait corner or recipe connector.
  const createBadge='<circle cx="69" cy="69" r="26" fill="#087456" stroke="white" stroke-width="5"/>'+
    '<path d="M69 56v26M56 69h26" stroke="white" stroke-width="9" stroke-linecap="round"/>';
  for(const [name,subject] of Object.entries({
    rosterAdd:'board',strategyAdd:'book',profileAdd:'plug',unitAdd:'person',hexAdd:'hex',gearAdd:'gear'
  }))symbols.set(name,art(name,'<g transform="scale(.85)">'+picture(subject)+'</g>'+createBadge));

  // Static readouts need only their resting image. Keep the extra moving
  // pieces on interactive controls, where a single gesture can play them.
  const blades=picture('sword','blade leftBlade')+picture('sword','blade rightBlade');
  symbols.set('swords',art('swords',blades));
  controls.set('swords',art('swords',blades+picture('spark','impact')+
    '<path class="sparks" fill="#ffb430" d="M33 35 7 32 12 23ZM63 35 89 32 84 23ZM38 45 12 59 9 50ZM58 45 84 59 87 50Z"/>'));
  controls.set('library',art('library',picture('library','shelf')+picture('book','spread')+picture('book','leaf')));
  controls.set('book',art('book',picture('book')+picture('book','leaf')));
  controls.set('chart',art('chart',picture('chart','whole')+picture('chart','bar shortBar')+
    picture('chart','bar middleBar')+picture('chart','bar tallBar')));
  for(const name of ['lock','unlock']){
    controls.set(name,art(name,picture(name,'whole')+picture(name,'shackle')+picture(name,'lockBody')));
  }
  const icon=(name,interactive=false)=>(interactive&&controls.get(name))||symbols.get(name)||'';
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
    const host=el.closest(':popover-open,dialog:modal')||document.body;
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
    const symbol=image?'<img class="actionArt" src="'+image+'" alt="" width="18" height="18" draggable="false">':icon(glyph,true);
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
  // The native select owns this inert label. Only its collapsed text can
  // ellipsize. Long profile and lineup names stay readable in the picker.
  const selectLabel=typeof HTMLSelectedContentElement==='function'?
    '<button type="button"><selectedcontent></selectedcontent></button>':'';
  return {icon,install,set,button,hint,hide,selectLabel};
})();
