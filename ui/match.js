'use strict';
// Only the live, current recommendation owns this panel. Browsing another guide never changes it.
const Match=(()=>{
  function directions(plan){
    const {b,rows}=plan;
    if(b.lock)return '';
    return '<div class="matchDirections">'+rows.slice(0,3).map(({c,matched,required})=>{
      const units=E.playable(c),carry=units.find(h=>h.isCarry)||units[0];
      const note=required.length?'需指定强化':'已有 '+matched.length+' / '+units.length;
      return '<div class="matchOption"><button data-do="playComp" data-id="'+esc(c.compId)+'" aria-label="'+esc('本局使用 · '+c.name)+'">'+
        image('h',carry.heroId)+'</button><div><b>'+esc(c.name)+'</b><small>'+note+'</small></div></div>';
    }).join('')+'</div>';
  }
  function hexes({b,picks,play}){
    const lead=picks[0];
    return '<div class="matchHex">'+[0,1,2].map(i=>{
      const pick=picks.find(p=>p.i===i),best=pick&&pick===lead&&pick.score>0;
      const button=pick?Actions.button('data-coach="take" data-id="'+esc(pick.id)+'" class="text"','check',
        (b.augments.includes(pick.id)?'已选 · ':'记为已选 · ')+pick.name):'';
      return '<section class="'+(best?'preferred':'')+'"><div><small>第 '+(i+1)+' 项'+(best?' · 优先':play.refresh===i?' · 可考虑刷新':'')+'</small>'+button+'</div>'+
        '<b>'+esc(pick?.name||'未读到')+'</b><span>'+esc(pick?.why||'')+'</span></section>';
    }).join('')+'</div>';
  }
  function moves({b,r,swap,route,recruits,task,play,quest}){
    const waiting=b.rolling||b.combat,offer=!waiting&&r.offer;
    const cards=offer?offer.targets:recruits.filter(h=>!b.tasks[h.heroId]||b.tasks[h.heroId].ready).slice(0,3);
    const row=cards.map(h=>'<div class="matchUnit" data-unit="'+esc(h.heroId)+'">'+heroButton(h.heroId,image('h',h.heroId))+
      '<div><b>'+esc(short(h.heroName))+'</b><small>'+esc(h.role)+' · '+h.price+' 金</small></div></div>').join('');
    const next=quest?quest.step:task?.fromPanel&&task.next&&!task.ready?task.next:play.money.advice;
    const budget=route.floor==null?'':(b.economy.hp!=null&&b.economy.hp<=35?'留 ':'利息线 ')+route.floor+' 金';
    const pivot=swap?'<div class="matchPivot"><div><b>考虑转 '+esc(swap.name)+'</b><span>'+esc(swap.reason)+'</span></div>'+
      action('switchComp','swords','改用 '+swap.name,swap.id,'primary')+'</div>':'';
    return '<div class="matchBusy">正在读商店</div><div class="matchMove matchShop"><b>'+(offer?'商店':'留意')+'</b><div class="matchUnits">'+(row||'等待下一轮来牌')+'</div></div>'+
      (offer?'<div class="matchCost">'+esc(offer.detail)+'</div>':'')+
      '<div class="matchMove"><b>'+(waiting?'下轮':'运营')+'</b><strong>'+esc(next)+'</strong><small>'+budget+'</small></div>'+pivot;
  }
  const name=id=>esc(short(heroes[id]?.name||''));
  const portrait=id=>heroButton(id,image('h',id));
  const item=id=>'<img src="'+baseImage+db.set+'-i'+esc(id)+'.png?v='+artRev+'" title="'+esc(items[id]?.name)+'" alt="'+esc(items[id]?.name)+'">';
  function rowTitle(glyph,title,meta=''){
    return '<div class="playTitle">'+icon(glyph)+'<b>'+title+'</b><small>'+esc(meta)+'</small></div>';
  }
  function loadout(play,draft){
    const {assigned,draft:wants}=play.gear;
    const parts=wants.map((g,n)=>'<div class="needItem" title="'+esc(items[g.equipId]?.name)+'">'+item(g.id)+
      '<div><b>'+esc(items[g.id]?.name)+'</b><small>'+(g.now?'可合 ':'给 ')+(g.now?esc(items[g.equipId]?.name):name(g.heroId))+'</small></div></div>').join('');
    if(draft)return '<section class="draftView">'+rowTitle('gear','选秀优先级','按阵容缺件推算')+
      '<div class="draftParts">'+(parts||'等待装备资料')+'</div></section>';
    const rows=assigned.map(g=>'<div class="gearStep">'+(g.recipe?g.recipe.map(item).join('<i>+</i>')+'<i>→</i>':'')+item(g.equipId)+
      '<b>'+esc(items[g.equipId]?.name)+'</b><i>→</i>'+portrait(g.heroId)+'<span>'+name(g.heroId)+'</span>'+
      (g.temp?'<small>'+name(g.temp)+' 先打工</small>':'')+'</div>').join('');
    if(!rows&&!parts)return '';
    return '<section class="playBlock">'+rowTitle('gear',rows?'装备分配':'选秀留意',rows?'按顺序合成':'优先级从左到右')+
      rows+(parts?(rows?'<small class="wishLabel">选秀留意</small>':'')+'<div class="draftParts">'+parts+'</div>':'')+'</section>';
  }
  function tracking({play,b}){
    const {tracks,danger}=play.money;
    if(!tracks.length)return '';
    const cards=tracks.map(t=>{
      const hint=t.locked?'待解锁':t.unknown?'已见 '+t.have+' 张':'差 '+t.need+' 张';
      return '<div class="chaseUnit">'+portrait(t.id)+'<div><b>'+name(t.id)+'</b><small>'+hint+'</small>'+
        '<div class="pips">'+Array.from({length:t.goal},(_,k)=>'<i class="'+(k<t.have?'on':'')+'"></i>').join('')+'</div></div></div>';
    }).join('');
    const first=tracks.find(t=>!t.locked),calc=first?.calc;
    const n=first?.rolls,percent=x=>x==null?'–':esc(x)+'%';
    const detail=calc?'<details data-play="odds"><summary><span>'+name(first.id)+' · 单刷约 '+percent(calc.one)+'</span><span>'+
      (n>0?n+' 刷见牌约 '+percent(calc.hit):'查看估算')+'</span></summary><div>'+
      '<span>升一级后单刷 '+percent(calc.next)+'</span><span>已侦察占用约 '+calc.others+' 张</span>'+
      (n==null?'':'<span>本轮刷新预算 '+(n*2)+' 金</span>')+
      (calc.finish==null?'':'<span title="2,048 次模拟，逐张扣除买牌费用，保留利息线">预算内搜齐约 '+percent(calc.finish)+'</span>')+
      (calc.cost!=null&&!first.unknown?'<span>原地搜齐均值约 '+calc.cost+' 金</span>':'')+
      '<small>参考云顶 S19 19.2 商店规则，按已知卡池估算。每次按 5 格计，不计免费刷新和特殊机制。见牌率只算至少出现一次。搜齐率按 2,048 次模拟估算，扣除每张买牌费用并保留利息线。</small></div></details>':'';
    return '<section class="playBlock">'+rowTitle('star','追牌进度',danger?'按近期掉血约 '+danger+' 败出局':b.economy.level?b.economy.level+' 级':'')+
      '<div class="chaseLine">'+cards+'</div>'+detail+'</section>';
  }
  function deployment({play,b}){
    const {positions,side,note}=play.layout;
    const bench=Array.from({length:9},(_,n)=>{
      const p=play.move.bench.find(x=>x.slot===n);
      return '<div class="benchCell '+(p?.flag?'flagged':'')+'">'+(p?.id?portrait(p.id):p?'?':'')+(p?.flag?'<small>'+esc(p.flag)+'</small>':'')+'</div>';
    }).join('');
    const rivals=b.rivals.filter(x=>x&&E.age(b.round,x.observed)<7);
    const marked=positions.length||play.move.bench.some(p=>p.id);
    if(!marked&&!rivals.length)return '';
    const grid=positions.length?'<div class="liveGrid">'+Array.from({length:4},(_,y)=>'<div>'+Array.from({length:7},(_,x)=>{
      const u=positions.find(p=>p.row===y+1&&p.col===x+1);
      return '<div class="'+(u?.carry?'carry':'')+'">'+(u?portrait(u.id):'')+'</div>';
    }).join('')+'</div>').join('')+'</div>':'';
    const rivalsView=rivals.length?'<div class="seenRivals">'+rivals.map(t=>'<span>'+esc(db.comps.find(c=>c.compId===t.id)?.name||'未知')+
      (t.side===1?' · 右':t.side===-1?' · 左':'')+(t.inferred?' · 推测':'')+'</span>').join('')+'</div>':'';
    return '<section class="playBlock deployment">'+rowTitle('board','站位与备战席',rivals.length?'已记录 '+rivals.length+' 家':'')+
      (grid?'<small>'+esc(note)+'</small>'+grid:'')+(play.move.bench.length?'<div class="benchLine">'+bench+'</div>':'')+rivalsView+'</section>';
  }
  function decision({play,b,swap,quest}){
    if(quest&&!b.rolling){
      const cards=quest.ready?'':'<div class="questUnits">'+quest.ids.map(id=>{
        const state=quest.field.includes(id)?'在场':quest.bench.includes(id)?'备战席':b.units.includes(id)?'持有':b.shop.includes(id)?'商店':'缺少';
        return '<span data-state="'+state+'" title="'+esc(heroes[id].name)+' · '+state+'">'+portrait(id)+'<small>'+state+'</small></span>';
      }).join('')+'</div>';
      return '<section class="quest95">'+rowTitle('flag','史密奇 · '+quest.phase,quest.ready?'成型阶段':quest.count)+cards+
        '<p>'+esc(quest.detail)+'</p></section>';
    }
    if(b.combat||b.rolling||b.draft||b.choices.some(Boolean)||swap)return '';
    const note=play.change||play.sell||play.mission||play.equip||play.preference;
    if(!note)return '';
    return '<div class="matchNow">'+icon(play.mission===note?'flag':'spark')+'<b>'+esc(note)+'</b></div>';
  }
  function paint(plan){
    const container=$('#matchPanel');
    if(!container)return;
    const {b,r}=plan,choosing=b.choices.some(Boolean);
    const phase=state.held?'上次读盘':b.draft?'选秀':choosing?'强化选择':b.combat?'战斗中':b.rolling?'商店刷新':'备战';
    const owned=r.matched.length,total=E.playable(r.c).length;
    const progress=b.lock?'<div class="matchCount"><strong>'+(plan.quest?'成型 ':'已持有 ')+owned+' / '+total+'</strong>'+
      '<progress aria-label="目标阵容持有进度" max="'+total+'" value="'+owned+'"></progress></div>':'<strong>选择本局阵容</strong>';
    const html='<div class="matchHeader"><small>'+esc([b.round,phase].filter(Boolean).join(' · '))+'</small>'+
      progress+action('guideBack','grid','查看推荐阵容','','text')+'</div>'+
      (choosing?hexes(plan):b.draft?loadout(plan.play,true):directions(plan)+decision(plan)+moves(plan)+
        '<div class="matchTools">'+tracking(plan)+loadout(plan.play,false)+deployment(plan)+'</div>');
    container.classList.toggle('refreshing',Coach.refreshing());
    if(container._view===html)return;
    const open=container.querySelector('[data-play=odds]')?.open;
    container._view=html;
    container.innerHTML=html;
    const odds=container.querySelector('[data-play=odds]');
    if(odds&&open)odds.open=true;
  }
  return {paint};
})();
