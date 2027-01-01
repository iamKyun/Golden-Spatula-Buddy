'use strict';
// One opportunity per match, with independent observations. No board, prompt,
// request ID, player name, raw OCR or local strategy is retained in the recap.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const Rules=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const integer=(n,a,b)=>Number.isInteger(n)&&n>=a&&n<=b;
  const modes={safe:'保前四',balance:'均衡',win:'冲第一'};
  const actions={hold:'先留钱',roll:'先搜牌',level:'先升级'};
  let seed=0;

  function candidate({b,r,play,quest,swap},db){
    const {economy:e}=b,compare=play.tempo.compare;
    const fill=compare?.fill,tier=fill?.tier,up=compare?.options.find(o=>o.key==='level');
    if(!up||!tier||quest||swap||r.offer||play.transfer||play.sell||b.combat||b.draft||b.rolling||
      b.choices?.some(Boolean)||b.shopComplete===false||e.levelHeld||b.funds?.checking||
      !integer(e.gold,0,999)||!integer(e.level,1,9)||!integer(up.cost,1,e.gold)||
      fill.level!==e.level+1||up.id!==fill.id||!integer(fill.slot,0,8)||
      !integer(fill.star,1,3)||!Object.hasOwn(modes,b.goal)||!Object.hasOwn(actions,compare.chosen)||
      play.immediate!==play.tempo.action&&play.immediate!==play.tempo.focus)return;
    const hero=db.heroes.find(h=>h.id===fill.id);
    if(!hero?.traits?.includes(tier.name)||!Rules.traitWeight(db,tier.name,fill.star)||
      !db.traits.some(t=>t.name===tier.name&&Rules.tiers(t.numList).includes(tier.count)))return;
    const bench=b.pieces.find(p=>p[1]===fill.slot);
    if(!bench||bench[0]!==fill.id||E.verifiedStar(bench,b)!==fill.star)return;
    const roll=compare.options.find(o=>o.key==='roll');
    const entry={version:1,round:b.round,goal:b.goal,kind:compare.chosen,gold:e.gold,level:e.level,
      cost:up.cost,canLevel:up.now,id:fill.id,hero:hero.name,slot:fill.slot+1,trait:tier.name,count:tier.count};
    if(roll)Object.assign(entry,{rollId:roll.id,keep:roll.left,max:roll.max});
    if(integer(e.timer,0,90))entry.seconds=e.timer;
    return entry;
  }

  function tracker(){
    let current,scope,finished=false,score=-1,pending,opened;
    function close(){pending=null;finished=true;}
    function observe(plan,db,scopeKey,frame){
      const {b}=plan,{economy:e}=b;
      pending=null;
      if(!/^[1-9]-[1-7]$/.test(b.round)||b.draft||b.rolling||b.choices?.some(Boolean)||
          !Number.isSafeInteger(frame.serial)||!Number.isFinite(frame.at))return;
      if(current&&!finished){
        if(current.round!==b.round||scope!==scopeKey)close();
        else if(frame.at>opened){
          if(!e.levelHeld&&integer(e.level,current.level,10)){
            if(e.level>=current.level+1)current.upgraded=true;
            if(b.combat){
              current.finalLevel=e.level;
              close();
            }else{
              // A bench copy, a previous trait bar or a level forecast is
              // insufficient. Only a new field reading can confirm deployment.
              const field=b.pieces.filter(p=>p[1]==null);
              const deployed=field.some(p=>p[0]===current.id&&E.verifiedStar(p,b));
              if(deployed)current.deployed=true;
              if(deployed&&frame.traits?.[current.trait]>=current.count)current.activated=true;
              else if(deployed&&field.length===e.level&&field.every(p=>E.verifiedStar(p,b))&&
                  frame.traits?.[current.trait]==null){
                const best=new Map();
                for(const [id,,star] of field)best.set(id,Math.max(best.get(id)||0,star));
                let count=0;
                for(const [id,star] of best)if(db.heroes.find(h=>h.id===id)?.traits.includes(current.trait))
                  count+=Rules.traitWeight(db,current.trait,star);
                if(count>=current.count)current.estimated=true;
              }
            }
          }
        }
      }
      const entry=candidate(plan,db);
      if(!entry)return;
      const priority=Number(entry.canLevel)*20+entry.count+Number(entry.kind==='level')*2;
      if(priority>score){
        current=entry;score=priority;scope=scopeKey;finished=false;opened=frame.at;
      }
      if(!finished&&current.round===entry.round&&scope===scopeKey&&current.id===entry.id&&
        current.level===entry.level&&current.slot===entry.slot&&current.trait===entry.trait&&
        current.gold===entry.gold&&current.cost===entry.cost&&current.kind===entry.kind&&
        current.rollId===entry.rollId&&current.keep===entry.keep&&!current.shown){
        pending={serial:frame.serial,at:frame.at,seconds:entry.seconds,token:++seed};
      }
    }
    function shown(msg,at){
      if(!pending||!msg||!Number.isFinite(at)||at<pending.at||msg.token!==pending.token||
        msg.serial!==pending.serial||msg.round!==current.round)return false;
      if(msg.kind==='level'){
        if(!current.canLevel||msg.id!==current.id||msg.level!==current.level+1||msg.cost!==current.cost)return false;
      }else if(msg.kind==='roll'){
        if(!current.rollId||msg.id!==current.rollId||!integer(msg.keep,current.keep,current.gold-2)||
          (current.gold-msg.keep)%2!==0)return false;
        current.shownKeep=msg.keep;
      }else if(msg.kind!=='hold')return false;
      current.shown=msg.kind;
      if(pending.seconds!=null)current.shownSeconds=Math.max(0,pending.seconds-Math.floor((at-pending.at)/1000));
      pending=null;
      return true;
    }
    return {observe,shown,token:()=>pending?.token,snapshot:()=>current&&{...current},
      interrupt:()=>{pending=null;},clear:()=>{pending=null;current=undefined;scope=null;score=-1;finished=false;}};
  }

  function describe(d){
    if(d?.version!==1||!Object.hasOwn(actions,d.kind)||!Object.hasOwn(modes,d.goal))return;
    const stage=d.count+' '+d.trait,level=d.level+1;
    const offer=d.gold+' 金，升 '+level+' 需 '+d.cost+' 金。备战席第 '+d.slot+' 格有'+d.hero+'，补上能开 '+stage+'。';
    const display=Object.hasOwn(actions,d.shown)?'置顶已显示「'+actions[d.shown]+'」'+
      (d.shown==='roll'&&integer(d.shownKeep,0,999)?'，'+d.shownKeep+' 金停':'')+
      (integer(d.shownSeconds,0,90)?'，当时约剩 '+d.shownSeconds+' 秒':''):'置顶显示情况未知';
    const facts=[];
    if(d.finalLevel)facts.push('开战时 '+d.finalLevel+' 级');
    else if(d.upgraded)facts.push('已读到升 '+level);
    if(d.deployed)facts.push('见到'+d.hero+'上场');
    if(d.activated)facts.push('已读到 '+stage);
    else if(d.estimated)facts.push('按站位估算可开 '+stage);
    else if(d.deployed)facts.push('羁绊未核实');
    else if(d.upgraded)facts.push('上场情况未知');
    const lesson=d.finalLevel===d.level&&d.canLevel&&!d.deployed?
      '下次 D 之前，先看升一级能开哪档羁绊。':'';
    return {title:d.round+' · '+modes[d.goal],offer,
      display:'本机建议'+actions[d.kind]+' · '+display,
      result:(facts.length?facts.join('，'):'后续棋盘未知')+'。'+lesson};
  }
  const api={candidate,tracker,describe};
  if(typeof module==='object')module.exports=api;else root.DecisionReview=api;
})(globalThis);
