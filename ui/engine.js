// Shared by the Windows app and deterministic offline tests.
(function (root) {
  'use strict';
  const unique = a => [...new Set(a)];
  const playable = c => c.heroes.filter(h=>!h.heroType);
  const core = h => h.isCarry || h.isCore || h.isSubCarry;
  const clamp = x => Math.min(1, Math.max(0,x));
  // A shop sighting affects the match even when the player cannot buy the card.
  // Alternatives are priced separately. Recommend at most one purchase per frame.
  function shopOffer(cards,gold){
    if(!cards.length)return null;
    const priced=cards.filter(h=>Number.isInteger(h.price)&&h.price>0);
    if(!Number.isInteger(gold)||!priced.length){
      return {targets:cards.slice(0,3),title:'商店来牌',focus:'商店有 '+cards[0].heroName,detail:'核对金币和费用后再买。'};
    }
    const options=priced.filter(h=>h.price<=gold);
    if(!options.length){
      const first=priced.reduce((a,b)=>a.price<=b.price?a:b);
      const gap=first.price-gold;
      return {targets:[first],title:'金币不足',focus:first.heroName+'还差 '+gap+' 金',detail:'还差 '+gap+' 金，先存钱。'};
    }
    const first=options[0],left=gold-first.price;
    const interest=n=>Math.min(5,Math.floor(n/10));
    const loss=interest(gold)-interest(left);
    const focus=loss?'买'+first.heroName+'会少 '+loss+' 金利息':'先拿 '+first.heroName;
    const detail='买'+first.heroName+'后剩 '+left+' 金，'+(loss?'少 '+loss+' 金利息。':'利息不变。');
    return {targets:options.slice(0,3),title:options.length>1?'商店可选':'商店可拿',focus,detail};
  }
  function gear(c,inventory,items) {
    const pool=inventory.slice(),pairs=[];
    for(const e of c.equips||[]){
      const item=items[e.equipId];if(!item)continue;
      const i=pool.indexOf(item.id);
      if(i>=0){pool.splice(i,1);pairs.push({...e,type:'owned'});continue;}
      const recipe=[item.synthesis1,item.synthesis2];
      if(recipe.some(v=>!v||v==='0'))continue;
      const temp=pool.slice();
      const need=recipe.filter(k=>{const i=temp.indexOf(k);if(i<0)return true;temp.splice(i,1);return false;});
      if(!need.length){pool.splice(0,pool.length,...temp);pairs.push({...e,type:'craft',recipe});}
      else if(need.length===1)pairs.push({...e,type:'part',recipe,need:need[0]});
    }
    return pairs;
  }
  function age(round,observed){
    const index=s=>{const m=/^(\d+)-(\d+)$/.exec(s||'');return m?+m[1]*7+(+m[2]):null;};
    const a=index(round),b=index(observed);
    return a==null||b==null?0:Math.max(0,a-b);
  }
  function competition(c,opponents,round){
    const carry=playable(c).find(h=>h.isCarry);
    const priority=playable(c).filter(core).map(h=>h.heroId);
    return (opponents||[]).filter(Boolean).flatMap(r=>{
      const shared=carry&&r.units?.includes(carry.heroId);
      const same=r.id===c.compId;
      const overlap=priority.filter(id=>r.units?.includes(id)).length;
      const elapsed=age(round,r.observed);
      if(!same&&!shared||elapsed>=7)return [];
      const confidence=!r.inferred||shared&&overlap>=2?1:shared?.65:.35;
      return [{...r,pressure:confidence*(elapsed>=4?.4:1),shared:!!shared}];
    });
  }

  // Do not equate having a trait with owning every champion that provides it.
  // The roster's printed thresholds also distinguish "6 护卫" from splash traits.
  function rank(db,board,options={}) {
    const have = new Set(board.units || []);
    const shop = new Set(board.shop || []);
    const observed = Object.entries(board.traits || {});
    const hasBoard = !!(have.size || observed.length);
    const pool = db.comps.filter(c => !options.codesOnly || c.gameCode || c.compId===board.lock);
    if(options.target?.imported&&board.lock===options.target.compId)pool.push(options.target);
    const items = board.items?.length?Object.fromEntries(db.items.map(i=>[i.id,i])):{};
    const count = (f) => Math.max(1,db.comps.filter(f).length);
    const frequency = Object.fromEntries(observed.map(([name])=>[name,count(c=>c.traits.some(t=>t.name===name))]));
    const results = pool.map(c=>{
      const units=playable(c);
      const matched=units.filter(h=>have.has(h.heroId));
      const buying=units.filter(h=>!have.has(h.heroId) && shop.has(h.heroId));
      const missing=units.filter(h=>!have.has(h.heroId)).sort((a,b)=>
        Number(core(b))-Number(core(a)) || Number(shop.has(b.heroId))-Number(shop.has(a.heroId)) ||
        Number(b.isCarry)-Number(a.isCarry) || a.price-b.price);
      const overlap=[];
      let traitMatch=0,traitTotal=0;
      for (const [name,n] of observed) {
        const trait=c.traits.find(t=>t.name===name);
        const weight=(n===0 ? 1.45 : Math.min(n,6))*(1+Math.log(db.comps.length/frequency[name])*.46);
        traitTotal+=weight;
        if(!trait)continue;
        const target=trait.num || 1;
        const coverage=n ? Math.min(1,target/n) : 1;
        const factor=.69+.31*Math.min(target/5,1);
        traitMatch+=weight*factor*coverage;
        overlap.push({name,n,target,weight:weight*factor*coverage});
      }
      overlap.sort((a,b)=>b.weight-a.weight);
      const pick=matched.reduce((sum,h)=>sum+(h.isCarry?1.64:core(h)?1.36:1),0);
      const ownedScore=have.size ? .64*matched.length/have.size+.36*clamp(pick/Math.min(have.size*1.42,units.length)) : 0;
      const matchT=traitTotal ? traitMatch/traitTotal : 0;
      const w=have.size && traitTotal ? Math.min(.76,.42+.085*have.size) : (have.size ? 1 : 0);
      const fit=ownedScore*w+matchT*(1-w);
      const reliability=c.sampleCount/(c.sampleCount+120);
      const stats=clamp(.5+reliability*((c.top4Rate-50)/42+(4.5-c.avgPlacement)*.24));
      const shopScore=Math.min(1,buying.reduce((s,h)=>s+(core(h)?.53:.25),0));
      const contested=competition(c,board.rivals,board.round);
      const pressure=contested.reduce((n,r)=>n+r.pressure,0);
      const gears=board.items?.length?gear(c,board.items,items):[];
      const good=gears.filter(e=>e.type!=='part').length;
      const selected=board.augments||[];
      const required=c.conditions.filter(t=>!selected.includes(String(t.value)));
      const common=selected.filter(id=>c.augments?.includes(db.hex[id]));
      const discount=(c.sampleCount<50?.05:0)+(required.length?.085:0);
      let score=hasBoard ? fit*.76+stats*.16+shopScore*.08-discount : stats-discount;
      if(hasBoard && !overlap.length && !matched.length)score-=.3;
      score+=Math.min(.21,good*.079+(gears.length>good?.021:0))+
        .072*common.length+.17*(c.conditions.length-required.length)-Math.min(.32,.1*pressure+(pressure>=2?.04:0));
      if(board.goal==='win')score+=clamp(c.topRate/35)*.105;
      if(board.goal==='safe')score+=clamp((c.top4Rate-40)/25)*.09+Math.min(.06,pick*.014);
      const gate=board.tasks?.[units.find(h=>h.isCarry)?.heroId];
      if(hasBoard&&gate&&!gate.ready){
        if(gate.low)score-=Math.min(.08,(gate.min-gate.level)*.02);
        if(gate.deadline)score-=.12;
      }
      if(units.some(h=>board.tasks?.[h.heroId]?.blocked))score-=.35;
      if(board.lock===c.compId)score+=4;
      return {c,matched,buying,offer:shopOffer(buying,board.economy?.gold),missing,overlap,score,hasBoard,fit,gears,contested,pressure,common,required};
    });
    return results.sort((a,b)=>{
      if(options.sort==='top4') return b.c.top4Rate-a.c.top4Rate || b.c.sampleCount-a.c.sampleCount;
      if(options.sort==='win') return b.c.topRate-a.c.topRate || b.c.sampleCount-a.c.sampleCount;
      if(options.sort==='sample') return b.c.sampleCount-a.c.sampleCount;
      const pinned=board.lock?Number(b.c.compId===board.lock)-Number(a.c.compId===board.lock):0;
      return pinned || b.score-a.score || b.c.sampleCount-a.c.sampleCount;
    });
  }

  // Suppress a short missing-frame flicker. Expire the board after sustained loss.
  function stabilize(state,frame,now) {
    if(!frame?.match) return state && now-state.time<6800 ? {...state,held:true} : null;
    const board={...frame,units:unique(frame.units || []),shop:unique(frame.shop || []),traits:{...frame.traits}};
    if(state && now-state.time<5000) {
      for(const t of Object.keys(board.traits)) {
        if(!board.traits[t] && state.board.traits[t] && now-(state.countTime[t]||0)<4300) board.traits[t]=state.board.traits[t];
      }
    }
    const countTime={};
    for(const [t,n] of Object.entries(frame.traits)) countTime[t]=n?now:state?.countTime[t]||0;
    return {board,time:now,countTime,held:false};
  }
  function choose(db,b,r,ids){
    return ids.map((id,i)=>{
      const a=db.augments?.find(h=>h.id===id),name=db.hex[id];
      if(!name||!r)return null;
      const why=[],d=a?.descText||'',hp=b.economy?.hp,lvl=b.economy?.level;
      let score=0;
      if(r.c.conditions.some(t=>String(t.value)===id)){score+=100;why.push('目标阵容需要');}
      if(r.c.augments?.includes(name)){score+=33;why.push('该阵容常用');}
      const members=playable(r.c).map(h=>h.heroName);
      const trait=r.c.traits.find(t=>name.includes(t.name)||d.includes('【'+t.name+'】'));
      if(trait){score+=24;why.push('契合'+trait.name);}
      if(members.some(n=>n.length>=2&&name.includes(n))){score+=22;why.push('核心弈子相关');}
      if(/金币|经验值|免费.*刷新|利息/.test(d)){
        const early=(lvl??6)<7&&(hp??70)>40;
        score+=early?15:4;why.push(early?'前期补经济':'提供经济');
      }
      if(/装备|散件|神器/.test(d)){score+=b.items?.length>=4?5:13;why.push('补充装备');}
      if(/伤害|攻速|攻击|护盾|生命值|法术|治疗/.test(d)){
        const low=hp!=null&&hp<42;score+=low?23:10;why.push(low?'低血量优先战力':'补战力');
      }
      return {id,i,name,score,why:why.join(' · ')||'暂无明显关联',desc:d};
    }).filter(Boolean).sort((a,b)=>b.score-a.score||a.i-b.i);
  }
  function transition(db,b,r){
    const n=b.economy?.level;
    if(!n||!r)return null;
    const stage=r.c.steps?.find(s=>s.peopleNum===n);
    const matches=(stage?.builds||[]).map(p=>{
      const ids=p.heroes.map(h=>h.heroBaseId);
      const have=ids.filter(id=>b.units.includes(id));
      const need=ids.filter(id=>!have.includes(id)).sort((a,c)=>Number(b.shop.includes(c))-Number(b.shop.includes(a)));
      const value=have.length*2+need.filter(id=>b.shop.includes(id)).length*.6+Math.log(1+Number(p.sampleCount||0))*.1;
      return {value,need,have,ids,n,sample:p.sampleCount,build:p.heroes};
    });
    return matches.sort((a,b)=>b.value-a.value)[0]||null;
  }
  // A missing portrait isn't evidence that a held unit needs more copies.
  function recruits(db,b,r,review){
    const team=playable(r.c),targets=[];
    for(const h of team){
      const id=h.heroId,held=b.units.includes(id);
      if(b.tasks?.[id]?.blocked)continue;
      const stars=(b.pieces||[]).filter(p=>p[0]===id&&p[2]>0).map(p=>p[2]);
      if(held&&(!stars.length||Math.max(...stars)>=(h.heroStarNum===3?3:2)))continue;
      targets.push({...h,role:held?'升星':h.isCarry?'主力':core(h)?'核心':'补阵'});
    }
    for(const id of review?.need||[]){
      if(team.some(h=>h.heroId===id)||b.tasks?.[id]?.blocked||b.units.includes(id))continue;
      const h=db.heroes?.find(h=>h.id===id);
      if(h)targets.push({heroId:id,heroName:h.name,price:h.price,role:'过渡'});
    }
    const priority=h=>(Number(!!core(h))*8+Number(h.role==='升星')*4+Number(review?.ids.includes(h.heroId)||false)*2+Number(!!h.isCarry));
    return targets.sort((a,c)=>priority(c)-priority(a)||a.price-c.price);
  }
  // An advisory never changes the selected comp. Require both a risk and a credible alternative.
  function reconsider(b,r,rows){
    if(!b.lock||r.c.compId!==b.lock||b.combat||b.rolling||b.choices?.some(Boolean))return null;
    const carry=playable(r.c).find(h=>h.isCarry)?.heroId;
    if(!carry)return null;
    const gate=b.tasks?.[carry],settled=b.units.includes(carry)&&(b.pieces||[]).some(p=>p[0]===carry&&p[2]>=2);
    const {hp,level}=b.economy||{};
    const urgent=hp!=null&&hp<=35&&level>=7&&!b.units.includes(carry);
    const why=gate?.blocked?'主力互斥':gate?.deadline&&!gate.ready?'选秀已过，主力未解锁':
      !settled&&r.pressure>=1.5?'已记录 '+r.contested.length+' 家可能同行':urgent?'血量低，主力未到':'';
    if(!why)return null;
    for(const x of rows.slice(1,5)){
      const units=playable(x.c),alt=units.find(h=>h.isCarry)?.heroId;
      if(!alt||alt===carry||x.pressure>=.5||x.required.length||units.some(h=>b.tasks?.[h.heroId]?.blocked))continue;
      if(b.tasks?.[alt]&&!b.tasks[alt].ready)continue;
      const gear=x.gears.some(g=>g.type!=='part');
      if(!x.matched.length&&!gear)continue;
      if(!gate?.blocked&&!gate?.deadline&&x.matched.length<r.matched.length-1)continue;
      if(urgent&&(!b.units.includes(alt)||x.matched.length<r.matched.length+2))continue;
      const keeps=x.matched.length?'可沿用 '+x.matched.length+' 枚弈子':'能复用装备';
      return {id:x.c.compId,name:x.c.name,reason:why+'，'+keeps};
    }
    return null;
  }
  // Recompute at each observed turn. Do not assume future rolls, income or wins.
  function route(b,r,rows){
    const {gold,level,hp,xp}=b.economy||{};
    const core=playable(r.c).find(h=>h.isCarry)||playable(r.c)[0];
    const chase=playable(r.c).filter(h=>h.heroStarNum===3&&h.price<=3);
    const target=chase.length?Math.max(5,Math.min(...chase.map(h=>h.price))+4):core.price>=5?9:8;
    const low=hp!=null&&hp<=35,gate=b.tasks?.[core.heroId];
    const floor=gold==null?null:Math.min(low?10:50,Math.floor(gold/10)*10);
    const cost=xp&&xp[1]>xp[0]&&xp[1]<=200?4*Math.ceil((xp[1]-xp[0])/4):null;
    const missing=r.missing.find(h=>h.isCarry)||r.missing[0];
    const rolls=gold==null?null:Math.floor(Math.max(0,gold-floor-(missing?.price||0))/2);
    const pivot=!b.lock&&r.pressure>=1.5&&rows.slice(1).find(x=>x.pressure<.6&&!x.required.length&&
      !playable(x.c).some(h=>b.tasks?.[h.heroId]?.blocked)&&(x.matched.length||x.gears.some(g=>g.type!=='part')));
    const next=gate&&!gate.ready?gate.blocked?'主力互斥，先用过渡牌':gate.next||gate.note:
      low?'先补两星前排，稳血后停搜':level!=null&&level<target?
      (cost==null?'先攒钱升人口':'升一级约 '+cost+' 金')+' · 目标 '+target+' 级':
      rolls==null?'看金币再决定搜牌次数':rolls?'留买牌钱，最多 D '+rolls+' 次':'攒钱，先不 D';
    const later=pivot?'仍有同行，考虑 '+pivot.c.name:r.pressure>=1.5?'主力两星就停，避免硬追三':
      gate&&!gate.ready?'解锁后再搜主力':chase.length?'来牌顺再追三，同行多就停':'主力两星后再升人口';
    return {target,floor,rolls,cost,next,later,pivot:pivot?.c?.compId||''};
  }
  // Candidate hints use remaining *field* trait counts. Bench copies never
  // consume a trait. Do not promote an inferred hint to a held unit.
  function possible(heroes,b){
    const traits=b.traits||{};
    if(Object.keys(traits).length<2)return [];
    const active=new Set((b.pieces||[]).filter(p=>p[0]&&p[1]==null).map(p=>p[0]));
    const remaining={...traits};
    for(const h of heroes)if(active.has(h.id))for(const t of h.traits){
      if(traits[t]>0)remaining[t]=Math.max(0,remaining[t]-1);
    }
    return heroes.filter(h=>!b.units.includes(h.id)&&!b.tasks?.[h.id]?.blocked&&h.traits.length>=2&&
      h.traits.every(t=>t in traits&&(!traits[t]||remaining[t]>0)))
      .map(h=>({h,score:h.traits.reduce((n,t)=>n+(remaining[t]>0?1+1/remaining[t]:.3),0)}))
      .sort((a,b)=>b.score-a.score).slice(0,5).map(row=>row.h);
  }
  // Mirror data::share_texts for direct pastes into the import field.
  function shareId(token){
    if(!/^[A-Za-z0-9+/]{40}$/.test(token))return false;
    try{return /^\d{30}$/.test(atob(token));}catch{return false;}
  }
  function splitShares(raw){
    if(!raw||raw.length>12288)return [];
    const s=raw.replace(/[\u200b\ufeff\u2060]/g,'').replaceAll('＃','#');
    const marks=[...s.matchAll(/【阵容码】|〖阵容码〗/g)];
    if(!marks.length||marks.length>8)return [];
    const result=[];
    for(const [i,m] of marks.entries()){
      const block=s.slice(m.index+m[0].length,marks[i+1]?.index).trimStart();
      const match=block.match(/^#([^#]*)#\s*([A-Za-z0-9+/=_-]+)/);
      if(!match)return [];
      const title=match[1].replace(/[\r\n]/g,'').trim();
      let token=match[2],joined=token,rest=block.slice(match[0].length);
      while(joined.length<40){
        const part=rest.match(/^\s+([A-Za-z0-9+/=_-]+)/);
        if(!part)break;
        joined+=part[1];
        rest=rest.slice(part[0].length);
      }
      if(shareId(joined))token=joined;
      if([...title].length>100||token.length<8||token.length>200)return [];
      result.push(m[0]+'#'+title+'#'+token);
    }
    return result;
  }
  // Share payloads identify a remote lineup. Titles are editable and never identify a team.
  function resolveCode(raw,db){
    const s=raw.trim(),found=splitShares(s);
    if(found.length>1)return {error:'请选择一套阵容'};
    const token=found[0]?.split('#').at(-1)||(/^[A-Za-z0-9+/=_-]{8,200}$/.test(s)?s:'');
    if(!token)return {error:'请粘贴完整阵容码'};
    const options=db.comps.filter(c=>c.gameCode?.split('#').at(-1)===token);
    if(options.length===1)return {team:options[0]};
    if(options.length>1)return {error:'阵容库有重复编码，请先更新数据'};
    if(found.length&&shareId(token))return {code:found[0]};
    return {error:'请核对完整的游戏分享码'};
  }
  function customTeam(code,raw,db){
    const words=raw.trim().split(/[\s,，、;；]+/).filter(Boolean);
    if(words.length<2||words.length>12)return {error:'填入 2 至 12 名弈子，主 C 放第一位'};
    const heroes=[],counts=new Map();
    for(const word of words){
      const exact=db.heroes.filter(h=>h.name===word);
      const matches=exact.length?exact:db.heroes.filter(h=>[h.baseName,...(h.aliases||[])].some(a=>a&&a.toLowerCase()===word.toLowerCase()));
      const h=matches[0];
      if(matches.length!==1)return {error:'请核对本赛季弈子名或形态 · '+word};
      if(heroes.some(u=>u.heroId===h.id))return {error:'重复弈子 · '+h.name};
      for(const name of h.traits)counts.set(name,(counts.get(name)||0)+1);
      heroes.push({heroId:h.id,heroName:h.name,price:h.price,isCarry:!heroes.length,isCore:!heroes.length,heroType:0});
    }
    const traits=Array.from(counts,([name,num])=>({name,num})).sort((a,b)=>b.num-a.num);
    return {team:{imported:true,compId:'imported',name:heroes[0].heroName+' · 自选',gameCode:code,
      heroes,traits,conditions:[],steps:[],augments:[],equips:[],sampleCount:0,tier:'',top4Rate:null,topRate:null,avgPlacement:null}};
  }
  const api={splitShares,resolveCode,customTeam,recruits,reconsider,possible,route,age,rank,stabilize,playable,core,unique,gear,choose,transition,competition,shopOffer};
  if(typeof module!=='undefined' && module.exports) module.exports=api;
  else root.Engine=api;
})(globalThis);
