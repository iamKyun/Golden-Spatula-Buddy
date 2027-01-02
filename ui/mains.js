'use strict';
// Membership and the persistent choice are separate from each match's explicit lock.
const Mains=(()=>{
  const engine=typeof module==='object'?require('./engine'):Engine;
  const special=c=>c.conditions.some(t=>t.type==='hex');
  const qualifies=(c,b)=>special(c)&&c.conditions.every(t=>t.type==='hex'&&b.augments?.includes(String(t.value)));
  const stamp=c=>engine.playable(c).map(h=>h.heroId).sort().join(',');
  const observing=b=>b.combat||b.rolling||b.draft||b.held||b.roundHeld||b.choices?.some(Boolean);
  function decide(data,b,selected,fixed,manual,prior='',memory=()=>0){
    const exclusive=data.comps.filter(c=>qualifies(c,b));
    const eligible=selected.filter(c=>!special(c)||qualifies(c,b));
    const only=eligible.find(c=>c.compId===fixed);
    const fallback=!eligible.length;
    const byPick=(a,z)=>(z.pickRate||0)-(a.pickRate||0);
    const ordinary=fallback?data.comps.filter(c=>!c.conditions.length).sort(byPick):[];
    const popular=ordinary.filter(c=>engine.onChart(c,data.rankMinSample??50));
    const base=only?[only]:fallback?(popular.length?popular:ordinary).slice(0,10):eligible;
    const options=only?base:[...new Set([...base,...exclusive])];
    const pool=manual?[manual,...(only?[]:options.filter(c=>c.compId!==manual.compId&&c.compId!==manual.archive?.id))]:options;
    // Maintain the reference frequencies of the whole patch when scoring a small pool.
    const rows=engine.rank(data,b,{pool,auto:!manual&&!only&&!observing(b)});
    const active=!!(b.round||b.units?.length||b.shop?.length||b.items?.length||b.augments?.length);
    for(const r of rows){
      const c=r.c;
      r.exclusive=qualifies(c,b);
      if(manual||only||!active)continue;
      // In a fragile position favour a board that can be fielded now.
      const fragile=b.economy?.hp!=null&&b.economy.hp<=35;
      const cash=b.economy?.gold;
      const completion=r.matched.length/Math.max(1,engine.playable(c).length);
      const costly=r.missing.filter(h=>h.price>=4).length;
      const experience=memory(c);
      r.score+=Math.max(-.13,Math.min(.13,experience))+(r.exclusive?.48:0)+
        (fragile?.24*completion:0)-(fragile&&cash!=null&&cash<25?Math.min(.16,costly*.035):0)+
        (r.offer?.budget&&r.offer.targets.some(h=>h.isCarry||engine.hasMerge(h))?.045:0);
    }
    if(manual){
      rows.sort((a,z)=>Number(z.c===manual)-Number(a.c===manual));
    }else if(active){
      const preference=new Map(selected.map((c,i)=>[c.compId,i]));
      for(const r of rows)r.mainPriority=preference.has(r.c.compId)?preference.get(r.c.compId):Infinity;
      rows.sort((a,z)=>z.score-a.score);
      // Compare with the strongest direction, not each neighbour in turn.
      // Otherwise three near ties can promote a much weaker third choice.
      const best=rows[0],within=rows.filter(r=>best.score-r.score<.05&&Number.isFinite(r.mainPriority));
      if(within.length>1){
        const slots=within.map(r=>rows.indexOf(r));
        within.sort((a,z)=>a.mainPriority-z.mainPriority);
        slots.forEach((i,n)=>{rows[i]=within[n];});
      }
      const i=rows.findIndex(r=>r.c.compId===prior);
      if(i>0&&(observing(b)||best.score-rows[i].score<.065&&!best.exclusive))rows.unshift(...rows.splice(i,1));
    }else if(fallback&&!manual)rows.sort((a,z)=>byPick(a.c,z.c));
    else if(!manual&&!only)rows.sort((a,z)=>pool.indexOf(a.c)-pool.indexOf(z.c));
    return {rows,only,fallback,eligible};
  }
  let state={entries:[],fixed:''},key='',previous='';
  function read(){
    const next='buddyMains1:'+db.set;
    if(next===key)return;
    key=next;previous='';
    let raw;
    try{raw=JSON.parse(localStorage.getItem(key));}catch{}
    state={entries:Array.isArray(raw?.entries)?raw.entries.filter(e=>typeof e?.id==='string'&&typeof e.list==='string'):[],fixed:typeof raw?.fixed==='string'?raw.fixed:''};
  }
  const entries=()=>state.entries.flatMap(e=>{
    const c=Lineup.find(e.id);
    if(!c||c.compId==='imported'||(c.archive?!c.archive.carry:stamp(c)!==e.list))return [];
    return [c];
  });
  const has=c=>!!c&&state.entries.some(e=>e.id===c.compId&&(c.archive||stamp(c)===e.list));
  const pinned=c=>has(c)&&state.fixed===c.compId;
  function change(id,kind,el){
    const c=Lineup.find(id),exists=has(c);
    if(kind!=='remove'&&(!c||id==='imported'))return;
    if(kind!=='remove'&&c?.archive&&!c.archive.carry&&!exists){toast('请先编辑这套阵容，点头像选主 C');return;}
    const next={...state,entries:state.entries.filter(e=>e.id!==id)};
    if(kind==='fix'){
      if(!exists||special(c))return;
      next.entries=state.entries;next.fixed=pinned(c)?'':id;
    }else if(kind==='toggle'&&!exists){
      next.entries.push({id,list:stamp(c)});
      if(next.fixed===id)next.fixed='';
    }else if(next.fixed===id)next.fixed='';
    try{localStorage.setItem(key,JSON.stringify(next));}catch{toast('主玩阵容保存失败，请检查本机存储空间');return;}
    state=next;previous='';
    if(kind==='remove')return;
    const mark=LiveDesk.remember(el);
    renderList(boardNow());
    LiveDesk.restore(mark);
    if(kind==='fix'?next.fixed:!exists)Motion.reward(kind==='fix'?'mainFix':'mainToggle',id,mark?.point);
    toast(kind==='fix'?(next.fixed?'只玩 · '+c.name:'已恢复自动选阵'):exists?'已从主玩阵容移除':'已加入主玩阵容 · '+c.name);
    // A roster save may also lock the team. Let the caller pick one cue.
    if(kind==='fix')return next.fixed?'lock':'release';
    return exists?'release':'main';
  }
  // The previous provider stored only a sorted roster and an ID. Equal
  // rosters can still differ in carry, items, conditions and strategy.
  function replacements(data,saved){
    if(data.provider!=='datatft'||!saved.entries.length)return [];
    const listed=new Set(saved.entries.map(e=>e.id));
    const current=new Set(data.comps.map(c=>c.compId));
    const valid=new Set(data.heroes.map(h=>h.id));
    const guides=new Map();
    for(const c of data.comps){
      if(c.kind!=='guide'||c.archive||c.imported||c.heroes.some(h=>h.heroType))continue;
      const signature=stamp(c);
      // If there are two interpretations, let the player choose in the library.
      guides.set(signature,guides.has(signature)?null:c);
    }
    const offers=[];
    for(const e of saved.entries){
      if(!/^\d{1,12}$/.test(e.id)||current.has(e.id)||!guides.has(e.list))continue;
      const candidate=guides.get(e.list),fixed=saved.fixed===e.id;
      if(!candidate||listed.has(candidate.compId)||fixed&&special(candidate))continue;
      const ids=e.list.split(',');
      if(ids.length<2||new Set(ids).size!==ids.length||ids.some(id=>!valid.has(id)))continue;
      if(saved.entries.filter(other=>other.id===e.id||
        /^\d{1,12}$/.test(other.id)&&!current.has(other.id)&&other.list===e.list).length!==1)continue;
      offers.push({entry:e,candidate,fixed});
    }
    return offers;
  }
  function pending(count){
    if(!count)return '';
    const offers=replacements(db,state);
    if(!offers.length)return '<p class="smallnote">'+count+' 套旧主玩暂不参与选阵。可在阵容库重新选择。</p>';
    return '<details class="mainUpdates"><summary>'+icon('swap')+
      '<span>'+count+' 套旧主玩待核对</span><small>'+offers.length+' 套名单一致</small>'+icon('arrow')+'</summary>'+
      '<p>确认替换后保留原顺序。'+(count>offers.length?'另有 '+(count-offers.length)+' 套未匹配，可到阵容库重新选择。':'')+'</p>'+
      offers.map(({entry,candidate:c,fixed})=>{
        const hero=engine.playable(c).find(h=>h.isCarry);
        const desc=[fixed?'原来已固定':'',hero?'主 C '+hero.heroName:'',special(c)?'专属强化「'+requirements(c)+'」':''].filter(Boolean);
        const caption=fixed?'替换并固定':'替换主玩';
        return '<div class="mainUpdate"><div><b>'+esc(c.name)+'</b><small>'+esc(desc.join(' · '))+'</small></div>'+
          action('detail','book','核对新版阵容 · '+c.name,c.compId,'text',null,'看详情')+
          Actions.button('class="outline" data-do="replaceMain" data-old="'+esc(entry.id)+'" data-id="'+esc(c.compId)+'"',
            'swap',caption+' · '+c.name,null,caption)+'</div>';
      }).join('')+'</details>';
  }
  function replaceMain(el){
    if(tab!=='live'||!el.isConnected||!el.closest('#teamShelf:popover-open .mainUpdates[open]')||
      key!=='buddyMains1:'+db.set)return;
    const offer=replacements(db,state).find(o=>o.entry.id===el.dataset.old&&o.candidate.compId===el.dataset.id);
    if(!offer)return;
    const {entry,candidate:c,fixed}=offer;
    const next={entries:state.entries.map(e=>e===entry?{...e,id:c.compId}:e),fixed:fixed?c.compId:state.fixed};
    try{localStorage.setItem(key,JSON.stringify(next));}catch{toast('主玩阵容保存失败，请检查本机存储空间');return;}
    const mark=LiveDesk.remember(el);
    state=next;previous='';
    renderList(boardNow());
    if(mark)LiveDesk.restore({...mark,action:'mainToggle'},true);
    toast('已替换主玩 · '+c.name+(fixed?'，沿用原来的固定选择':''));
    return 'main';
  }
  function button(c){
    if(!c||c.compId==='imported')return '';
    const on=has(c);
    const caption=on?'移除主玩':'加入主玩';
    return Actions.button('class="mainToggle '+(on?'chosen':'')+'" data-do="mainToggle" data-id="'+esc(c.compId)+'" aria-pressed="'+on+'"',
      on?'mainRemove':'mainAdd',caption+'阵容 · '+c.name,null,caption);
  }
  function orderButtons(c){
    if(!has(c))return '';
    const active=entries(),i=active.findIndex(a=>a.compId===c.compId);
    if(i<0)return '';
    const n=active.length;
    return '<span class="mainOrder" aria-label="主玩优先级 '+(i+1)+'">'+
      '<b aria-hidden="true">'+(i+1)+'</b>'+
      Actions.button('class="mainMove up" data-do="mainMove" data-id="'+esc(c.compId)+'" data-dir="-1"'+(i===0?' disabled':'')+'','arrowDown','主玩优先级上移')+
      Actions.button('class="mainMove" data-do="mainMove" data-id="'+esc(c.compId)+'" data-dir="1"'+(i===n-1?' disabled':'')+'','arrowDown','主玩优先级下移')+
      '</span>';
  }
  function move(id,delta,el){
    if(tab!=='live'||!el?.closest('#teamShelf:popover-open'))return;
    read();
    const active=entries().map(c=>c.compId),at=active.indexOf(id);
    if(at<0||Math.abs(delta)!==1||!active[at+delta])return;
    const sorted=state.entries.slice();
    // Unavailable entries stay dormant and never create gaps in the priority list.
    const i=sorted.findIndex(e=>e.id===id),j=sorted.findIndex(e=>e.id===active[at+delta]);
    [sorted[i],sorted[j]]=[sorted[j],sorted[i]];
    const next={...state,entries:sorted};
    try{localStorage.setItem(key,JSON.stringify(next));}catch{toast('主玩顺序保存失败，请检查本机存储空间');return;}
    const mark=LiveDesk.remember(el);
    state=next;previous='';renderList(boardNow());
    LiveDesk.restore(mark,true);
    const order=$$('.mainOrder').find(item=>item.querySelector('button')?.dataset.id===id);
    if(order&&Motion.point(order))Motion.pulse(order.querySelector('b'));
  }
  function fixButton(c){
    if(!has(c)||special(c))return '';
    return Actions.button('class="mainFix" data-do="mainFix" data-id="'+esc(c.compId)+'" aria-pressed="'+pinned(c)+'"',
      pinned(c)?'unlock':'lock',pinned(c)?'恢复自动选阵':'只玩这一套 · 跨局保留',null,pinned(c)?'取消固定':'固定主玩');
  }
  function rank(b,remember=true){
    const selected=entries(),manual=b.lock&&Lineup.find(b.lock);
    const plan=decide(db,b,selected,state.fixed,manual,previous,c=>Notebook.bias(c,b));
    if(remember&&!manual&&!observing(b)&&b.round&&live&&source==='live'&&Coach.matchReady())previous=plan.rows[0]?.c.compId||'';
    const choices=plan.rows.map(r=>r.c);
    const rest=selected.filter(c=>!choices.includes(c)&&!(manual?.archive&&manual.archive.id===c.compId));
    plan.visible=plan.rows.concat(rest.length?Engine.rank(db,b,{pool:rest}):[]);
    plan.selected=selected;
    plan.unavailable=state.entries.length-selected.length;
    return plan;
  }
  return {read,entries,rank,change,move,button,replacements,pending,replaceMain,orderButtons,fixButton,pinned,has,decide,special,qualifies,stamp,reset(){previous='';},get fixed(){return state.fixed;}};
})();
if(typeof module==='object')module.exports=Mains;
