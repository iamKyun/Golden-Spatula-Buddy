// Play once at an interaction boundary. Background board reads never animate a list.
const Motion=(()=>{
  const root=document.documentElement;
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  const running=new Set();
  const enabled=()=>root.dataset.motion==='on'&&!document.hidden;
  const ease='cubic-bezier(.22, .78, .24, 1)';
  function play(el,id,frames,duration,extra={}){
    if(!el||!enabled()||!el.animate||!el.getClientRects().length)return;
    for(const old of running){
      if(old.effect.target===el&&old.id===id)old.cancel();
    }
    const animation=el.animate(frames,{duration,easing:ease,id,...extra});
    running.add(animation);
    animation.onfinish=animation.oncancel=()=>running.delete(animation);
    return animation;
  }
  function enter(el,x=0,y=7){
    play(el,'arrival',[{opacity:.64,translate:x+'px '+y+'px'},{opacity:1,translate:'0 0'}],210);
  }
  function pulse(el){
    play(el,'pulse',[{scale:'.86'},{scale:'1.1',offset:.5},{scale:'1'}],320);
  }
  function navigate(from,to){
    if(!enabled()||!from||!to||from===to)return;
    const a=from.getBoundingClientRect(),b=to.getBoundingClientRect();
    if(!a.width||!b.width)return;
    const x=(a.left+a.width/2)-(b.left+b.width/2);
    // Only the glass and the underline travel. Buttons and their hit areas stay still.
    play(to,'tabGlass',[{translate:x+'px',scale:a.width/b.width+' 1'},{translate:'0px',scale:'1 1'}],
      270,{pseudoElement:'::before'});
    play(to,'tabLight',[{translate:x+'px'},{scale:'1.8 1',offset:.52},{translate:'0px',scale:'1'}],
      320,{pseudoElement:'::after'});
    enter(document.querySelector('#content'),-Math.sign(x)*12,0);
  }
  // Keep the click origin if saving a roster sorts its row out of view.
  function point(el){
    if(!el?.isConnected||!el.getClientRects().length)return null;
    const r=el.getBoundingClientRect(),x=r.left+r.width/2,y=r.top+r.height/2;
    const host=el.closest(':popover-open,dialog[open]')||document.body;
    const top=document.elementFromPoint(x,y);
    if(!top||!(el.contains(top)||top.contains(el)||el.closest('button')?.contains(top)))return null;
    return {host,x,y};
  }
  function sparkle(el,color='gold'){
    if(!enabled())return;
    const origin=el?.host?el:point(el);
    if(!origin?.host.isConnected)return;
    const {host,x,y}=origin;
    if(host!==document.body&&!host.matches(':popover-open,dialog[open]'))return;
    host.querySelector(':scope > .littleStars')?.remove();
    const cluster=document.createElement('span');
    cluster.className='littleStars '+color;
    cluster.setAttribute('aria-hidden','true');
    host.append(cluster);
    // Fixed descendants of a blurred sheet can be relative to that sheet.
    const offset=cluster.getBoundingClientRect();
    cluster.style.left=(x-offset.x)+'px';
    cluster.style.top=(y-offset.y)+'px';
    const rays=[[-22,-20,10],[3,-31,6],[24,-14,12],[23,12,6],[-8,21,8],[-29,3,5]];
    for(const [dx,dy,size] of rays){
      const star=document.createElement('i');
      star.style.setProperty('--diameter',size+'px');
      star.style.setProperty('--dx',dx+'px');
      star.style.setProperty('--dy',dy+'px');
      cluster.append(star);
    }
    const life=play(cluster,'sparkle',[{opacity:1},{opacity:1,offset:.55},{opacity:0}],610);
    if(!life){cluster.remove();return;}
    life.finished.then(()=>cluster.remove(),()=>cluster.remove());
  }
  function reward(action,id,origin){
    if(!enabled())return;
    const color=action==='starRoster'||action==='watch'?'gold':action==='mainFix'?'peach':'sky';
    const buttons=document.querySelectorAll('button[data-do="'+action+'"]');
    const button=[...buttons].find(b=>b.dataset.id===id&&point(b));
    if(!button){sparkle(origin,color);return;}
    const icon=button.querySelector('svg,.actionArt');
    play(icon,'reward',[{scale:'.6',rotate:'-28deg'},{scale:'1.38',rotate:'9deg',offset:.46},{scale:'1',rotate:'0deg'}],435);
    play(button,'ring',[{boxShadow:'0 0 0 0 var(--accent-line)'},{boxShadow:'0 0 0 8px transparent'}],465);
    sparkle(point(icon)||point(button)||origin,color);
  }
  // A single pose is shared by the large waiting illustration and the small
  // live portrait. Keep the helmet and neck stationary during every gesture.
  const rail=document.getElementById('coachRail');
  function coach(pose){
    if(rail.dataset.pose===pose)return;
    rail.dataset.pose=pose;
    for(const a of running)if(a.id==='salute'||a.id==='glint')a.cancel();
  }
  function advise(){
    if(!enabled()||rail.dataset.pose==='paused')return;
    const paw=rail.querySelector('#railTitle .coachPaw');
    play(paw,'salute',[
      {transform:'none'},{transform:'translateY(1.5%) rotate(3deg)',offset:.15},
      {transform:'translateY(-6%) rotate(-11deg)',offset:.47},
      {transform:'translateY(-4%) rotate(-7deg)',offset:.72},{transform:'none'}
    ],730);
    play(paw,'glint',[{opacity:0,scale:'.3'},{opacity:1,scale:'1.2',offset:.42},
      {opacity:0,scale:'.65',rotate:'40deg'}],540,{pseudoElement:'::after',delay:180});
  }
  function init(read,save){
    document.getElementById('railTitle').prepend(rail.querySelector('.coachMascot').cloneNode(true));
    const toggle=document.getElementById('motion');
    toggle.checked=read('motion')!=='off';
    function sync(){
      root.dataset.motion=toggle.checked&&!reduced.matches?'on':'off';
      root.toggleAttribute('data-background',document.hidden);
      if(!enabled())for(const a of running)a.cancel();
      document.getElementById('motionHint').textContent=reduced.matches?
        '系统已开启减少动态效果，当前使用静态界面':'柯基教练的表情、切页和操作反馈';
    }
    toggle.onchange=()=>{save('motion',toggle.checked?'on':'off');sync();};
    reduced.addEventListener('change',sync);
    document.addEventListener('visibilitychange',sync);
    sync();
  }
  return {init,enter,pulse,navigate,reward,sparkle,point,coach,advise};
})();
