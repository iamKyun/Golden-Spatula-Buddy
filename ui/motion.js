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
  function slideLens(from,to){
    if(!enabled()||!from||!to||from===to)return;
    const a=from.getBoundingClientRect(),b=to.getBoundingClientRect();
    if(!a.width||!b.width)return;
    const x=(a.left+a.width/2)-(b.left+b.width/2);
    // Stretch just the glass. The labels and their hit areas stay still.
    play(to,'tabGlass',[
      {translate:x+'px',scale:a.width/b.width+' 1'},
      {translate:x*.35+'px',scale:'1.11 .93',offset:.42},
      {translate:-Math.sign(x)*2+'px',scale:'.98 1.02',offset:.77},
      {translate:'0px',scale:'1'}],320,{pseudoElement:'::before',easing:'ease-in-out'});
    return x;
  }
  function navigate(from,to){
    const x=slideLens(from,to);
    if(x===undefined)return;
    play(to,'tabLight',[{translate:x+'px'},{scale:'1.8 1',offset:.52},{translate:'0px',scale:'1'}],
      320,{pseudoElement:'::after'});
    enter(document.querySelector('#content'),-Math.sign(x)*12,0);
  }
  function segmentMotion(group){
    // These controls can also change when the other page mirrors a preference.
    let active=group.querySelector('input:checked');
    group.addEventListener('change',event=>{
      const next=event.target;
      if(next.type!=='radio'||!next.checked)return;
      slideLens(active?.parentElement,next.parentElement);
      active=next;
    });
    group.addEventListener('pointerdown',()=>{active=group.querySelector('input:checked');});
    group.addEventListener('focusin',()=>{active=group.querySelector('input:checked');});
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
  // The two portraits share one player. A sheet is decoded on demand and
  // released after its action. Nothing ticks between gestures.
  const rail=document.getElementById('coachRail'),empty=document.getElementById('railEmpty');
  const main=rail.closest('main');
  // Both halves of the nap share a drawing with the sleeping still. Leave the
  // decoded sheet behind when resting, even if recognition stays paused for hours.
  const asleepFrame=28;
  let portrait=null,pose='',job=null,idleTimer=0,nextIdle='march',intent=null;
  function cancelGesture(){
    clearTimeout(idleTimer);
    if(job){
      cancelAnimationFrame(job.frame);
      job.tiles?.close();
      delete job.target.dataset.action;
      job=null;
    }
  }
  function scheduleIdle(delay){
    clearTimeout(idleTimer);
    idleTimer=setTimeout(()=>{
      const action=nextIdle;
      nextIdle=action==='march'?'cheer':action==='cheer'?'hop':'march';
      gesture(action);
    },delay);
  }
  function gesture(action,{cue,notify}={}){
    const nap=action==='nap';
    if(!portrait||job||!enabled()||pose==='paused'&&!nap)return;
    const target=portrait,canvas=target.querySelector('canvas'),sheet=new Image();
    const clip=job={target,action,cue,frame:0,index:nap&&rail.hasAttribute('data-asleep')?asleepFrame:0,
      to:nap&&pose==='paused'?asleepFrame:59,period:action==='salute'?56:nap||action==='cheer'?40:1000/60};
    function finish(){
      if(job!==clip)return;
      cancelGesture();
      if(nap)rail.toggleAttribute('data-asleep',pose==='paused');
      if(!enabled())return;
      if(pose==='paused'&&!nap)gesture('nap',{cue:clip.cue});
      else if(pose==='scan'&&nap)gesture('study');
      else if(clip.salute&&['idle','match'].includes(pose))gesture('salute',{notify:clip.salute});
      else if(pose==='idle')scheduleIdle(5700);
      // An unavailable or malformed sheet should not mute a confirmed lock.
      notify?.();
    }
    const small=empty.hidden,size=small?96:336;
    const file=action+(small?'-small':'')+'.webp';
    sheet.src=new URL('corgi/'+file,target.querySelector('.coachBody').src).href;
    sheet.decode().then(async()=>{
      if(job!==clip)return;
      const ctx=canvas.getContext('2d');
      if(!ctx||sheet.naturalWidth!==size*10||sheet.naturalHeight!==size*6){finish();return;}
      const edge=Math.min(size,Math.ceil(canvas.clientWidth*devicePixelRatio*(nap||action==='salute'?600/448:1)));
      if(!edge){finish();return;}
      const tiles=await createImageBitmap(sheet,{
        resizeWidth:edge*10,resizeHeight:edge*6,resizeQuality:'high'
      });
      if(job!==clip){tiles.close();return;}
      clip.tiles=tiles;
      if(canvas.width!==edge)canvas.width=canvas.height=edge;
      function draw(index){
        ctx.clearRect(0,0,edge,edge);
        ctx.drawImage(tiles,index%10*edge,Math.floor(index/10)*edge,edge,edge,0,0,edge,edge);
      }
      draw(clip.index);
      function tick(now){
        if(job!==clip)return;
        if(!enabled()){finish();return;}
        if(clip.start===undefined){
          target.dataset.action=nap&&pose!=='paused'?'wake':action;
          clip.start=now;
          clip.from=clip.index;
          if(notify){const onStart=notify;notify=null;onStart();}
        }
        const elapsed=(now-clip.start)/clip.period;
        if(clip.index===clip.to&&(nap||clip.landing||elapsed>=60)){finish();return;}
        // Only an interrupted gesture may skip drawings to land early.
        const distance=Math.min(Math.round(elapsed),Math.abs(clip.to-clip.from),
          clip.landing?Infinity:Math.abs(clip.index-clip.from)+1);
        const index=clip.from+Math.sign(clip.to-clip.from)*distance;
        if(clip.index!==index){
          draw(index);
          // The falling spatula has 110 ms of air before its first bounce.
          if(nap&&index>clip.index&&(index===12&&clip.cue==='nap'||index===30&&clip.cue==='wake')){
            Sounds.play(clip.cue);
            clip.cue=null;
          }
          clip.index=index;
        }
        clip.frame=requestAnimationFrame(tick);
      }
      clip.frame=requestAnimationFrame(tick);
    }).catch(finish);
  }
  function land(){
    // Finish the wind-up backwards or let the feet land before switching.
    // Cancelling an airborne gesture would teleport the knight.
    job.landing=true;
    job.to=job.index<17?0:59;
    job.period=Math.min(job.period,360/Math.max(1,Math.abs(job.to-job.index)));
    job.start=undefined;
  }
  function syncCoach(){
    const visible=enabled()&&!main.hidden&&!rail.hidden;
    const current=visible?rail.querySelector((empty.hidden?'#railTitle':'#railEmpty')+' .coachMascot'):null;
    const previous=pose;
    pose=rail.dataset.pose;
    if(current===portrait&&pose===previous)return;
    const paused=pose==='paused';
    if(!current||current!==portrait){
      cancelGesture();
      portrait=current;
      rail.toggleAttribute('data-asleep',paused);
      if(!portrait||paused)return;
    }else if(job?.action==='nap'){
      // Reversing mid-gesture reuses the current drawing and decoder. A board
      // refresh during wake-up must not restart it or jump to the idle pose.
      if(paused!==(previous==='paused')){
        job.to=paused?asleepFrame:job.index<asleepFrame?0:59;
        job.start=undefined;
        job.cue=null;
      }
      return;
    }else if(job?.landing&&pose!=='scan'){
      job.cue=null;
      return;
    }else if(paused&&job?.start!==undefined){
      land();
      return;
    }
    cancelGesture();
    if(paused!==rail.hasAttribute('data-asleep')){gesture('nap');return;}
    if(pose==='idle')scheduleIdle(850);
    if(pose==='scan')gesture('study');
  }
  function coach(value){
    if(rail.dataset.pose===value)return;
    rail.dataset.pose=value;
    syncCoach();
  }
  function advise(){
    syncCoach();
    if(pose==='match'&&empty.hidden)gesture('hop');
  }
  function cancelLock(){
    if(!job)return;
    job.salute=null;
    if(job.action!=='salute'||job.landing)return;
    if(job.start!==undefined)land();
    else{
      cancelGesture();
      if(pose==='idle')scheduleIdle(5700);
    }
  }
  function locked(notify){
    syncCoach();
    // Finish idle gestures quickly without cutting an airborne jump in half.
    // A recognition change always takes priority over a celebration.
    if(job&&['march','cheer','hop'].includes(job.action)&&['idle','match'].includes(pose)){
      if(job.start===undefined)cancelGesture();
      else{job.salute=notify;land();return;}
    }
    if(!portrait||!['idle','match'].includes(pose)||job){notify?.();return;}
    clearTimeout(idleTimer);
    gesture('salute',{notify});
  }
  function recognition(wasLive,isLive){
    // A native status notification alone is not a request from the player.
    const request=intent;
    intent=null;
    if(!request||request.next!==isLive||wasLive===isLive||performance.now()>request.until||
      document.hidden||main.hidden||rail.hidden)return;
    const cue=isLive?'wake':'nap';
    if(!enabled()){Sounds.play(cue);return;}
    // The acknowledgement renders the resulting timeline synchronously.
    // Bind sound to that gesture only, never a later tab visit or redraw.
    queueMicrotask(()=>{
      if((pose==='paused')!==isLive&&(job?.action==='nap'||job?.landing))job.cue=cue;
    });
  }
  function init(read,save){
    const start=document.getElementById('start');
    start.addEventListener('click',()=>{
      intent={next:start.dataset.glyph==='play',until:performance.now()+3000};
    });
    for(const group of document.querySelectorAll('#gameGoals,#appearanceModes,#goals'))segmentMotion(group);
    document.getElementById('railTitle').prepend(rail.querySelector('.coachMascot').cloneNode(true));
    const dream=document.createElement('span');
    dream.className='coachDream';
    dream.innerHTML='<i>z</i><i>z</i><i>Z</i>';
    empty.querySelector('.coachMascot').append(dream);
    const visibility=new MutationObserver(syncCoach);
    for(const el of [main,rail,empty])visibility.observe(el,{attributeFilter:['hidden']});
    const toggle=document.getElementById('motion');
    toggle.checked=read('motion')!=='off';
    function sync(){
      root.dataset.motion=toggle.checked&&!reduced.matches?'on':'off';
      root.toggleAttribute('data-background',document.hidden);
      if(!enabled())for(const a of running)a.cancel();
      syncCoach();
      document.getElementById('motionHint').textContent=reduced.matches?
        '系统已开启减少动态效果，当前使用静态界面':'柯基教练的动作、切页和操作反馈';
    }
    toggle.onchange=()=>{save('motion',toggle.checked?'on':'off');sync();};
    reduced.addEventListener('change',sync);
    document.addEventListener('visibilitychange',sync);
    sync();
  }
  return {init,enter,pulse,navigate,reward,sparkle,point,coach,advise,locked,cancelLock,recognition};
})();
