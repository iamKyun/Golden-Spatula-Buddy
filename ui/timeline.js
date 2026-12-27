'use strict';
// The same DOM is reused when the rail is pinned. No transcript is saved or sent back to the model.
const Timeline=(()=>{
  const byId=id=>document.getElementById(id);
  const log=byId('railLog'),latest=byId('railLatest'),empty=byId('railEmpty');
  const progress=byId('railProgress'),activity=byId('railActivity'),badge=byId('railState');
  const vitals=byId('railVitals'),meter=byId('callCount'),steps=[...progress.querySelectorAll('li')];
  let current=null,signature='',previous=null,follow=true,kind='',lastLiveRound='';
  function node(tag,cls,text){
    const el=document.createElement(tag);
    el.className=cls;
    if(text!=null)el.textContent=text;
    return el;
  }
  // Anchor only a visible history entry. The live / auto-follow path never
  // measures the list. Group synchronous tool events into one adjustment.
  let anchor=null,scrollFrame=0,peekPending=false;
  // Render the detached digest from the same validated message as the full rail.
  function syncPeek(){
    if(peekPending||!document.body.classList.contains('dockFold'))return;
    peekPending=true;
    queueMicrotask(()=>{
      peekPending=false;
      const active=current?.classList.contains('isCurrent')&&current;
      const state=badge.textContent;
      const action=active&&(active.querySelector('.ai strong')?.textContent||
        active.querySelector('.local strong')?.textContent||
        [...active.querySelectorAll('.shopTarget>span')].map(el=>el.textContent).join('、'));
      byId('peekStatus').textContent=[active&&previous?.round,state].filter(Boolean).join(' · ');
      byId('peekAction').textContent=action||(!empty.hidden?byId('emptyTitle').textContent:
        !progress.hidden&&activity.textContent||'等待下一次读盘');
    });
  }
  function followEnd(){
    syncPeek();
    if(!follow||scrollFrame||log.hidden||document.body.classList.contains('dockFold'))return;
    scrollFrame=requestAnimationFrame(()=>{
      scrollFrame=0;
      if(follow&&!log.hidden)jump();
    });
  }
  function preserveHistory(){
    if(follow||anchor||!log.clientHeight)return;
    const bounds=log.getBoundingClientRect();
    for(const row of log.children){
      if(row===current&&row.classList.contains('isCurrent'))continue;
      const {top,bottom}=row.getBoundingClientRect();
      if(top>=bounds.bottom)break;
      if(bottom<=bounds.top)continue;
      anchor=row;
      requestAnimationFrame(()=>{
        if(anchor!==row)return;
        anchor=null;
        if(!follow&&row.isConnected&&log.clientHeight){
          log.scrollTop+=row.getBoundingClientRect().top-top;
        }
      });
      break;
    }
  }
  function jump(){
    anchor=null;
    log.scrollTop=log.scrollHeight;
    latest.hidden=true;
    follow=true;
  }
  latest.onclick=jump;
  // Expanding a past entry is a reading action even without a wheel event.
  log.addEventListener('click',ev=>{
    const stamp=ev.target.closest('.roundStamp');
    if(!stamp)return;
    const opening=!stamp.parentElement.open;
    if(opening)follow=false;
    requestAnimationFrame(()=>{
      if(!opening&&log.scrollHeight-log.scrollTop-log.clientHeight<24)follow=true;
      latest.hidden=follow||log.scrollHeight<=log.clientHeight;
    });
  });
  log.addEventListener('scroll',()=>{
    if(anchor||!log.clientHeight||document.body.classList.contains('dockFold'))return;
    follow=log.scrollHeight-log.scrollTop-log.clientHeight<24;
    if(follow)latest.hidden=true;
  });
  byId('coachRail').addEventListener('mousedown',ev=>{
    if(ev.button===0&&document.body.classList.contains('docked')&&ev.target.closest('.railHead,#dockPeek')&&!ev.target.closest('button')){
      ev.preventDefault();send('drag');
    }
  });
  function clear(resetSession=false){
    if(resetSession)lastLiveRound='';
    anchor=null;current=null;signature='';previous=null;kind='';
    log.replaceChildren();log.hidden=true;
    latest.hidden=true;follow=true;progress.hidden=true;empty.hidden=false;
    meter.hidden=true;vitals.hidden=true;
    syncPeek();
  }
  function newGame(frame){
    const prior=Number(lastLiveRound.split('-')[0]);
    return prior>=2 && /^1-\d+$/.test(frame.round||'') ||
      prior>=4 && frame.round==='2-1' && frame.economy?.level!=null && frame.economy.level<=4;
  }
  function status(label,mode=''){
    badge.textContent=label;
    badge.dataset.mode=mode;
    syncPeek();
  }
  function showStep(done,text){
    if(activity.textContent!==text)preserveHistory();
    progress.hidden=false;
    progress.querySelector('ol').hidden=done<0;
    steps.forEach((el,i)=>{
      el.classList.toggle('done',i<done);
      el.classList.toggle('next',i===done);
      if(i===done)el.setAttribute('aria-current','step');else el.removeAttribute('aria-current');
    });
    activity.textContent=text;
    followEnd();
  }
  function usage(config,calls,info){
    meter.hidden=!config.enabled||!log.childElementCount||kind!=='live';
    const label=calls+' 次';
    if(meter.textContent!==label)meter.textContent=label;
    const tip='本局模型请求次数 · '+label+(info?'\n'+info:'');
    if(meter.dataset.tip!==tip)meter.dataset.tip=tip;
  }
  function idle(mode,enabled){
    Actions.set(byId('dockStart'),live?'pause':'play',live?'暂停识别':'开始识别');
    progress.hidden=true;
    const paused=mode==='paused',hold=mode==='hold';
    vitals.hidden=true;
    const showPast=kind==='live'&&log.childElementCount&&(paused||hold);
    if(!showPast&&log.childElementCount)clear();
    if(TargetScan.pending){
      status('识别阵容','on');
      if(showPast){archive();showStep(-1,TargetScan.hint);}
      else {
        empty.hidden=false;log.hidden=true;meter.hidden=true;
        byId('emptyTitle').textContent='等待游戏内阵容';
        byId('emptyHint').textContent=TargetScan.hint;
      }
      return;
    }
    if(live&&signal.startsWith('阵容详情 · ')){
      const team=Coach.current()?.b.lock&&Coach.current().r.c;
      const text=team?'已锁定 '+team.name:'返回棋盘后继续分析';
      status('阵容页');
      if(showPast){archive();showStep(-1,text);}
      else{
        empty.hidden=false;log.hidden=true;meter.hidden=true;
        byId('emptyTitle').textContent=team?'已锁定本局阵容':'正在查看阵容';
        byId('emptyHint').textContent=team?team.name:text;
      }
      return;
    }
    if(showPast){
      status(paused?'已暂停':'画面中断');
      archive();
      if(!enabled)meter.hidden=true;
      showStep(-1,paused?'识别已暂停，以下为本局记录。':'等待棋盘恢复，以下为上次读盘记录。');
      return;
    }
    empty.hidden=false;log.hidden=true;meter.hidden=true;
    if(mismatch){
      status('赛季不符');
      byId('emptyTitle').textContent='已暂停分析';
      byId('emptyHint').textContent='等待 S'+db.set+' 对局';
      return;
    }
    status(live?'识别中':paused?'已暂停':enabled?'待机':'未启用',live?'on':'');
    byId('emptyTitle').textContent=live?'等待备战棋盘':'等待对局';
    byId('emptyHint').textContent=live?'请展开左侧羁绊栏':enabled?'读盘后自动分析':'当前仅提供本地建议';
  }
  function append(type,title,body='',hint=''){
    if(!current)return;
    const key=[type,title,body].join('\n');
    if([...current.querySelectorAll('.railMessage')].some(el=>el._key===key))return;
    preserveHistory();
    const message=node('div','railMessage '+type);
    message._key=key;
    const meta=node('div','messageMeta');
    const iconName={local:'scan',compare:'grid',purchase:'coins',ai:'spark'}[type];
    const symbol=node('span','messageSymbol');
    symbol.innerHTML=icon(iconName);
    const caption={local:'本地读盘',compare:'阵容对比',purchase:'预算试算',ai:'本回合建议'}[type];
    meta.append(symbol,node('span','',caption));
    if(hint)meta.append(node('small','',hint));
    message.append(meta,node('strong','',title));
    if(body)message.append(node('p','',body));
    if(type==='ai'){
      // Match the Rust-validated action title only. The free-form explanation never selects a card.
      const target=previous.shop.map(id=>heroes[id]).find(h=>h&&title==='拿下'+h.name+' · '+h.price+' 金');
      if(target){
        const portrait=node('button','actionPortrait');
        portrait.dataset.do='hero';
        portrait.dataset.id=target.id;
        portrait.setAttribute('aria-label',target.name+' · 查看出装');
        portrait.innerHTML=image('h',target.id);
        message.prepend(portrait);
        const gold=previous.economy.gold,remaining=gold-target.price;
        if(Number.isInteger(gold)&&remaining>=0){
          const interest=n=>Math.min(5,Math.floor(n/10));
          const spend=node('div','spendSummary');
          const before=interest(gold),after=interest(remaining);
          const balance=node('span','','买后 '+gold+' → '+remaining+' 金');
          const income=node('span',before>after?'lostInterest':'',before===after?'利息不变':'利息 '+before+' → '+after+' 金');
          balance.insertAdjacentHTML('afterbegin',icon('coins'));
          income.insertAdjacentHTML('afterbegin',icon('chart'));
          spend.append(balance,income);
          spend.title='按常规利息估算，特殊模式或强化可能改变结果';
          message.append(spend);
          const detail=current.querySelector('.local .shopTargets + p');
          if(detail)detail.hidden=true;
          for(const candidate of current.querySelectorAll('.shopTarget')){
            if(candidate.dataset.unit===target.id)candidate.classList.add('recommended');
          }
        }
      }
      const step=current.querySelector('.railTask.tracked small');
      if(step)step.hidden=body.includes(step.textContent);
      current.querySelector('.ai')?.remove();
      current.append(message);
    }else{
      current.querySelector('.railEvidence').append(message);
    }
    if(!follow)latest.hidden=false;
    followEnd();
    return message;
  }
  function archive(){
    if(!current||!current.classList.contains('isCurrent'))return;
    preserveHistory();
    current.classList.remove('isCurrent');
    const summary=current.querySelector('.roundStamp');
    const takeaway=current.querySelector('.ai strong')?.textContent||current.querySelector('.compare strong,.local strong')?.textContent;
    let note=current.dataset.note;
    if(!takeaway&&note==='金币变化'&&previous?.economy.gold!=null){
      note='剩余 '+previous.economy.gold+' 金';
    }else if(!takeaway&&(note==='备战'||note==='商店变化')){
      const offers=[...current.querySelectorAll('.shopTarget>span')].map(el=>el.textContent);
      if(offers.length)note='来牌 · '+offers.join('、');
    }
    summary.querySelector('span').textContent=takeaway||note;
    current.open=false;
    followEnd();
  }
  function readings(b){
    const e=b.economy;
    vitals.hidden=false;
    byId('railRound').textContent=b.round||'–';
    byId('railLevel').textContent=e.level==null?'–':e.level+' 级';
    byId('railGold').textContent=e.gold==null?'–':e.gold+' 金';
    byId('railHp').textContent=e.hp==null?'–':e.hp+' 血';
    byId('railHp').parentElement.classList.toggle('lowHp',e.hp!=null&&e.hp<=35);
  }
  function change(b,prev){
    if(!prev||prev.round!==b.round)return '备战';
    const differs=k=>b[k].join()!==prev[k].join();
    if(differs('choices')||differs('augments'))return '强化变化';
    if(differs('confirmed'))return '解锁变化';
    for(const [id,row] of Object.entries(b.readings)){
      const before=prev.readings[id];
      if(row.done&&!before?.done)return row.source==='panel'?'任务解锁':'来牌记录';
      if(!row.done&&!row.stale&&(row.current!==before?.current||row.total!==before?.total))return row.current===row.total?'等待结算':'解锁进度';
    }
    if(differs('units'))return '持有变化';
    if(differs('shop'))return '商店变化';
    if(prev.economy.level!==b.economy.level)return '等级变化';
    if(differs('items'))return '装备变化';
    if(prev.lock!==b.lock)return '目标变化';
    if(prev.economy.gold!==b.economy.gold)return '金币变化';
    return '局势更新';
  }
  function observe(plan,mode){
    const {b,r,primary,item,picks}=plan;
    Actions.set(byId('dockStart'),live?'pause':'play',live?'暂停识别':'开始识别');
    if(mode!==kind)clear();
    readings(b);
    const replay=mode==='replay';
    const key=replay?JSON.stringify([b.round,b.combat,b.traits,b.units,b.pieces.map(p=>[p[0],p[1],p[2]]),b.choices]):plan.signature+JSON.stringify(b.events||[]);
    if(key===signature&&current){
      if(!current.classList.contains('isCurrent')){
        current.classList.add('isCurrent');current.open=true;followEnd();
      }
      return;
    }
    preserveHistory();
    kind=mode;signature=key;
    empty.hidden=true;log.hidden=false;
    if(previous&&current&&previous.round===b.round&&change(b,previous)==='解锁变化'){
      current.remove();current=null;
    }else archive();
    const round=b.round;
    const note=mode==='live'||replay?change(b,previous):mode==='clipboard'?'剪贴板截图':'单帧识别';
    if(mode==='live'&&b.round)lastLiveRound=b.round;
    const facts=[b.economy.level!=null?b.economy.level+' 级':'',b.economy.gold!=null?b.economy.gold+' 金':'',
      b.economy.hp!=null?b.economy.hp+' 血':''].filter(Boolean);
    const changed=previous&&previous.round===b.round;
    current=node('details','roundGroup isCurrent');
    current.dataset.note=note;
    current.dataset.comp=r.c.compId;
    current.open=true;
    const head=node('summary','roundStamp');
    head.append(node('b','',round||'本轮'),node('span','',note),node('i',''));
    head.title=facts.join(' · ');
    const evidence=node('div','railEvidence');
    const heading=node('div','railCaption',note==='备战'?'本轮分析':note);
    if(note==='备战')heading.classList.add('defaultCaption');
    if(facts.length)heading.append(node('small','pastFacts',facts.join(' · ')));
    evidence.append(heading);
    current.append(head,evidence);
    log.append(current);
    while(log.children.length>20)log.firstElementChild.remove();
    if(replay){
      // Replay controls cover the shop and wallet. Only summarize visible evidence.
      previous=b;
      const traits=Object.entries(b.traits).map(([name,n])=>(n?n+' ':'')+name);
      const known=b.units.map(id=>short(heroes[id]?.name||'')).filter(Boolean);
      const pending=b.pieces.filter(p=>!p[0]).length;
      const pieces=[known.join('、'),pending?pending+' 处位置待核对':''].filter(Boolean);
      append('local',traits.join(' · ')||'回放棋盘',pieces.join(' · '));
      if(picks[0]?.score)append('compare','强化参考 · '+picks[0].name,picks[0].why);
      else if(!b.combat&&r.matched.length>=2)append('compare','阵容参考 · '+r.c.name,'已持有 '+r.matched.length+' 名阵容弈子');
      return;
    }
    const relevant=plan.task?.reading||r.matched.length||r.overlap.length||r.gears.length||r.common.length||b.lock||r.buying.length;
    const targets=r.offer?.targets||[];
    let title=b.draft?'选秀 · '+plan.play.draft.join(' / '):picks.length?primary:r.offer?r.offer.title:relevant?primary:
      b.shop.length?'已识别 '+b.shop.length+' 张商店牌':'已读取棋盘';
    const detail=plan.quest&&!picks.length&&!b.draft&&!r.offer?plan.quest.detail:b.draft?'按阵容缺件排序，先看可立即合成的装备。':picks.length?picks[0].why:!relevant?'等待更多弈子或羁绊信息。':
      r.offer?r.offer.detail:item||plan.operate;
    if(changed&&note==='持有变化'){
      const newly=b.units.filter(id=>!previous.units.includes(id)).map(id=>short(heroes[id]?.name||'')).filter(Boolean);
      if(newly.length)title='新增 '+newly.slice(0,3).join('、');
    }
    const freshEvents=!previous||JSON.stringify(previous.events)!==JSON.stringify(b.events)||previous.round!==b.round;
    previous=b;
    const task=plan.task,tracked=task&&(task.fromPanel||task.reading?.fresh),tour=!tracked&&b.tours?.[0];
    const msg=append('local',title,tracked&&detail===plan.operate?'':detail);
    if(relevant&&!picks.length&&(task||tour)){
      const btn=node('div','railTask');
      btn.dataset.do=plan.outside?'hero':'detail';btn.dataset.id=plan.outside?task.id:r.c.compId;
      const source=tracked?(task.ready?'已解锁':task.reading.stale?'上次读数':'任务栏'):'';
      const heading=plan.quest?plan.quest.line:tour?tour.name:short(heroes[task.id].name)+' · '+(source||task.progress||task.label);
      const body=plan.quest?plan.quest.step:tour?tour.goal:tracked?(task.ready?task.next:task.note):task.next&&!task.next.startsWith('场上已识别')?task.next:
        task.blocked?'同名形态无法同时解锁':detail.startsWith(task.note)?'解锁后留 '+heroes[task.id].price+' 金等刷新':task.note;
      if(tracked&&!targets.length&&title===short(heroes[task.id].name)+' · '+task.label){
        msg.classList.add('taskOnly');
      }
      btn.innerHTML=tracked?image('h',task.id):icon(tour?'spark':'lock');
      btn.classList.toggle('tracked',!!tracked);
      btn.classList.toggle('complete',!!task?.ready);
      const link=node('button','text');
      link.innerHTML=icon('arrow');
      link.setAttribute('aria-label',heading+(plan.outside?' · 查看弈子任务':' · 查看阵容任务'));
      const copy=node('span','');
      copy.append(node('b','',heading));
      if(tracked&&!task.ready){
        const meter=node('progress','');
        meter.max=task.target;meter.value=task.value;
        meter.setAttribute('aria-label',heading+' '+task.progress);
        const bar=node('span','taskMeter');
        bar.append(meter,node('span','',task.progress));copy.append(bar);
      }
      if(!tracked&&!detail.startsWith(body))copy.append(node('small','',body));
      btn.append(copy,link);
      if(tracked)btn.append(node('small','',body));
      msg.append(btn);
    }
    if(targets.length&&!picks.length){
      const row=node('div',targets.length>=3?'shopTargets trio':'shopTargets');
      for(const h of targets){
        const chip=node('span','shopTarget');
        chip.style.setProperty('--price',accent[h.price]);
        chip.dataset.unit=h.heroId;
        chip.innerHTML=heroButton(h.heroId,image('h',h.heroId));
        chip.dataset.do='hero';
        chip.dataset.id=h.heroId;
        const name=short(h.heroName);
        if(name.length>4)row.classList.add('longNames');
        chip.append(node('span','',name),node('b','',h.price+' 金'));
        row.append(chip);
      }
      const label=msg.querySelector('strong');
      if(title===r.offer.title){
        msg.querySelector('.messageMeta span:nth-child(2)').textContent=title;
        label.replaceWith(row);
      }else label.after(row);
    }
    if(mode==='live'&&freshEvents&&b.events?.length){
      const changes=b.events.map(e=>({buy:'买入',sell:'疑似卖出',move:'换位',upgrade:'升至'+e.star+'星'})[e.kind]+' '+short(heroes[e.id]?.name||''));
      msg.append(node('small','trackNote',changes.join(' · ')));
    }
    if(relevant&&!picks.length&&!b.draft){
      const next=plan.play.change||plan.play.sell||plan.play.equip||plan.play.preference;
      if(next)msg.append(node('small','trackNote',next));
      const route=node('details','turnPlan');
      const line=node('summary','');
      line.append(node('b','','下轮'),node('span','',plan.route.next));
      route.append(line,node('p','','再下一轮 · '+plan.route.later));
      if(r.contested.length)route.append(node('p','',plan.competition));
      msg.append(route);
      if(plan.swap&&mode==='live'){
        const row=node('div','swapNote');
        row.append(node('strong','','考虑转 '+plan.swap.name),node('span','',plan.swap.reason));
        msg.append(row);
      }
    }
    showStep(1,'已读到棋盘');
  }
  function stale(label='商店刷新'){
    archive();
    progress.hidden=true;
    status(label);
  }
  function local(label,text){
    status(label);
    if(!current)return;
    progress.hidden=true;
    if(text){showStep(-1,text);}
  }
  function waiting(){
    status('等待分析');
    if(current)showStep(1,'已读到新局势，等待分析');
  }
  function begin(){
    status('分析中','on');
    if(current)showStep(1,'正在核对阵容与经济…');
  }
  function update(event){
    if(!current)return;
    const d=event.details;
    if(event.stage==='compared'){
      const pinned=previous?.lock&&Lineup.find(previous.lock);
      const comp=pinned||db.comps.find(c=>c.name===d.name);
      const traits=Object.entries(previous.traits).filter(([name,n])=>n>0&&comp?.traits.some(t=>t.name===name)).sort((a,b)=>b[1]-a[1]).slice(0,2).map(([name,n])=>n+' '+name);
      const evidence=[...traits,d.matched?'已持有 '+d.matched+' 名':'',d.contested?d.contested+' 家同行':''].filter(Boolean);
      const caption=pinned?'已锁定 '+pinned.name:d.count&&d.name?'优先考虑 '+d.name:'暂无合适的阵容';
      const same=!pinned||pinned.name===d.name;
      const message=append('compare',caption,same?evidence.join(' · '):'',same&&d.facts?d.facts+' 条参考资料':'');
      if(message&&comp&&d.count){
        current.dataset.comp=comp.compId;
        const title=message.querySelector('strong');
        title.dataset.do='detail';title.dataset.id=comp.compId;title.tabIndex=0;
        title.insertAdjacentHTML('beforeend',icon('arrow'));
        title.setAttribute('aria-label','查看 '+comp.name+' 玩法');
        if(!pinned)Guide.recommend(comp.compId);
      }
      showStep(2,'正在生成并核对行动建议…');
    }else if(event.stage==='purchase'&&d.name){
      append('purchase','买入'+d.name+' 后剩 '+d.left+' 金','花费 '+d.cost+' 金，预计保留 '+d.interest+' 金利息。');
    }
  }
  function finish(text,ms){
    if(!current||(current.querySelector('.ai')&&badge.dataset.mode==='done'))return;
    const [title,...rest]=text.split('\n');
    status('已更新','done');
    showStep(3,'');
    append('ai',title,rest.join('\n'),ms?(ms/1000).toFixed(1)+' 秒':'');
  }
  function failure(reason){
    if(!current)return;
    status('本地建议');
    showStep(-1,reason);
  }
  function resized(){
    followEnd();
  }
  window.addEventListener('resize',resized);
  return {clear,stale,newGame,hasSession:()=>kind==='live'&&!!current,idle,observe,local,waiting,begin,update,finish,failure,usage,resized};
})();
