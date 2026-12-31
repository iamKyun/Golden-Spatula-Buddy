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
  function reward(action,id){
    if(!enabled())return;
    const buttons=document.querySelectorAll('button[data-do="'+action+'"]');
    for(const button of buttons){
      if(button.dataset.id!==id||!button.getClientRects().length)continue;
      const icon=button.querySelector('svg');
      play(icon,'reward',[{scale:'.6',rotate:'-28deg'},{scale:'1.32',rotate:'9deg',offset:.46},{scale:'1',rotate:'0deg'}],415);
      play(button,'ring',[{boxShadow:'0 0 0 0 #83d7ff7a'},{boxShadow:'0 0 0 8px #83d7ff00'}],465);
    }
  }
  function greet(){
    const bot=document.querySelector('.coachBot');
    const bounce=play(bot.querySelector('.botHead'),'hello',[
      {transform:'none'},{transform:'translateY(3px) rotate(-6deg)',offset:.16},
      {transform:'translateY(-8px) rotate(8deg)',offset:.47},
      {transform:'translateY(1px) rotate(-2deg)',offset:.82},{transform:'none'}
    ],610,{easing:'cubic-bezier(.3,.05,.25,1)'});
    if(!bounce)return;
    bot.classList.add('greeting');
    const reset=()=>{
      if(![...running].some(a=>a.id==='hello'&&a.playState==='running'))bot.classList.remove('greeting');
    };
    bounce.addEventListener('finish',reset);
    bounce.addEventListener('cancel',reset);
    const offsets=[[-19,-24],[12,-22],[21,7]];
    bot.querySelectorAll('.botSparks i').forEach((el,i)=>{
      const [x,y]=offsets[i];
      play(el,'spark',[
        {opacity:0,scale:'.15',translate:'0 0',rotate:'-30deg'},
        {opacity:1,scale:'1.12',offset:.36},
        {opacity:0,scale:'.52',translate:x+'px '+y+'px',rotate:'56deg'}
      ],540,{delay:70+65*i});
    });
  }
  function init(read,save){
    const toggle=document.getElementById('motion');
    toggle.checked=read('motion')!=='off';
    function sync(){
      root.dataset.motion=toggle.checked&&!reduced.matches?'on':'off';
      root.toggleAttribute('data-background',document.hidden);
      if(!enabled())for(const a of running)a.cancel();
      document.getElementById('motionHint').textContent=reduced.matches?
        '系统已开启减少动态效果，当前使用静态界面':'教练表情、切页和操作反馈';
    }
    toggle.onchange=()=>{save('motion',toggle.checked?'on':'off');sync();};
    reduced.addEventListener('change',sync);
    document.addEventListener('visibilitychange',sync);
    document.querySelector('.coachBot').addEventListener('click',greet);
    sync();
  }
  return {init,enter,pulse,navigate,reward};
})();
