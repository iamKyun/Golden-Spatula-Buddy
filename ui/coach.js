'use strict';
const Coach=(()=>{
  let config={enabled:false,seconds:12,budget:60},book={entries:[],count:0},ui='',last=null,scout=0,scoutTimer=0,lookupTimer=0;
  let request=0,inflight=0,busy=false,clock=0,scheduled=0,errCount=0,lastSent='',answer='',answerFor='',report='',calls=0,elapsed=0;
  let runInfo='',cancelled=0;
  let chosenHero=-1,slot=0,category='基础装备',sample=[],totalLearned=null;
  let custom,lock,inventory,augments,choices,rivals,confirmed;
  const taskLog=Season.tracker(),watch=new Set();
  let dirty=false,events=[],history=[],serial=0;
  const watching=id=>watch.has(id);
  let spoken='',spokenAt=0,seenAugments=[],beforeScout=false;
  function quiet(){
    if(spoken&&native)send('voice');
    spoken='';spokenAt=0;
  }
  function announce(plan){
    if(!native||!$('#speakTips').checked||!onBoard()||plan.b.combat||plan.b.rolling)return;
    const {play,b,swap,picks,r}=plan;
    const urgent=picks.length||b.draft||swap;
    const line=urgent?(swap&&!b.draft?'考虑转 '+swap.name+'。'+swap.reason:play.immediate):
      play.change||play.mission||play.sell||(r.offer?.targets[0]?.isCarry?r.offer.focus:'')||
      (play.money.danger&&play.money.danger<=2?'血量危险，先稳血':'');
    const key=b.round+'|'+line;
    if(!line||spoken===key||Date.now()-spokenAt<(urgent?3500:13000))return;
    spoken=key;spokenAt=Date.now();send('voice',{line});
  }
  function scouted(f){
    if(!state?.board?.match||!live||source!=='live')return;
    cancelPending();clearTimeout(scheduled);quiet();
    dirty=true;beforeScout=true;state.held=true;signal='正在查看对手 · 暂留己方棋盘';
    if($('#autoScout').checked){
      const row=Playbook.scout(db,f,f.round||auto.round);
      const n=row?Playbook.rivalSlot(rivals,row):-1;
      if(n>=0){
        rivals[n]=row;
        signal='侦察 · '+(valid(row.id)?.name||'待核对')+' · 推测';
      }
    }
    render();Timeline.stale('查看对手');
  }
  function toggleWatch(id,button){
    if(!heroes[id])return;
    if(watch.has(id))watch.delete(id);
    else if(watch.size<10)watch.add(id);
    else return toast('最多关注 10 个弈子');
    button.classList.toggle('watching',watch.has(id));
    Actions.set(button,'star',watch.has(id)?'取消本局关注':'本局关注 · 商店标记');
    render(true);
  }
  function updateOverlay(){
    if(!native||!last||!onBoard())return;
    const {b,r,route,task,recruits,picks,swap,play,quest}=last,targets=[],hints=[];
    const heading=quest?.phase==='凑齐羁绊'&&quest.value!=null?'史密奇 · '+quest.count+' 羁绊':
      quest?.line||((b.lock?'已锁定 · ':'推荐 · ')+r.c.name);
    const traitCount=quest&&!quest.ready&&Number.isInteger(quest.value)?Math.min(9,quest.value):null;
    if(b.draft){
      send('targets',{serial,heading,title:r.c.name,round:b.round,step:play.immediate,ai:'',targets});
      return;
    }
    if(b.choices.some(Boolean)||auto.choices?.length){
      const pick=picks[0];
      const step=pick?.score?'第 '+(pick.i+1)+' 项 · '+pick.name:'';
      send('targets',{serial,heading,title:r.c.name,round:b.round,step:play.refresh!=null?play.immediate:step,ai:'',targets});
      return;
    }
    const wanted=new Set(recruits.map(h=>h.heroId));
    function add(id,priority){
      const h=heroes[id];
      const recruit=wanted.has(id)&&(!quest||quest.ready||quest.recruit.includes(id))&&(!b.tasks[id]||b.tasks[id].ready);
      if(h&&!targets.some(t=>t.id===id))targets.push({id,name:label(id),price:h.price,priority,recruit});
    }
    for(const id of watch)add(id,true);
    for(const h of recruits)add(h.heroId,!!E.core(h)||h.role==='解锁'||h.role==='已解锁');
    if($('#fieldMarks').checked&&!b.combat&&!b.rolling){
      for(const m of play.move.bench){
        if(!['上场','可卖','解锁'].includes(m.flag))continue;
        const piece=b.pieces.find(p=>p[1]===m.slot);
        const x=piece?.[3]??261+Math.round(m.slot*58.8);
        const y=piece?.[4]!=null?Math.min(763,piece[4]+109):754;
        hints.push({x,y,label:m.flag,key:m.flag==='上场'});
      }
      const p=(!quest||quest.ready)&&play.layout.positions.find(p=>p.carry);
      if(p){
        const x=500+(p.col-4)*(57+p.row*2)+(p.row%2?-14:14);
        hints.push({x,y:361+65*p.row,label:label(p.id),key:true});
      }
    }
    const step=swap?'考虑 '+swap.name+' · '+swap.reason:task?.fromPanel&&!task.ready?label(task.id)+' · '+(task.next||task.note):
      (r.pressure>=1.5?route.later:b.combat?'下轮 · '+route.next:route.next);
    const [title,why]=answer&&answerFor===last.signature&&realtime()?answer.split('\n'):[];
    const ai=title==='先留钱，不刷新'&&why?'留钱 · '+why.split(/[，。]/)[0]:title||'';
    const watchNames=targets.filter(t=>t.priority).concat(targets.filter(t=>!t.priority)).slice(0,3).map(t=>label(t.id));
    const watchLine=!b.combat&&watchNames.length?'留意 · '+watchNames.join('、'):'';
    const important=swap||task?.fromPanel&&!task.ready||b.combat||b.rolling;
    const action=b.rolling&&watchLine?watchLine:quest&&(!quest.ready||quest.transfer)?quest.step:important?step:play.immediate;
    const taskBuy=quest?.recruit.some(id=>ai.startsWith('拿下'+heroes[id].name+' · '));
    const showAI=!swap&&(quest?.transfer?ai===quest.transfer.step:!quest||quest.ready||taskBuy);
    const transfer=!!quest?.transfer?.remove&&((showAI&&ai)||action)===quest.transfer.step;
    const line=(showAI&&ai)||action;
    const icon=Playbook.overlayFocus(last,line);
    if(!quest&&!b.combat&&!b.rolling&&task?.fromPanel&&!task.ready&&line===step&&!swap)icon.portrait=task.id;
    const objective=traitCount==null?heading:'史密奇 · '+(transfer&&quest.phase==='8 级 → 9 级'?'升九过渡':quest.phase);
    send('targets',{serial,title:r.c.name,heading:objective,traitCount,fromTask:!!quest?.panel,season:db.set,
      ...icon,transfer,watch:watchLine,rolling:b.rolling,round:b.round,step:action,ai:showAI?ai:'',targets,hints});
  }
  function cancelPending(){
    if(!busy||!inflight||cancelled===inflight)return;
    cancelled=inflight;
    invoke({type:'cancelCoach',request:inflight}).catch(()=>{});
  }
  function reset(){
    cancelPending();
    Timeline.clear(true);
    taskLog.clear();
    quiet();beforeScout=false;seenAugments=[];
    watch.clear();dirty=false;history=[];events=[];
    custom={};lock='';inventory=null;augments=[];choices=null;rivals=Array(7).fill(null);confirmed=new Set();
    runInfo='';calls=0;clock=0;errCount=0;answer='';last=null;report='';answerFor='';lastSent='';sample=[];chosenHero=-1;
    clearTimeout(scheduled);clearTimeout(scoutTimer);scout=0;inflight=0;
  }
  reset();
  const pageNames={overview:'运营',board:'棋盘',gear:'装备',hex:'强化',rivals:'同行'};
  const tools={read_state:'读盘',rank_comps:'阵容对比',economy_plan:'经济预算',plan_rounds:'回合规划',lookup_guide:'版本资料',validate_action:'动作校验'};
  const label=id=>short(heroes[id]?.name||'未知');
  const join=a=>a.filter(Boolean).join('、');
  const unitList=ids=>join(ids.map(label));
  const pickName=id=>items[id]?.name||'';
  const valid=id=>Lineup.find(id);
  const glyphs={overview:'chart',board:'board',gear:'gear',hex:'hex',rivals:'people',ref:'link',
    restore:'reset',applyNumbers:'check',manual:'edit',learn:'save',autoGear:'reset',clearGear:'trash',
    take:'check',rate:'refresh',autoHex:'reset',clearHex:'trash',dropHex:'close',pause:'pause',
    saveRival:'save',scout:'timer',scoutPaste:'paste',cancelScout:'close',dropRival:'trash',
    saveConfig:'save',testConfig:'plug',disable:'power',resetConfig:'trash'};
  const categories={'基础装备':'grid','成型装备':'sword','光明武器':'sun','特殊装备':'star','神器装备':'gear','转职纹章':'shield','辅助装备':'cross'};
  const act=(action,text,id='',cls='outline',glyph=glyphs[action],count)=>Actions.button(
    'class="'+cls+'" data-coach="'+action+'" data-id="'+esc(id)+'"',glyph,text,count);
  const tip=t=>'<p class="assistNote">'+esc(t)+'</p>';
  const sourceRow=k=>'<section class="sourceRow"><div><strong>'+esc(k.title)+'</strong><small>'+esc(k.source)+'</small>'+act('ref','查看来源 · '+k.source+(k.date?' · '+k.date:''),k.url,'text')+'</div><p>'+esc(k.body)+'</p></section>';
  const advice=(title,content,page)=>'<div class="adviceRow"><b>'+title+'</b><span>'+esc(content)+'</span>'+act(page,'查看'+pageNames[page],'','text','arrow')+'</div>';
  const itemAction=(action,id,item,name,cls)=>'<button class="'+cls+'" data-coach="'+action+'" data-id="'+esc(id)+'" aria-label="'+esc(name)+'">'+image('i',item)+'</button>';
  function merge(b){
    if(lock&&!valid(lock))lock='';
    const economy={...auto.economy,...custom};
    const pieces=(auto.pieces||[]).map(p=>[p.name||'',p.slot,p.star,p.x,p.y,p.confidence]);
    const choice=choices??auto.choices??[];
    if(choice.some(Boolean)||auto.choices?.length||auto.draft)b.shop=[];
    b.draft=!!auto.draft;
    Object.assign(b,{round:auto.round,events,combat:!!auto.combat,rolling:!!auto.rolling,economy,pieces,lock,goal:Settings.goal,items:(inventory??auto.items??[]).filter(id=>items[id]),augments,choices:choice,rivals,confirmed:[...confirmed],readings:taskLog.get()});
    return Object.assign(b,Season.inspect(db,b));
  }
  function overlay(f,board){
    for(const k of ['units','traits','shop','items','pieces','economy','vision','learned','inferred'])if(board[k]!=null)f[k]=board[k];
    if(auto.choices?.join()!=f.choices.join())choices=null;
  }
  function advance(data){
    if(dirty||serial!==data.serial||data.rolling)lastBoard='';
    serial=data.serial;
    dirty=false;
    const f=data.frame;
    f.rolling=!!data.rolling;
    if(data.source==='live'&&f.match){
      if(beforeScout){beforeScout=false;lastBoard='';}
      if(f.choices?.some(Boolean))seenAugments=f.choices.filter(id=>db.hex[id]);
      if(!f.choices?.length&&seenAugments.length&&f.picked?.length){
        const hits=f.picked.filter(id=>seenAugments.includes(id));
        if(hits.length===1){augments=E.unique([...augments,hits[0]]);seenAugments=[];}
      }
      if(f.round&&f.round!==auto.round)events=[];
      if(f.events?.length)events=f.events.filter(e=>heroes[e.id]).slice(-4);
      if(f.round&&f.economy?.level&&!f.combat&&!f.draft&&!f.choices?.length){
        const {level,hp,gold}=f.economy;
        if(history.at(-1)?.round===f.round)history.pop();
        history=[...history.slice(-2),{round:f.round,level,hp,gold}];
      }
    }else if(data.source!=='live'){history=[];events=[];}
    taskLog.observe(db,data.frame,data.source);
    if(data.source==='clipboard')confirmed.clear();
    if(!data.frame.choices?.length&&auto.choices?.length)choices=null;
  }
  function plan(b,rows){
    if(!rows.length)return null;
    const r={...rows[0]};
    const {level,gold,hp,xp}=b.economy,held=b.units;
    const carry=E.playable(r.c).find(h=>h.isCarry)||E.playable(r.c)[0];
    const chase=E.playable(r.c).filter(h=>h.heroStarNum===3&&h.price<=3);
    const route=E.route(b,r,rows),target=route.target;
    const low=hp!=null&&hp<=35,review=E.transition(db,b,r);
    const quest=Season.smeech(db,b,r.c);
    const recruits=E.recruits(db,b,r,review),swap=quest&&!quest.ready?null:E.reconsider(b,r,rows);
    if(quest){
      if(!quest.ready){
        route.next=quest.met?'等结算，确认史密奇已解锁':level>=9?'核对任务栏与场上羁绊':'保留任务牌，稳血上 9';
        route.later='确认解锁后再换回成型牌';
        route.rolls=0;
      }
      for(const id of quest.recruit){
        const existing=recruits.find(h=>h.heroId===id);
        if(existing){existing.role='解锁';continue;}
        if(!b.units.includes(id))recruits.push({heroId:id,heroName:heroes[id].name,price:heroes[id].price,role:id==='7552'?'已解锁':id==='1563'?'过渡':'解锁'});
      }
      const priority=h=>Number(quest.recruit.includes(h.heroId))*3+Number(h.isCarry===true);
      recruits.sort((a,b)=>priority(b)-priority(a));
    }
    const availableCards=recruits.filter(h=>b.shop.includes(h.heroId));
    r.offer=E.shopOffer(availableCards,gold);
    const floor=gold==null?null:Math.min(low?10:50,Math.floor(gold/10)*10);
    const canSpend=gold==null?null:Math.max(0,gold-floor);
    const roll=canSpend==null?null:Math.floor(canSpend/2);
    const levels=level==null?'':level<target?'先升 '+target+' 级':chase.length?'留利息追 '+names(chase.slice(0,2)):'先补两星主力';
    const contested=r.contested.length,alts=lock?[]:rows.slice(1).filter(k=>!k.contested.length).sort((a,b)=>b.gears.length-a.gears.length||b.score-a.score);
    const picks=E.choose(db,b,r,b.choices);
    const lead=picks[0];
    const play=Playbook.plan(db,b,r,rows,review,route,picks,history,watch,quest);
    if(quest&&!b.draft&&!picks.length){
      play.mission=quest.step;
      if(quest.transfer||!quest.ready||!r.offer)play.immediate=quest.step;
      play.memory=[quest.line,quest.step,quest.detail,play.memory].join('。').slice(0,235);
    }
    play.preference=$('#recordGames').checked?Journal.preference(r.c.compId):'';
    const mission=Season.focus(r.c,b);
    const goals=Season.forComp(r.c,b);
    const outside=!!mission&&!goals.includes(mission);
    if(outside)goals.push(mission);
    const gate=b.tasks[carry.heroId];
    const task=quest?{...b.tasks['7552'],next:quest.step,note:quest.detail}:
      mission&&(!mission.ready||mission.reading?.fresh&&mission.next)?mission:null;
    const tracked=task&&(task.fromPanel||task.reading?.fresh);
    const focus=quest&&(!quest.ready||quest.transfer)?quest.step:r.offer?r.offer.focus:low?'先稳血，补两星前排':
      tracked?label(task.id)+' · '+task.label:gate&&!gate.ready?label(gate.id)+' · '+gate.label:levels||nextStep(r);
    const primary=b.draft?play.immediate:lead&&lead.score>0?'优先选第 '+(lead.i+1)+' 项 · '+lead.name:lead?'暂无明显强化偏好':focus;
    const spare=alts.find(a=>a.matched.length||a.gears.some(e=>e.type!=='part'));
    const economy=gold==null?'金币未知，可在棋盘页补录。':(low?'血量偏低，允许打破利息。':'按常规利息估算，')+'留 '+floor+' 金，可用 '+canSpend+' 金，约够刷新 '+roll+' 次，另留买牌钱。';
    const operate=quest?quest.detail:tracked?(task.ready?task.next:task.note):gate&&!gate.ready?gate.note+'。'+(low?'先补现有前排稳血。':gate.blocked?'考虑换阵。':'等解锁后再搜主力。'):low?'优先把前排和主力升到两星，质量够用就停搜。':level!=null&&level<target?'先用两星棋子过渡，目标 '+target+' 级再集中搜牌。':chase.length?'先补两星，'+(contested?'同行也在追牌，牌少时别硬追三。':'来牌顺再慢搜 '+names(chase.slice(0,2))+'。'):'先补前排质量，主力两星再考虑升人口。';
    const available=review?.need.filter(id=>b.shop.includes(id))||[];
    const step=review?(level+' 人口参考 · '+(available.length?'商店有 '+unitList(available):review.need.length?'还差 '+unitList(review.need.slice(0,4)):'已集齐过渡阵容')+'（'+review.sample+' 个样本）'):'';
    const competition=contested?'可能有 '+contested+' 家同行。'+(spare?'备选 '+spare.c.name+'，可以复用'+(spare.matched.length?names(spare.matched.slice(0,2)):'现有装备')+'。':'观察主力来牌，必要时先保两星。'):rivals.some(Boolean)?'已记录的对手里未发现明显同行。':'还没有记录对手。';
    const craft=r.gears.find(g=>g.type==='craft'), part=r.gears.find(g=>g.type==='part');
    const item=craft?'可合 '+pickName(craft.equipId)+' 给 '+label(craft.heroId):part?'选秀留意 '+pickName(part.need)+'，可合 '+pickName(part.equipId):'';
    const records=hasEvidence(b)?book.entries.filter(k=>k.id===r.c.compId):[];
    // No capture pixels, opponent names, preview vectors, API settings or window metadata.
    const context={
      history:history.filter(h=>h.round!==b.round).slice(-2),events:b.events.filter(e=>e.kind!=='move'),
      round:b.round||'',level,gold,hp,xp,units:b.units,shop:b.shop,traits:b.traits,items:b.items,
      augments:b.augments,choices:b.choices,lock,goal:b.goal,version:db.version,
      smeech:quest?.ids,deployment:quest?.transfer?[quest.transfer.add,quest.transfer.remove]:undefined,
      lineup:r.c.imported?E.playable(r.c).map(h=>h.heroId):undefined,
      // Seeing the same shop card twice confirms future availability. While the
      // card is still visible the shop/units already supply that evidence.
      readings:Object.values(b.readings).filter(row=>
        !(row.source==='seen'&&(b.shop.includes(row.id)||held.includes(row.id)))&&
        goals.some(t=>t.id===row.id||Season.opposite(t.id)===row.id))
        .map(({id,current,total,done,source,stale})=>({id,current,total,done,seen:source==='seen',stale:!!stale})),
      confirmed:b.confirmed,progress:Object.fromEntries(goals.map(t=>[t.id,
        [...new Set([t.label,t.progress,t.next].filter(Boolean))].join(' · ')])),
      candidates:rows.slice(0,5).map(x=>({id:x.c.compId,score:x.score,rivals:Math.round(x.pressure),needs:x.required.length})),
      tactics:play.memory,
      swap:swap?.id||'',buyable:availableCards.map(h=>h.heroId),
      local:join([primary,lead?.why,operate,step,item,swap&&('可考虑 '+swap.name+'，'+swap.reason)]),pieces:b.pieces.filter(p=>p[0]&&held.includes(p[0])&&(!quest||p[5]>=82)).map(p=>[p[0],p[1]!=null,p[2]])
    };
    // Ignore the clock and movement. Invalidate a spend recommendation if the available budget changes.
    const signature=JSON.stringify({...context,hp:hp==null?null:Math.floor(hp/10)});
    return {b,r,rows,route,recruits,swap,play,quest,primary,focus,economy,operate,competition,item,step,records,picks,context,signature,review,task,outside};
  }
  function hasEvidence(b){
    return !!(b.units.length||Object.keys(b.traits).length||b.items.length||b.augments.length||
      Object.keys(b.readings).length||b.lock||b.choices.some(Boolean)||b.shop.length);
  }
  function active(){return !!(last&&hasEvidence(last.b));}
  function matchFrame(){
    const f=state?.board;
    return !!(last&&f?.match&&
      (f.round||f.economy?.level||f.units?.length||f.shop?.length||Object.keys(f.traits||{}).length||f.choices?.some(Boolean)));
  }
  function validFrame(){return matchFrame()&&!state.held;}
  function inGame(){return live&&source==='live'&&matchFrame();}
  function select(id,fromCode=false,quiet=false){
    if(mismatch||(!fromCode&&!inGame())||!valid(id))return;
    TargetScan.cancel();
    if(id!=='imported')Lineup.release();
    lock=id;
    $('#sort').value='fit';
    if(!quiet&&tab!=='live')showTab('live');else render(true);
    if(quiet)Guide.followTarget(id);else Guide.open(id);
    toast('本局阵容 · '+valid(id).name);
  }
  function onBoard(){return !TargetScan.pending&&!dirty&&live&&source==='live'&&validFrame();}
  function realtime(){
    return onBoard()&&!last.b.combat&&!last.b.rolling&&!last.b.draft&&
      (!auto.choices?.length||last.b.choices.some(Boolean))&&Date.now()-state.time<=6500;
  }
  function accept(id){
    return busy&&inflight===id&&cancelled!==id&&lastSent===last?.signature&&config.enabled&&realtime();
  }
  function update(b,rows){
    last=plan(b,rows);
    updateOverlay();
    if(!onBoard()||b.combat||b.draft||lastSent!==last?.signature)cancelPending();
    if(!last){Timeline.idle('',config.enabled);return;}
    if(dialog.open&&$('#coachHome')){
      const keep=$('.sources')?.open;
      $('#coachHome').innerHTML=overview();
      if(keep&&$('.sources'))$('.sources').open=true;
    }
    const preview=['clipboard','once','replay'].includes(source)&&validFrame();
    if(!onBoard()&&!preview){
      quiet();
      clearTimeout(scheduled);
      if(dirty&&live&&state&&!state.held){Timeline.stale();return;}
      const interrupted=live&&source==='live'&&(!state||state.held||TargetScan.pending);
      if(!interrupted&&source!=='paused'){answer='';answerFor='';if(!busy)lastSent='';}
      Timeline.idle(interrupted?'hold':source,config.enabled);
      return;
    }
    if(onBoard()&&(b.combat||b.rolling)){
      quiet();clearTimeout(scheduled);cancelPending();Timeline.stale(b.combat?'战斗中':'商店刷新');return;
    }
    if(onBoard()){Journal.observe(last);announce(last);}
    Timeline.observe(last,source);
    if(b.draft){Timeline.local('选秀参考','根据现有装备和目标阵容推算');return;}
    if(source==='replay'){Timeline.local(b.combat?'回放 · 战斗中':'回放预览','');return;}
    if(preview){Timeline.local('本地预览','截图仅在本地分析');return;}
    autoAsk();
  }
  function mini(hud){
    if(!last||!validFrame())return;
    const {b,primary}=last;
    const e=b.economy;
    if(e.gold!=null||e.level!=null||b.round)hud.label=[source==='paused'?'暂停':'',b.round,e.level!=null&&e.level+'级',e.gold!=null&&e.gold+'金',e.hp!=null&&e.hp+'血'].filter(Boolean).join(' · ');
    if(answerFor===last.signature&&answer&&realtime())hud.notes[0]='AI · '+answer.split('\n')[0];
    else if(active())hud.notes[0]=last.task?.fromPanel&&!last.picks.length&&primary===last.focus&&!last.r.buying.length?label(last.task.id)+' · '+last.task.note:primary;
  }
  function invoke(payload){
    if(!native)return Promise.reject(Error('请用 Windows 版金铲铲搭子'));
    return native.core.invoke('dispatch',{msg:payload});
  }
  function autoAsk(){
    clearTimeout(scheduled);
    if(!onBoard()||last.b.combat||last.b.rolling||last.b.draft)return;
    Timeline.usage(config,calls,runInfo);
    if(!config.enabled){Timeline.local('本地建议','实时 AI 未开启');return;}
    if(busy)return;
    if(lastSent===last.signature&&answerFor===last.signature&&answer){Timeline.finish(answer,elapsed);return;}
    if(!realtime()){Timeline.local('等待更新','等待下一帧棋盘');return;}
    if(calls>=config.budget){Timeline.local('本地建议','已达本局请求上限');return;}
    if(errCount>=3){Timeline.failure('连续失败，已暂停。重新保存 AI 设置可恢复。');return;}
    const wait=Math.max(0,clock+config.seconds*1000-Date.now());
    if(wait>0){
      if(report)Timeline.failure(report);else Timeline.waiting();
      scheduled=setTimeout(autoAsk,wait+50);return;
    }
    const remaining=config.budget-calls;
    busy=true;calls++;inflight=++request;lastSent=last.signature;clock=Date.now();report='';
    Timeline.begin();Timeline.usage(config,calls,'');
    const id=inflight;
    invoke({type:'ask',context:last.context,request:id,auto:true,remaining}).catch(error=>{
      busy=false;
      if(inflight===id){calls=Math.max(0,calls-1);report=String(error);lastSent='';}
      autoAsk();
    });
  }
  function overview(){
    const {b,r,primary,operate,economy,item,step,competition,records,picks}=last;
    const n=b.pieces.filter(p=>!p[0]).length;
    if(!active())return tip('读盘后显示运营建议。');
    return '<section class="decision"><div class="cRow"><span class="coachLabel" data-do="detail" tabindex="0" data-id="'+r.c.compId+'">'+(lock?'已锁定':'本地匹配')+'　'+esc(r.c.name)+icon('arrow')+'</span>'+act('lock',lock?'取消锁定':'锁定阵容',r.c.compId,'text',lock?'unlock':'lock')+'</div><h2>'+esc(primary)+'</h2><p>'+esc(operate)+'</p></section>'+
      (picks.length?advice('强化',picks[0].name+' · '+picks[0].why,'hex'):'')+
      '<div class="advice">'+[['经济',economy,'board'],['过渡',step,'board'],['出装',item,'gear'],['同行',competition,'rivals'],['核对',n?n+' 个弈子外观待确认':'','board']].filter(x=>x[1]).map(([k,t,page])=>advice(k,t,page)).join('')+'</div>'+
      (records.length?'<details class="sources"><summary>查看本阵容的资料依据 · '+records.length+' 条</summary>'+records.map(sourceRow).join('')+'</details>':'');
  }
  function home(){return '<div id="coachHome">'+overview()+'</div>';}
  function board(){
    const b=last.b,e=b.economy;
    sample=(auto.pieces||[]).slice();
    const pc=sample.map((p,i)=>{
      const where=(p.slot==null?'场上':'备战 '+(p.slot+1))+(p.star?' · '+p.star+'★':'');
      const name=p.name?label(p.name):'待核对';
      return '<div class="unitCrop '+(i===chosenHero?'selected':'')+'"><button data-coach="body" data-id="'+i+'" aria-label="核对 '+esc(where+' · '+name)+'"><canvas width="40" height="48" data-crop="'+i+'"></canvas></button><span>'+esc(where)+'</span><b>'+esc(name)+'</b></div>';
    }).join('');
    const unknown=sample.filter(p=>!p.name).length;
    return '<div class="cRow sectionTitle"><b>局势读数</b><small>'+esc(b.round?'回合 '+b.round:'')+(e.xp?'　经验 '+e.xp.join('/'):'')+(e.timer!=null?'　剩余 '+e.timer+' 秒':'')+'</small>'+act('restore','恢复自动','','text')+'</div>'+
      '<div class="cRow editNumbers">'+[['level','等级',1,11],['gold','金币',0,999],['hp','血量',0,100]].map(([key,name,min,max])=>'<label>'+name+'<input type="number" min="'+min+'" max="'+max+'" placeholder="'+(auto.economy?.[key]??'未知')+'" id="number-'+key+'" value="'+(custom[key]??'')+'"></label>').join('')+act('applyNumbers','应用','','primary')+'</div>'+
      tip('留空跟随识别。')+
      '<div class="cRow sectionTitle"><b>场上 '+sample.filter(p=>p.slot==null).length+'　备战席 '+sample.filter(p=>p.slot!=null).length+'</b><small>'+unknown+' 个待核对</small>'+act('manual','编辑持有','','text')+'</div>'+
      (pc?'<div class="unitCrops">'+pc+'</div>':tip('尚未识别到备战血条。'))+
      (sample[chosenHero]?'<div class="cRow calibration"><strong>对应弈子</strong><input id="bodyName" list="heroNames" placeholder="输入英雄名" autocomplete="off"><datalist id="heroNames">'+db.heroes.map(h=>'<option value="'+esc(h.name)+'">'+esc(h.price+' 费 · '+h.traits.join(' / '))+'</option>').join('')+'</datalist>'+act('learn','确认并记住','','primary')+'</div>':'')+
      '<div class="cRow sectionTitle"><b>外观校准</b><small>'+esc(auto.vision||'MobileNetV3')+' · 本季已存 '+(totalLearned??auto.learned??0)+' 份</small></div>'+
      tip('本轮推测 '+(auto.inferred||0)+' 份，手动确认后保存。')+
      '<div class="cRow sectionTitle"><b>已持有</b><small>'+esc(unitList(b.units)||'待识别')+'</small></div>'+
      '<div class="cRow sectionTitle"><b>商店</b><small>'+esc(unitList(b.shop)||'待识别')+'</small></div>';
  }
  function paint(){
    $$('canvas[data-crop]').forEach(canvas=>drawPiece(canvas,sample[+canvas.dataset.crop]));
  }
  function drawPiece(canvas,p){
    if(!p?.preview)return;
    const pixels=atob(p.preview);
    if(pixels.length!==40*48*3)return;
    const ctx=canvas.getContext('2d'),img=ctx.createImageData(40,48);
    for(let i=0,j=0;i<pixels.length;i+=3,j+=4){
      for(let k=0;k<3;k++)img.data[j+k]=pixels.charCodeAt(i+k);
      img.data[j+3]=255;
    }
    ctx.putImageData(img,0,0);
  }
  function gear(){
    const {b,r}=last,groups=E.unique(db.items.map(p=>p.type||'装备'));
    if(!groups.includes(category))category=groups[0];
    const owned=b.items.map((k,i)=>itemAction('dropGear',i,k,'移除 '+pickName(k),'chip picked')).join('');
    const craftable=db.items.filter(i=>i.synthesis1&&i.synthesis1!=='0'&&b.items.includes(i.synthesis1)&&
      b.items.filter(k=>k===i.synthesis2).length>Number(i.synthesis1===i.synthesis2));
    const matches=E.unique(r.gears.map(g=>g.equipId)).slice(0,6).map(i=>r.gears.find(g=>g.equipId===i));
    return '<div class="cRow sectionTitle"><b>我的装备</b><small>'+(inventory?'手动':'画面识别')+' · '+b.items.length+' 件</small>'+act('autoGear','恢复自动','','text')+act('clearGear','清空','','text')+'</div>'+
      '<div class="chipwrap">'+(owned||tip('可重复添加散件。'))+'</div>'+
      '<div class="cRow sectionTitle"><b>'+(active()?esc(r.c.name)+' · ':'')+'出装建议</b></div>'+
      (matches.length?'<div class="gearResult">'+matches.map(g=>'<div>'+image('i',g.equipId)+'<div><b>'+esc(pickName(g.equipId))+'</b> → '+esc(label(g.heroId))+'<small>'+esc(g.type==='craft'?'可合 · '+g.recipe.map(pickName).join(' + '):g.type==='owned'?'已有成装':'还差 '+pickName(g.need))+'</small></div></div>').join('')+'</div>':tip('暂无匹配装备。'))+
      (craftable.length?'<div class="cRow sectionTitle"><b>当前能合</b></div><div class="chipwrap">'+craftable.map(i=>itemAction('combine',i.id,i.id,'合成 '+i.name+' · '+pickName(i.synthesis1)+' + '+pickName(i.synthesis2),'chip')).join('')+'</div>':'')+
      '<div class="quick categories">'+groups.map(g=>act('category',g,g,'filter '+(g===category?'active':''),categories[g]||'layers')).join('')+'<small>'+esc(category)+'</small></div>'+
      '<div class="itemGrid">'+db.items.filter(i=>(i.type||'装备')===category).map(i=>{
        const recipe=i.synthesis1!=='0'&&i.synthesis1?[pickName(i.synthesis1),pickName(i.synthesis2)].join(' + '):'';
        const description=['添加 '+i.name,recipe,i.basicDesc,i.descText].filter(Boolean).join('\n');
        return itemAction('addGear',i.id,i.id,description,'gearBtn');
      }).join('')+'</div>';
  }
  function hex(){
    const {b,picks,r}=last;
    const lead=picks[0],close=lead&&picks[1]&&lead.score-picks[1].score<6;
    const title=!lead?'等待三选一画面':!lead.score?'没有明显偏好':(close?'分数接近，倾向':'建议拿')+'第 '+(lead.i+1)+' 项 · '+lead.name;
    return '<div class="decision"><span class="coachLabel">'+(active()?esc(r.c.name)+' · ':'')+'本地评估</span><h2>'+esc(title)+'</h2>'+
      '<p>'+esc(picks.length>1?'如有刷新次数，可先看第 '+(picks.at(-1).i+1)+' 格。依据阵容、血量、经济与装备估算。':'在完整游戏画面中自动读取，也可以手动填写。')+'</p></div>'+
      '<div class="hexOptions">'+[0,1,2].map(i=>{
        const a=picks.find(h=>h.i===i),isTop=lead&&a===lead&&lead.score;
        return '<section class="'+(isTop?'favorite':'')+'"><div class="cRow"><b>第 '+(i+1)+' 项</b><small>'+(isTop?'优先':'')+'</small></div>'+
          '<input list="hexNames" id="hex'+i+'" placeholder="搜索强化" value="'+esc(a?.name||'')+'">'+(a?'<em>'+esc(a.why)+'</em><p>'+esc(a.desc)+'</p>'+act('take',augments.includes(a.id)?'已选':'记为已选 · '+a.name,a.id,augments.includes(a.id)?'primary':'outline'):'')+'</section>';
      }).join('')+'</div><datalist id="hexNames">'+Object.entries(db.hex).map(([id,n])=>'<option value="'+esc(n)+'"></option>').join('')+'</datalist>'+
      '<div class="cRow">'+act('rate','重新评估','','primary')+act('autoHex','恢复自动')+act('clearHex','清空候选','','text')+'</div>'+
      '<div class="cRow sectionTitle"><b>本局已选</b></div><div class="chipwrap">'+(augments.map(id=>'<span class="chip picked">'+esc(db.hex[id])+act('dropHex','移除 '+db.hex[id],id,'text')+'</span>').join('')||tip('暂无已选强化。'))+'</div>';
  }
  function rivalsPage(){
    const target=last.r.c;
    return '<div class="decision"><span class="coachLabel">'+(active()?esc(target.name)+' · ':'')+'已记录 '+rivals.filter(Boolean).length+' / 7 家</span>'+
      '<h2>'+last.r.contested.length+' 家可能同行</h2><p>'+esc(last.competition)+'</p></div>'+
      '<div class="cRow sectionTitle"><b>选择对手位置</b>'+act('pause','先暂停己方识别','','text')+'</div>'+
      '<div class="quick rivals">'+rivals.map((x,i)=>act('rivalSlot',(i+1)+' 号'+(x?' · 已记录':''),i,'filter '+(i===slot?'active':''),x?'personOK':'person',i+1)).join('')+'</div>'+
      '<div class="cRow"><select id="rivalComp">'+db.comps.map(c=>'<option value="'+c.compId+'" '+(c.compId===(rivals[slot]?.id||target.compId)?'selected':'')+'>'+esc(c.name)+'</option>').join('')+'</select>'+act('saveRival','记录阵容','','primary')+act('scout','3 秒后读对手')+act('scoutPaste','粘贴对手截图')+'</div>'+
      tip(scout?'即将读取对手画面，请切到游戏里对应的棋盘。':'切到对方棋盘前先暂停识别。重复记录会覆盖原位置。')+
      (scout?act('cancelScout','取消本次读取'):'')+
      '<div class="opponents">'+rivals.map((x,i)=>x?'<div class="cRow"><b>'+(i+1)+' 号</b><span>'+esc(valid(x.id)?.name||'暂不能确定')+'</span><small>'+esc(x.method+(x.inferred&&E.age(auto.round,x.observed)>=7?' · 已过期':x.observed?' · '+x.observed:'')+' '+unitList(x.units.slice(0,4)))+'</small>'+act('dropRival','移除',i,'text')+'</div>':'').join('')+'</div>'+
      (rivals.some(Boolean)?'':tip('暂无记录。'));
  }
  function clearLookup(){
    clearTimeout(lookupTimer);
    $('#lookup').value='';
    $('#lookupHits').replaceChildren();
  }
  function showKnowledge(){
    $('#bookCount').textContent=num(book.count)+' 条资料';
    const query=$('#lookup').value.trim();
    clearTimeout(lookupTimer);
    if(query&&db){send('lookup',{query});return;}
    const rows=last?.records.length?last.records:book.entries.slice(0,5);
    $('#lookupHits').innerHTML=rows.map(sourceRow).join('')||tip('暂无当前版本资料，请先更新。');
  }
  function settings(){
    return '<div class="prefBlock">'+
      '<label class="prefRow" for="aiEnabled"><span>启用实时 AI<small>局势变化时自动分析</small></span><input type="checkbox" class="prefSwitch" role="switch" id="aiEnabled" '+(config.enabled?'checked':'')+'></label>'+
      '<div class="cRow limits"><label>最短间隔<select id="aiSeconds">'+[5,8,12,20,30,60,90].map(t=>'<option value="'+t+'" '+(config.seconds===t?'selected':'')+'>'+t+' 秒</option>').join('')+'</select></label>'+
      '<label>每局调用上限<input type="number" value="'+config.budget+'" min="1" max="200" id="aiBudget"></label></div>'+
      tip('每次分析最多 3 个请求，按请求计数。')+'</div>'+
      '<div class="prefHeading"><h3>模型接口</h3><small>兼容 OpenAI Chat Completions</small></div>'+
      '<div class="prefBlock"><div class="aiFields"><label>Base URL<input id="aiBase" type="url" autocomplete="off" spellcheck="false" placeholder="https://你的服务商地址/v1" value="'+esc(config.base)+'"></label>'+
      '<label>模型 ID<input id="aiModel" autocomplete="off" spellcheck="false" placeholder="填写模型名" value="'+esc(config.model)+'"></label>'+
      '<label>API Key<input id="aiKey" type="password" autocomplete="new-password" spellcheck="false" placeholder="'+(config.hasKey?'已加密保存，留空沿用原密钥':'本地服务可留空')+'"></label></div>'+
      tip('远程接口需用 HTTPS，换地址需重填密钥。')+
      tip('密钥由 Windows 加密。仅发送局势和资料文本。')+'</div>'+
      '<div id="testStatus" role="status"></div><div class="cRow aiActions">'+act('saveConfig','保存设置','','primary')+act('testConfig','测试连接')+(config.enabled?act('disable','停用 AI'):'')+act('resetConfig','删除接口和密钥','','text')+'</div>';
  }

  function open(key){
    if(!last||!db)return;
    const views={overview:home,board,gear,hex,rivals:rivalsPage};
    ui=key;
    const root='<div class="popupTitle"><h2>'+icon('grid')+' '+pageNames[key]+'</h2>'+closeBtn+'</div>'+
      '<div class="coachTabs">'+Object.entries(pageNames).map(([k,n])=>act(k,n,'',k===key?'current':'')).join('')+'</div>';
    showModal(root+'<div class="coachPane" data-page="'+key+'">'+views[key]()+'</div>');
    paint();
  }
  function redraw(key=ui){
    render(true);if(dialog.open&&$('.coachPane'))open(key);
  }
  function receive(type,data){
    if(type==='shopDirty'||type==='suspended'){
      dirty=true;clearTimeout(scheduled);cancelPending();
      quiet();
      if(type==='shopDirty'&&live){
        $('#matchPanel')?.classList.add('refreshing');
        Timeline.stale();
      }
      return type==='shopDirty';
    }
    if(type==='live'&&data){
      dirty=false;
      if(source==='once'||source==='clipboard'){taskLog.clear();confirmed.clear();}
      clearTimeout(scoutTimer);scout=0;
      return false;
    }
    if(type==='library'){
      if(db&&db.set!==data.set){totalLearned=null;book={entries:[],count:0};}
      if(book.version!==data.version)book={entries:[],count:0};
      return false;
    }
    if(type==='knowledge'){
      if(db&&data.version===db.version){book=data;render(true);Settings.refreshData();}
    }else if(type==='results'){
      if($('#lookup')?.value.trim()===data.query){
        $('#lookupHits').innerHTML=data.rows.map(sourceRow).join('')||tip('没有找到相关资料');
      }
    }else if(type==='rival'){
      if(!scout)return true;
      const idx=scout-1;scout=0;
      if(data.error){toast(data.error);redraw('rivals');return true;}
      if(!data.units.length&&!Object.keys(data.traits).length){toast('对手画面缺少弈子或羁绊，请手动记录');redraw('rivals');return true;}
      const out=E.rank(db,{...data,shop:[]})[0];
      if(!out?.matched.length&&!out?.overlap.length){toast('缺少可靠线索');redraw('rivals');return true;}
      rivals[idx]={id:out.c.compId,observed:auto.round,inferred:true,method:'推测 · 待核对',units:data.units};redraw('rivals');toast('已记录 '+(idx+1)+' 号对手');
    }else if(type==='learned'){
      totalLearned=data;Settings.resetConfirmation();redraw('board');toast(data?'已保存本季外观特征':'已清除校准');
    }else if(type==='coachConfig'){
      cancelPending();config=data;answer='';answerFor='';lastSent='';report='';errCount=0;runInfo='';
      if(db)render(true);
      if($('#aiBase')){Settings.refreshAI();toast(config.enabled?'已保存 · 实时 AI 已启用':'AI 设置已更新');}
    }else if(type==='coachProgress'){
      if(accept(data.request))Timeline.update(data);
    }else if(type==='coachReply'){
      if(data.test){
        const el=$('#testStatus'),t=data.error||'连接成功 · '+data.ms+' ms';
        if(el)el.textContent=t;
        if(!el||$('#aiPane').hidden)toast(t);
        if($('[data-coach=testConfig]'))$('[data-coach=testConfig]').disabled=false;
        return true;
      }
      if(!busy||inflight&&inflight!==data.request)return true;
      const fresh=accept(data.request);
      busy=false;
      if(inflight===data.request){
        calls=Math.max(0,calls+(data.calls??1)-1);
        if(!fresh){
          lastSent='';report='';
        }else if(data.error){
          errCount++;report=data.error+(errCount>=3?'。连续失败，已暂停。重新保存 AI 设置可恢复。':'');lastSent='';
        }else{
          errCount=0;report='';answer=data.text;answerFor=lastSent;elapsed=data.ms;
          const used=E.unique(data.tools||[]).map(t=>tools[t]).filter(Boolean);
          runInfo=(data.managed?'Rig · 本地工具调度':'Rig · 模型调用工具')+' · '+used.join('、');
        }
      }
      inflight=0;
      if(db)render(true);
    }else return false;
    return true;
  }
  function settingsForm(type){
    return {type,base:$('#aiBase').value.trim(),key:$('#aiKey').value,model:$('#aiModel').value,enabled:$('#aiEnabled').checked,budget:Math.min(200,Math.max(1,Math.floor(+$('#aiBudget').value||60))),seconds:+$('#aiSeconds').value};
  }
  document.addEventListener('input',ev=>{
    if(ev.target.id!=='lookup')return;
    const query=ev.target.value.trim();
    clearTimeout(lookupTimer);
    if(!query){showKnowledge();return;}
    lookupTimer=setTimeout(()=>send('lookup',{query}),140);
  });
  document.addEventListener('click',async ev=>{
    const el=ev.target.closest('[data-coach]');if(!el||el.disabled||compact)return;
    if(!db&&!el.closest('#aiForm'))return;
    const k=el.dataset.coach,id=el.dataset.id||'';
    if(k in pageNames){

      chosenHero=-1;open(k);return;
    }
    const b=last?.b;
    const confirm=label=>{
      if(el.dataset.yes)return true;
      el.dataset.yes='1';
      Actions.set(el,'check','再次点击'+label);
      Actions.hint(el,true);
      setTimeout(()=>{if(el.isConnected&&el.dataset.yes)Settings.resetConfirmation();},4000);
      return false;
    };
    try{
      switch(k){
        case 'dismissTask':{
          if(!b?.readings[id])return;
          taskLog.dismiss(id);
          render();
          if(dialog.open&&el.closest('.heroProfile'))Guide.hero(id);
          break;
        }
        case 'mission':{
          if(!b?.tasks[id]||db.set!==19)return;
          if(confirmed.has(id))confirmed.delete(id);
          else{
            if(b.tasks[id].blocked)return;
            confirmed.add(id);
          }
          render();
          if(dialog.open&&el.closest('.heroProfile'))Guide.hero(id);
          break;
        }
        case 'lock':
          TargetScan.cancel();
          if(lock!==id&&inGame()){select(id);break;}
          lock=lock===id?'':id;
          if(lock!=='imported')Lineup.release();
          $('#sort').value='fit';
          if(el.closest('#guide')){
            render(true);
            if(!lock&&inGame())Guide.open(last.r.c.compId,last.b,true);
          }else redraw();
          toast(lock?'已锁定 '+valid(id).name:'已取消锁定');break;
        case 'manual':closeModal();pick('hero');break;
        case 'restore':custom={};redraw();break;
        case 'applyNumbers':{
          const next={};for(const key of ['gold','level','hp']){
            const box=$('#number-'+key);
            if(!box.checkValidity()){box.reportValidity();return;}
            if(box.value!=='')next[key]=+box.value;
          }
          custom=next;redraw();break;
        }
        case 'inspectCrop':{
          if(!auto.pieces?.[+id])return;
          chosenHero=+id;open('board');$('#bodyName')?.focus();break;
        }
        case 'body':{
          // Keep the crop that was clicked even if a new live frame arrives.
          const selected=sample[+id],all=sample;
          chosenHero=+id;
          const current=auto.pieces;
          auto.pieces=all;open('board');auto.pieces=current;
          if(selected.name)$('#bodyName').value=heroes[selected.name]?.name||'';
          $('#bodyName')?.focus();break;
        }
        case 'learn':{
          const p=sample[chosenHero],name=$('#bodyName').value.trim();
          const hero=db.heroes.find(h=>h.name===name||short(h.name)===name||h.aliases?.includes(name));
          if(!p||!hero){toast('请从列表里选择英雄');return;}
          if(p.name&&p.name!==hero.id)excluded.units=E.unique([...excluded.units,p.name]);
          if(!manual.units.includes(hero.id))manual.units.push(hero.id);
          excluded.units=excluded.units.filter(v=>v!==hero.id);
          p.name=hero.id;chosenHero=-1;
          render(true);
          await invoke({type:'learn',set:db.set,id:hero.id,feature:p.feature,preview:p.preview});break;
        }
        case 'forget':if(confirm('确认清除本季样本')){Settings.resetConfirmation();await invoke({type:'forget'});}break;
        case 'autoGear':inventory=null;redraw();break;
        case 'clearGear':inventory=[];redraw();break;
        case 'addGear':if(b.items.length>=18){toast('已添加 18 件装备');break;}inventory=[...b.items,id];redraw();break;
        case 'dropGear':inventory=b.items.slice();inventory.splice(+id,1);redraw();break;
        case 'category':category=id;open('gear');break;
        case 'combine':{
          const item=items[id],remaining=b.items.slice();
          for(const part of [item.synthesis1,item.synthesis2]){const i=remaining.indexOf(part);if(i<0)return;remaining.splice(i,1);}
          inventory=[...remaining,id];redraw();break;
        }
        case 'rate':{
          const c=[0,1,2].map(i=>$('#hex'+i).value.trim());
          const ids=c.map(n=>Object.keys(db.hex).find(k=>db.hex[k]===n)||'');
          if(ids.some((v,i)=>!v&&c[i])){toast('未找到强化名称，请从列表中选择');return;}
          if(E.unique(ids.filter(Boolean)).length!==ids.filter(Boolean).length){toast('三个候选请分别选择');return;}
          choices=ids;redraw();break;
        }
        case 'clearHex':choices=[];redraw();break;
        case 'autoHex':choices=null;redraw();break;
        case 'take':seenAugments=[];augments=E.unique([...augments,id]);choices=[];redraw();break;
        case 'dropHex':augments=augments.filter(x=>x!==id);redraw();break;
        case 'pause':if(live)send('stop');else toast('己方识别已暂停');break;
        case 'rivalSlot':slot=+id;open('rivals');break;
        case 'saveRival':rivals[slot]={id:$('#rivalComp').value,units:[],method:'手动记录'};redraw();break;
        case 'dropRival':rivals[+id]=null;redraw();break;
        case 'scout':case 'scoutPaste':
          if(scout)return;
          if(live)await invoke({type:'stop'});
          scout=slot+1;open('rivals');
          scoutTimer=setTimeout(()=>{invoke({type:'scout',paste:k==='scoutPaste'}).catch(e=>{scout=0;toast(String(e));});},k==='scout'?3000:0);
          break;
        case 'cancelScout':clearTimeout(scoutTimer);scout=0;open('rivals');break;
        case 'ref':
          if(id.startsWith('https://www.dataj.cc/comp'))send('source',{id:id.split('/').at(-1)});
          else send('reference',{url:id});break;
        case 'saveConfig':case 'testConfig':{
          const test=k==='testConfig';
          el.disabled=true;$('#testStatus').textContent=test?'正在连接…':'正在保存…';
          try{await invoke(settingsForm(test?'testCoach':'saveCoach'));if(!test&&$('#aiKey'))$('#aiKey').value='';}
          catch(e){if($('#testStatus'))$('#testStatus').textContent=String(e);el.disabled=false;}
          break;
        }
        case 'disable':await invoke({type:'disableCoach'});break;
        case 'resetConfig':if(confirm('确认删除接口和密钥')){Settings.resetConfirmation();await invoke({type:'resetCoach'});}break;
      }
    }catch(error){toast(String(error));}
  });
  return {inGame,scouted,refreshing:()=>dirty&&!state?.held,current:()=>last,select,watching,toggleWatch,drawPiece,settings,showKnowledge,clearLookup,merge,update,receive,mini,overlay,advance,reset,tick:autoAsk,newGame:Timeline.newGame,hasSession:Timeline.hasSession};
})();
