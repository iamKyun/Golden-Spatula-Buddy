'use strict';
const Guide=(()=>{
  let shopKey='',selected='', stepIndex=0, buildIndex=0;
  let entered=false,following=false,suggested=false, returnTop=0, pending=null, lastView='', lastData=null, manualStage=false;
  let pickerReturn=null;
  const current=()=>Lineup.find(selected);
  function grid(lineup){
    const columns=Array.from({length:4},()=>Array(7).fill(null));
    for(const h of lineup){
      const [y,x]=String(h.position||'').split(',').map(Number);
      if(y>=1&&y<=4&&x>=1&&x<=7)columns[y-1][x-1]=h;
    }
    return '<div class="battle">'+columns.map(row=>'<div class="brow">'+row.map(h=>{
      if(!h)return '<div class="hex"></div>';
      const id=h.heroId||h.heroBaseId, name=heroes[id]?.name||h.heroName;
      if(h.archived&&!id)return '<div class="hex" title="额外占位，不参与搜牌"><span class="extraHex">占位</span></div>';
      const pic=heroes[id]?heroButton(id,image('h',id)):'';
      const rank=h.archived&&[2,3,4].includes(h.heroStarNum)?'<span class="rosterRank">'+'★'.repeat(h.heroStarNum)+'</span>':'';
      return '<div class="hex" style="background:'+accent[heroes[id]?.price||0]+'">'+pic+rank+'<small>'+esc(short(name||''))+'</small></div>';
    }).join('')+'</div>').join('')+'</div>';
  }

  function planHint(c,b){
    const members=E.playable(c);
    const carry=members.find(h=>h.isCarry)||members.find(E.core)||members[0];
    const chase=members.filter(h=>h.heroStarNum===3 && h.price<=3 && E.core(h));
    const plan=c.steps||[];
    const start=plan.find(s=>s.peopleNum<=5);
    const p=start?.builds[0];
    const starter=(p?.heroes||[]).map(h=>heroes[h.heroBaseId]).filter(Boolean);
    const keep=members.filter(m=>starter.some(q=>q.id===m.heroId));
    let early=keep.length?'过渡时优先留'+names(keep.slice(0,4))+'，后面还能继续用。':starter.length?'可先用'+starter.slice(0,3).map(q=>short(q.name)).join('、')+'过渡，主力到手后再换。':'先用两星前排稳住血量，输出装备可先交给过渡弈子。';
    const level=chase.length?Math.max(5,Math.min(...chase.map(h=>h.price))+4):8;
    let mid=chase.length?level+' 级附近留利息慢搜'+names(chase.slice(0,3))+'。同行多或血量吃紧时，先凑两星稳住，再决定是否追三。':carry.price>=4?'前期保经济，8 级先补两星前排和输出。'+(carry.price===5?'稳住后再升 9 找'+short(carry.heroName)+'。':'优先找'+short(carry.heroName)+'，成型后再升人口。'):'先补主力两星。现有卡少时别硬追三星，优先把关键羁绊开出来。';
    const gate=b.tasks[carry.heroId];
    if(gate&&!gate.ready)mid=gate.full?'留 '+carry.price+' 金，结算后先看下次商店。':gate.blocked?'另一形态已出现，优先换阵。':'先完成'+short(carry.heroName)+'的解锁任务，留 '+carry.price+' 金等下次商店刷新。';
    const end=members.filter(h=>!b.units.includes(h.heroId)&&E.core(h));
    const late=end.length?'优先补'+names(end.slice(0,3))+'。':'核心已齐，优先补前排质量和对位。';
    const targetCost=chase.length?Math.min(...chase.map(h=>h.price)):carry.price;
    const reason=gate&&!gate.ready?'任务完成后下次商店刷新会出现该弈子。':chase.length?('这套阵容要追三星的低费核心里，'+names(chase.filter(h=>h.price===targetCost))+'是 '+targetCost+' 费卡，建议在 '+level+' 级左右慢搜。'):
      (carry.price>=4?'主力'+short(carry.heroName)+'是 '+carry.price+' 费卡，建议先升人口。':'这套阵容没有标记需要追三星的低费核心，建议优先补两星。');
    return '<div class="strategy">'+[['开局',early],['搜牌',mid],['成型',late+(c.traits[0]?'主羁绊目标为 '+c.traits[0].num+' '+c.traits[0].name+'。':'')]].map(([l,t])=>'<div><b>'+l+'</b><span>'+esc(t)+'</span></div>').join('')+'</div>'+
      '<details class="reason"><summary>推算依据</summary><p>'+esc(reason)+(c.imported?'':'开局留牌参考 DataJ 过渡样本，')+'成型补牌会对照你已持有的弈子。推算未计入当前金币、血量和同行数量。</p></details>';
  }

  function route(chooseBest=true){
    const c=Lineup.find(selected);
    const b=boardNow();
    const s=c?.steps?.[stepIndex]; if(!s?.builds?.length)return;
    const choices=s.builds;
    if(chooseBest){
      const overlap=p=>p.heroes.filter(h=>b.units.includes(h.heroBaseId)).length;
      buildIndex=choices.reduce((best,p,i)=>overlap(p)>overlap(choices[best])?i:best,0);
    }
    if(!choices[buildIndex])buildIndex=0;
    const p=choices[buildIndex];
    const current=E.unique(p.heroes.map(h=>h.heroBaseId)).filter(id=>heroes[id]);
    const previous=c.steps[stepIndex-1]?.builds[0]?.heroes.map(h=>h.heroBaseId)||[];
    const next=c.steps[stepIndex+1]?.builds[0]?.heroes.map(h=>h.heroBaseId)||E.playable(c).map(h=>h.heroId);
    const out=current.filter(id=>!next.includes(id)), enter=next.filter(id=>!current.includes(id));
    const need=current.filter(id=>!b.units.includes(id)).sort((a,d)=>Number(b.shop.includes(d))-Number(b.shop.includes(a)));
    const line=a=>esc(E.unique(a).filter(id=>heroes[id]).map(id=>short(heroes[id].name)).join('、')||'无');
    const info=(p.avgPlacement!=null?'均排 '+p.avgPlacement.toFixed(2):p.winRate!=null?'阶段胜率 '+p.winRate.toFixed(1)+'%':'')+' · '+num(p.sampleCount)+' 局'+(p.sampleCount<50?'（小样本）':'');
    $('#stage').innerHTML='<div class="quick">'+c.steps.map((lv,i)=>action('stage','people',lv.peopleNum+' 人口',i,'filter '+(i===stepIndex?'active':''),lv.peopleNum)).join('')+'</div>'+
      '<div class="routeBox"><div class="quick">'+choices.map((_,i)=>action('plan','layers','方案 '+(i+1),i,'filter '+(i===buildIndex?'active':''),i+1)).join('')+'<span class="spacer"></span><span class="smallnote">'+info+'</span></div>'+
      '<div class="lineup">'+current.map(id=>face(heroes[id],b.units.includes(id),b.shop.includes(id))).join('')+'</div>'+
      (b.units.length?'<p>当前还缺　<span id="needAtStage">'+line(need)+'</span></p>':previous.length?'<p>本档补入　'+line(current.filter(id=>!previous.includes(id)))+'</p>':'')+
      '<p><span class="routeLabel">阵容对比</span>转到'+(c.steps[stepIndex+1]?c.steps[stepIndex+1].peopleNum+' 人口':'目标阵容')+'　'+(enter.length?'补 '+line(enter):'保持现有弈子')+(out.length?'　可换下 '+line(out):'')+'</p>'+
      '<details><summary>过渡站位</summary>'+grid(p.heroes)+'</details></div>';
  }

  function section(label,source='',inferred=false){
    const note=source?'<span class="origin '+(inferred?'inferred':'')+'">'+source+'</span>':'';
    return '<h3 class="subTitle">'+label+note+'</h3>';
  }
  function equipment(c,units){
    const rows=units.map(h=>{
      const gear=c.equips.filter(e=>e.heroId===h.heroId).map(e=>items[e.equipId]).filter(Boolean);
      if(!gear.length)return '';
      return '<div class="equipline" data-do="hero" data-id="'+h.heroId+'">'+
        heroButton(h.heroId,image('h',h.heroId))+'<strong>'+esc(short(h.heroName))+'</strong>'+
        gear.map(item=>'<span title="'+esc(item.name)+'">'+image('i',item.id,'item')+'</span>').join('')+'</div>';
    }).join('');
    return rows?section('核心出装',c.archive?'游戏画面识别':'DataJ')+'<div class="equipment">'+rows+'</div>':'';
  }
  function taskRow(t,b,portrait=true){
    const h=heroes[t.id];
    const canToggle=(hasBoard(b)||b.shop.length||b.round||t.marked)&&(!t.ready||t.marked)&&!t.blocked;
    const auto=t.reading?.done&&t.label==='已解锁';
    const toggle=auto?Actions.button('class="missionToggle" data-coach="dismissTask" data-id="'+t.id+'"','reset','读错了，本局忽略'+h.name+'的自动记录'):canToggle&&(!t.fromPanel||t.reading.stale)?Actions.button('class="missionToggle" data-coach="mission" data-id="'+t.id+'" aria-pressed="'+t.marked+'"',
      t.marked?'check':'unlock',(t.marked?'撤销本局解锁标记 · ':'本局已解锁 · ')+h.name):'';
    const token=(n,max,label)=>'<span class="taskMeter"><progress value="'+Math.min(n,max)+'" max="'+max+'" aria-label="'+esc(label)+'"></progress>'+esc(label)+'</span>';
    const meters=t.ready||t.blocked?'':(t.min&&t.level?token(t.level,t.min,t.level+'/'+t.min+' 级'):'')+
      (t.progress?token(t.value,t.target,t.progress):'');
    const status=t.label===t.progress?(t.fromPanel?'任务栏':'棋盘估算'):t.label;
    const origin=t.fromPanel&&!t.reading.stale&&status!=='任务栏'?'任务栏':auto?(t.reading.source==='seen'?'来牌记录':'任务栏'):'';
    const action=t.fromPanel?t.note:t.next;
    const detail=t.blocked?t.note:Season.describe(h);
    const source=h.corrected?Actions.button('class="text" data-coach="ref" data-id="https://shouyou.3dmgame.com/gl/645250.html"','link','查看星级补充依据 · 3DM 手游'):'';
    return '<div class="taskRow '+(t.ready?'isDone':t.blocked?'isBlocked':'')+'" data-task="'+t.id+'">'+
      (portrait?heroButton(t.id,image('h',t.id)):'')+'<div class="taskText"><div><b>'+esc(short(h.name))+'</b><small>'+esc(status)+'</small>'+(origin?'<span class="taskSource">'+icon('scan')+origin+'</span>':'')+source+'</div>'+
      '<p>'+esc(detail)+'</p>'+(meters?'<div class="taskMeters">'+meters+'</div>':'')+
      (action&&!t.blocked&&!action.startsWith('场上已识别')?'<p class="taskNext">'+icon('arrow')+esc(action)+'</p>':'')+'</div>'+toggle+'</div>';
  }
  function missions(c,b){
    const rows=Season.forComp(c,b),first=Season.priority(c,b);
    const other=rows.filter(t=>t!==first);
    const tour=b.tours.map(t=>'<div class="prismatic">'+icon('spark')+'<div><b>'+esc(t.name)+'</b><p>'+esc(t.goal)+'</p></div></div>').join('');
    if(!first)return tour;
    const rest=other.length?'<details class="taskRest"><summary>其余任务 · '+other.length+'</summary>'+other.map(t=>taskRow(t,b)).join('')+'</details>':'';
    return section('解锁任务',rows.filter(t=>t.ready).length+' / '+rows.length+' 可用')+
      '<div class="taskDeck">'+taskRow(first,b)+rest+'</div>'+tour;
  }
  function mechanics(c,b){
    if(db.set!==19)return '';
    const traits=c.traits.map(t=>traitMap[t.name]).filter(t=>t?.rule);
    if(!traits.length)return '';
    const rows=traits.map(t=>{
      const n=b.traits[t.name];
      const line=t.rule.replaceAll('|',' · ');
      const tiers=t.tiers&&t.tiers!==t.rule&&t.tiers.includes('|')?'<p>'+esc(t.tiers.replaceAll('|',' · '))+'</p>':'';
      return '<details data-rule="'+esc(t.id)+'"><summary>'+image('t',t.id,'traitIcon')+esc(t.name)+'<small>'+esc(t.numList?.replaceAll('|',' / ')||'')+'</small>'+
        (n?'<em>已读 '+esc(n)+'</em>':'')+'</summary><p>'+esc(line)+'</p>'+tiers+'</details>';
    }).join('');
    return section('羁绊机制','DataJ')+'<div class="traitRules">'+rows+'</div>';
  }
  function rule(id){
    const row=$$('.traitRules details').find(el=>el.dataset.rule===id);
    if(!row)return;
    row.open=true;
    row.scrollIntoView({block:'center'});
    row.querySelector('summary').focus({preventScroll:true});
  }
  function paint(c,b,fresh=false){
    const wrap=$('#guideScroll'),header=$('#guideBar');
    const playing=tab==='live'&&Coach.inGame()&&Coach.current().r.c.compId===c.compId;
    const nextShop=b.shop.join(',');
    const key=JSON.stringify([artRev,playing,c.compId,c.archive?.updated,b.lock,b.units,!!b.shop.length,b.traits,b.economy.level,Season.forComp(c,b),b.tours]);
    if(!fresh&&lastView===key&&lastData===db){
      if(playing)Match.paint(Coach.current());
      if(nextShop!==shopKey){
        shopKey=nextShop;
        for(const tile of $$('#guideScroll .lineup .hero')){
          const id=tile.dataset.id,buy=tile.querySelector('.tick.buy');
          const available=b.shop.includes(id)&&!b.units.includes(id);
          if(!available)buy?.remove();
          if(available&&!buy)tile.querySelector('.face').insertAdjacentHTML('beforeend','<span class="tick buy">+</span>');
        }
        const text=$('#needAtStage');
        if(text){
          const ids=Array.from($$('#stage .lineup .hero'),el=>el.dataset.id).filter(id=>!b.units.includes(id));
          ids.sort((a,d)=>Number(b.shop.includes(d))-Number(b.shop.includes(a)));
          text.textContent=ids.map(id=>short(heroes[id].name)).join('、')||'无';
        }
      }
      return;
    }
    const top=fresh?0:wrap.scrollTop;
    const keyOf=el=>el.dataset.rule||el.querySelector('summary')?.textContent;
    const expanded=new Set(fresh?[]:$$('#guide details[open]').map(keyOf));
    shopKey=nextShop;lastView=key;lastData=db;
    const locked=b.lock===c.compId,mine=c.archive&&c.compId!=='imported';
    const shownStage=fresh?undefined:$('#rosterStages [data-phase]:not([hidden])')?.dataset.phase;
    const units=E.playable(c),chase=units.filter(h=>h.heroStarNum===3);
    const unlocks=db.set===19?'':units.filter(h=>heroes[h.heroId]?.unlock).map(h=>'<p><b>'+esc(short(h.heroName))+'</b>　'+esc(heroes[h.heroId].unlock)+'</p>').join('');
    const target=b.economy.level||Math.max(4,b.units.length);
    if(!manualStage||!c.steps?.[stepIndex]){
      manualStage=false;
      stepIndex=(c.steps||[]).reduce((k,s,i)=>Math.abs(s.peopleNum-target)<Math.abs(c.steps[k].peopleNum-target)?i:k,0);
    }
    $('#guide').dataset.comp=c.compId;
    header.innerHTML=action('guideBack','back',tab==='library'?'返回阵容库':'返回推荐列表')+
      (c.archive?'<span class="rosterEmblem">'+icon('book')+'</span>':'<span class="tier '+esc(c.tier)+'">'+esc(c.tier||'–')+'</span>')+'<h1 id="guideName" title="'+esc(c.name)+'">'+esc(c.name)+'</h1>'+
      (locked?'<small>已锁定</small>':playing&&!b.lock?'<small>推荐</small>':'')+
      (c.archive&&Object.keys(c.archive.stages).length?action('guideJump','board','定位到阶段站位与出装','','text'):'')+
      (mine?Roster.flags(c)+action('editRoster','edit','编辑阵容和思路',c.compId,'text'):c.imported?(Lineup.remembered?action('forgetCode','trash','忘记此分享码的本机名单，保留本局目标','','text'):''):action('guideJump','board','定位到成型站位与出装','','text')+
      action('source','link','在 DataJ 查看原页',c.compId,'text'))+
      (mine?action('useRoster','swords','本局使用 · '+c.name,c.compId,'primary'):(c.gameCode||locked||Coach.inGame())?Actions.button('class="outline" data-coach="lock" data-id="'+esc(c.compId)+'" aria-pressed="'+locked+'"',locked?'unlock':'lock',locked?'取消锁定':Coach.inGame()?'本局使用 · '+c.name:'锁定阵容'):'')+(c.archive?'':copyButton(c,true));
    wrap.innerHTML=(playing?'<section id="matchPanel" aria-label="本局决策"></section>':'')+
      '<div class="guideSummary"><div class="row">'+stats(c)+
      (c.imported?'':'<span class="smallnote">'+num(c.sampleCount)+' 局'+(c.sampleCount<50?' · 小样本':'')+'</span>')+'</div>'+
      '<div class="lineup">'+units.map(h=>face(h,b.units.includes(h.heroId),b.shop.includes(h.heroId),h.isCarry)).join('')+'</div>'+
      traitsHTML(c,b,true)+(c.conditions.length?'<div class="guideFlag">需强化　'+esc(requirements(c))+'</div>':'')+
      (chase.length?'<div class="guideFlag">追三星　'+esc(names(chase))+'</div>':'')+'</div>'+
      '<div class="guideColumns"><div class="guidePlay">'+Roster.notes(c,section)+missions(c,b)+(c.archive&&(!c.archive.carry||Season.blueprint95(db,c))?'':section('运营思路','本地推算',true)+planHint(c,b))+
      (c.imported?'':section('过渡与变阵','DataJ 对局样本')+'<div id="stage">'+(c.steps?.length?'':'暂无过渡样本')+'</div>')+'</div>'+
      '<div class="guideBuild">'+(c.archive?Roster.positions(c,section,grid,equipment):c.imported?'':section('成型站位','DataJ')+grid(c.heroes)+equipment(c,units))+
      (c.augments?.length?section('常见强化','DataJ')+'<div class="chipwrap">'+c.augments.map(a=>'<span class="chip">'+esc(a)+'</span>').join('')+'</div>':'')+
      (unlocks?section('解锁条件','DataJ')+'<div class="describe">'+unlocks+'</div>':'')+mechanics(c,b)+
      (c.archive?'':c.gameCode?'<details class="guideCode"><summary>阵容码</summary><code>'+esc(c.gameCode)+'</code></details>':'<p class="smallnote">暂无阵容码</p>')+
      '</div></div>';
    if(playing)Match.paint(Coach.current());
    if(shownStage!=null)Roster.showStage(+shownStage);
    route(!manualStage);
    $$('#guide details').forEach(el=>{el.open=expanded.has(keyOf(el));});
    wrap.scrollTop=top;
  }
  function choose(type,index){
    const c=current();
    if(!c)return;
    const stage=type==='stage';
    if(!(stage?c.steps[index]:c.steps[stepIndex]?.builds[index]))return;
    const expanded=$('#stage details')?.open;
    manualStage=true;
    if(stage)stepIndex=index;else buildIndex=index;
    route(stage);
    if(expanded&&$('#stage details'))$('#stage details').open=true;
  }
  function jump(){
    const wrap=$('#guideScroll');
    const build=$('.guideBuild');
    if(!build)return;
    const offset=build.getBoundingClientRect().top-wrap.getBoundingClientRect().top;
    wrap.scrollTop=offset>40?wrap.scrollTop+offset:0;
  }
  function leave(){
    if(!selected)return;
    selected='';lastView='';lastData=null;manualStage=false;
    $('#heading').hidden=false;
    $('#list').hidden=false;
    $('#guide').hidden=true;
    $('#guideBar').replaceChildren();
    $('#guideScroll').replaceChildren();
    delete $('#guide').dataset.comp;
  }
  function reset(){
    leave();entered=false;following=false;suggested=false;pending=null;
  }
  function back(){
    if(!selected)return;
    const id=selected;
    leave();
    const b=boardNow();
    if(tab==='live'&&(hasBoard(b)||b.shop.length))suggested=true;
    renderList(b);
    $('#list').scrollTop=returnTop;
    $$('#list article').find(el=>el.dataset.id===id)?.focus({preventScroll:true});
  }
  function expand(kind,id,comp){
    pending={kind,id,comp};
    send('expand');
  }
  function followTarget(id){
    if(tab!=='live'||dialog.open||Settings.visible())return;
    if(compact){pending={kind:'target',id};return;}
    open(id);
  }
  function resume(){
    if(!pending)return;
    const {kind,id,comp}=pending;
    pending=null;
    if(kind==='target'&&boardNow().lock!==id)return;
    if(kind==='hero')hero(id,comp);else open(id);
  }
  function recommend(id){
    if(!suggested&&!selected&&!compact&&!pending&&tab==='live'&&!dialog.open&&!Settings.visible()){
      suggested=true;open(id);
    }
  }
  function open(id,b=boardNow(),follow=false){
    if(tab==='review')showTab('live');
    if(compact){expand('detail',id);return;}
    const c=Lineup.find(id);
    if(!c){toast('当前版本暂无这套阵容');return;}
    if(dialog.open)closeModal();
    if(!selected)returnTop=$('#list').scrollTop;
    if(tab==='live'&&(hasBoard(b)||b.shop.length))suggested=true;
    following=follow;
    selected=id;manualStage=false;buildIndex=0;
    $('#heading').hidden=true;
    $('#list').hidden=true;
    $('#guide').hidden=false;
    paint(c,b,true);
  }
  function observe(b,top){
    if(!TargetScan.pending&&top&&tab==='live'&&Coach.inGame()&&!dialog.open&&!Settings.visible()&&!state.held&&!pending){
      if(!entered||(selected&&following&&!manualStage&&selected!==top.c.compId)){
        entered=true;suggested=true;open(top.c.compId,b,true);return;
      }
    }
    if(selected){
      const c=current();
      if(!c)leave();else paint(c,b);
      return;
    }
    if(TargetScan.pending||suggested||pending||!top||tab!=='live'||dialog.open||Settings.visible()||state?.held||source==='replay')return;
    // A patch leaderboard by itself is never a match. Respect an explicit return to the list.
    const matched=top.matched.length||top.overlap.length||top.gears.some(e=>e.type!=='part')||top.common.length;
    if(b.lock||matched)open(top.c.compId,b);
  }
  function hero(id,context){
    if(compact){expand('hero',id,context);return;}
    const h=heroes[id];
    if(!h)return;
    if(picker&&dialog.open&&$('#pickerInput')){
      pickerReturn={body:[...modal.childNodes],top:dialog.scrollTop};
    }
    const b=boardNow();
    const compId=context||selected||b.lock||(hasBoard(b)?result[0]?.c.compId:'');
    const c=Lineup.find(compId);
    const unit=c&&E.playable(c).find(m=>m.heroId===id);
    const row=db.heroStats?.[id];
    const equips=(c?.equips||[]).filter(e=>e.heroId===id&&items[e.equipId]);
    const global=(row?.recommendedEquips||[]).filter(e=>items[e.equipId]);
    const chosen=equips.length?equips:global.slice(0,3);
    const labels=h.traits.map(name=>'<span>'+(traitMap[name]?image('t',traitMap[name].id,'traitIcon'):'')+esc(name)+'</span>').join('');
    const role=unit?.isCarry?'主 C':unit?.isSubCarry?'副 C':unit?.isCore?'核心':'';
    const metadata=[unit&&c.name,role,unit?.heroStarNum===3?'追三星':''].filter(Boolean).map(esc).join(' · ');
    const rate=(field,decimals=2,suffix='%')=>Number.isFinite(row?.[field])?row[field].toFixed(decimals)+suffix:'–';
    const metrics=[['前四率',rate('top4Rate')],['登顶率',rate('topRate')],['均排',rate('avgPlacement',2,'')],['三星率',rate('threeStarRate')]];
    const stats=row?'<div class="heroStats">'+metrics.map(([n,v])=>'<div><small>'+n+'</small><b>'+v+'</b></div>').join('')+'</div>':'';
    const itemRows=chosen.map(e=>{
      const item=items[e.equipId];
      const parts=[item.synthesis1,item.synthesis2].map(k=>items[k]).filter(Boolean);
      const recipe=parts.length===2?'<div class="recipe">'+parts.map(p=>'<span title="'+esc(p.name)+'">'+image('i',p.id)+esc(p.name)+'</span>').join('<i>+</i>')+'</div>':'';
      const owned=b.items.includes(item.id);
      const pool=b.items.slice();
      const craft=parts.length===2&&parts.every(p=>{const i=pool.indexOf(p.id);if(i<0)return false;pool.splice(i,1);return true;});
      const state=owned?'已持有':craft?'可合成':'';
      return '<div class="heroItem" data-item="'+esc(item.id)+'">'+image('i',item.id)+
        '<div><strong>'+esc(item.name)+'</strong>'+(state?'<em>'+state+'</em>':'')+'<small>'+esc(item.basicDesc||item.type||'')+'</small></div>'+
        recipe+(item.descText?'<details><summary>效果</summary><p>'+esc(item.descText)+'</p></details>':'')+'</div>';
    }).join('');
    const alternatives=global.map(e=>{
      const item=items[e.equipId];
      const sample=Number.isFinite(e.sampleCount)?num(e.sampleCount)+' 局':'';
      const parts=[item.synthesis1,item.synthesis2].map(k=>items[k]?.name).filter(Boolean).join(' + ');
      return '<div title="'+esc([item.name,sample,parts,item.descText].filter(Boolean).join('\n'))+'">'+image('i',item.id)+
        '<span>'+esc(item.name)+'</span><small>'+sample+'</small></div>';
    }).join('');
    const caption=equips.length?'本阵容出装':'版本推荐出装';
    const note=equips.length?'':unit?'该阵容未标注专属装备':'DataJ 英雄统计';
    const stamp=row&&Number.isFinite(row.sampleCount)?' · '+num(row.sampleCount)+' 局':'';
    showModal('<div class="heroProfile"><div class="popupTitle">'+
      '<div class="heroPhoto" style="--price:'+accent[h.price]+'">'+image('h',id)+'</div><div class="heroIdentity"><h2>'+esc(h.name)+' <span>'+h.price+' 费</span></h2><div class="traits">'+labels+'</div></div>'+
      action('watch','star',Coach.watching(id)?'取消本局关注':'本局关注 · 商店标记',id,Coach.watching(id)?'text watching':'text')+
      action('heroSource','link','在 DataJ 查看英雄',id,'text')+closeBtn+'</div>'+
      '<div class="heroMeta"><span>'+metadata+'</span><small>DataJ · '+esc(db.version)+stamp+'</small></div>'+
      (b.tasks[id]?'<div class="taskDeck">'+taskRow(b.tasks[id],b,false)+'</div>':'')+stats+
      (itemRows?'<div class="heroTitle"><h3>'+caption+'</h3><small>'+esc(note)+'</small></div><div class="heroItems">'+itemRows+'</div>':'<p class="smallnote">当前版本暂无出装数据</p>')+
      (alternatives?'<div class="heroTitle"><h3>版本常用装备</h3><small>装备样本数</small></div><div class="heroPopular">'+alternatives+'</div>':'')+
      (h.unlock&&!b.tasks[id]?'<div class="heroUnlock"><b>解锁</b>'+esc(h.unlock)+'</div>':'')+'</div>');
  }
  function returnToPicker(){
    if(!pickerReturn)return false;
    modal.replaceChildren(...pickerReturn.body);
    dialog.scrollTop=pickerReturn.top;
    pickerReturn=null;
    return true;
  }
  return {open,back,choose,jump,rule,observe,leave,reset,hero,resume,followTarget,recommend,returnToPicker,active:()=>!!selected};
})();
