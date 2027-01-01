'use strict';
// Local projections only. A projected board is never an observation, a purchase
// or proof of an unlock. All calculations use the current season catalogue.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const Rules=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const catalogs=new WeakMap();
  function catalog(db){
    if(!catalogs.has(db)){
      const cards=Object.fromEntries(db.heroes.map(h=>[h.id,h]));
      // A solo trait neither advances the mission nor needs a second card in the lookup.
      const tiers=db.traits.map(t=>({name:t.name,steps:Rules.tiers(t.numList)}))
        .filter(t=>(t.steps[0]>1||t.steps.length>1)&&Rules.traitWeight(db,t.name)>0);
      const effects={};
      for(const h of db.heroes)effects[h.id]=tiers.flatMap((t,i)=>h.traits?.includes(t.name)?[i]:[]);
      catalogs.set(db,{cards,tiers,effects});
    }
    return catalogs.get(db);
  }
  function counts(db,ids,stars){
    const {tiers,effects}=catalog(db),out=new Int16Array(tiers.length);
    for(const id of new Set(ids))for(const k of effects[id]||[])
      out[k]+=Rules.traitWeight(db,tiers[k].name,stars[id]||1);
    return out;
  }
  const active=(tiers,values)=>tiers.filter((t,k)=>values[k]>=t.steps[0]).map(t=>t.name);
  // The public counter is used by Smeech and the verified nine-trait boards.
  function activeTraits(db,ids,stars={}){
    return active(catalog(db).tiers,counts(db,ids,stars));
  }
  // A spare copy never becomes a second contributor or a swap endpoint.
  // Unknown positions still occupy space, including on a full bench.
  function roster(db,b){
    const {cards}=catalog(db),field=[],bench=[],stars={},slots={},fixed=new Set();
    const pieces=b.pieces||[],level=b.economy?.level;
    let clean=true;
    for(const p of pieces){
      const [id,slot]=p,star=E.verifiedStar(p,b);
      if(!star&&slot==null)clean=false;
      if(!cards[id]||b.tasks?.[id]?.blocked||!star&&(slot!=null||!E.verifiedPosition(p,b))){
        if(slot==null)clean=false;
        continue;
      }
      const copies=pieces.some(q=>q!==p&&q[0]===id);
      if(slot==null){
        if(copies)fixed.add(id);
        if(!field.includes(id))field.push(id);
        else clean=false;
        // An identified position with an unknown star contributes a lower
        // bound for the counter only. No transfer is possible until verified.
        stars[id]=Math.max(stars[id]||0,star||0);
      }else if(!copies){
        bench.push(id);slots[id]=slot;stars[id]=star;
      }
    }
    const occupied=pieces.filter(p=>p[1]!=null).length;
    const safe=clean&&field.length>0&&Number.isInteger(level)&&field.length<=level&&level<=10&&occupied<=9&&
      !b.combat&&!b.rolling&&!b.draft&&!b.choices?.some(Boolean);
    return {field,bench,stars,slots,fixed,safe,level,cards,occupied,traits:ids=>activeTraits(db,ids,stars),
      change:(from,to)=>changes(delta(db,to,stars,counts(db,from,stars)))};
  }
  function delta(db,ids,stars,before){
    const {tiers,cards}=catalog(db),now=counts(db,ids,stars);
    const gain=[],lose=[],up=[],down=[],breakpoints=[];
    for(const [k,{name,steps}] of tiers.entries()){
      const a=steps.findLast(n=>before[k]>=n)||0,z=steps.findLast(n=>now[k]>=n)||0;
      if(a===z)continue;
      const partners=ids.filter(id=>cards[id].traits?.includes(name));
      breakpoints.push({name,was:before[k],now:now[k],better:a<z,partners,at:z||a});
      if(!a&&z)gain.push(name);
      else if(a&&!z)lose.push(name);
      else if(a<z)up.push(z+name);
      else if(a>z)down.push(name+'降至'+z);
    }
    return {gain,lose,up,down,breakpoints};
  }
  function changes(o){
    return [o.gain.length?'开'+o.gain.join('、'):'',o.up.length?'升至'+o.up.join('、'):'',
      o.lose.length?'暂失'+o.lose.join('、'):'',o.down.join('、')].filter(Boolean).join('，');
  }
  function rule(task){
    return task&&!task.ready&&!task.blocked&&(task.special||task.groups?.length&&task.target>0);
  }
  // A named task counts each matching unit once, even if it has both traits.
  function contribution(card,star,task){
    return task?.groups?.some(name=>card.traits?.includes(name))?(task.byStars?star:1):0;
  }
  // Reverse the same checked one-slot trials so a player can look up all
  // contributors for one trait. Never infer a new trait from the incoming
  // card alone, since a full board also loses the outgoing contribution.
  function collectTraits(groups,tiers,id,remove,diff,fit,score,offer){
    for(const point of diff.breakpoints){
      if(!point.better)continue;
      const {name,was}=point;
      let group=groups.get(name);
      if(!group){
        const next=tiers.find(t=>t.name===name).steps.find(n=>n>was);
        group={name,was,next,opening:diff.gain.includes(name),picks:new Map()};
        groups.set(name,group);
      }
      if(group.picks.get(id)?.score>=score)continue;
      group.picks.set(id,{id,source:offer.source,remove,fit,score,delta:changes(diff),cost:offer.cost});
    }
  }
  function byTrait(groups){
    return [...groups.values()].map(g=>({...g,picks:[...g.picks.values()].sort((a,z)=>z.score-a.score)}))
      .sort((a,z)=>Number(z.opening)-Number(a.opening)||
      a.picks[0].source-z.picks[0].source||z.picks[0].fit-a.picks[0].fit||a.picks[0].cost-z.picks[0].cost);
  }
  function analyze(db,b,c,review,watch,task,handOnly=false){
    if(db?.set!==19||b.rolling||b.combat||b.draft||b.choices?.some(Boolean))return;
    if(!rule(task))task=null;
    const r=roster(db,b),{field,bench,stars,cards,slots,level}=r;
    if(!field.length)return;
    const {tiers,effects}=catalog(db),base=counts(db,field,stars);
    const traits=active(tiers,base),nine=!!task?.special;
    const target=task?.target||0,unit=nine?'个羁绊':task?.byStars?'星':'人';
    const current=task&&!nine?field.reduce((n,id)=>n+contribution(cards[id],stars[id]||1,task),0):traits.length;
    const panel=task?.fromPanel&&!task.reading.stale?task.value:null;
    const required=task?.min||1,capacity=Math.max(required,level||0);
    const result={goal:task?.id,nine,target,current,unit,traits,panel,capacity,level,slots,stars,
      groups:task?.groups,needLevel:level<required?required:0,
      partial:!!task?.byStars&&field.some(id=>!stars[id]&&contribution(cards[id],1,task)),
      full:r.occupied>=9,options:[],safe:r.safe};
    if(!r.safe||nine&&level<7)return result;
    if(task&&(current>=target||panel>=target||panel!=null&&panel!==current)){
      result.conflict=panel!=null&&panel<target&&panel!==current;
      result.hold=!result.conflict&&level>=required;
      if(result.conflict)result.hint='任务栏 '+panel+'/'+target+'，棋盘估计 '+current+'，先核对再换人';
      else if(result.hold)result.hint='先保留场上阵容，等结算确认';
      return result;
    }
    const members=E.playable(c),team=new Set(members.map(h=>h.heroId));
    const wanted=new Set([...team,...(review?.ids||[])]);
    const pinned=new Set([...r.fixed,...(watch||[]),review?.carry,...members.filter(E.core).map(h=>h.heroId)]);
    if(nine)for(const id of ['5564','5567'])if(team.has(id))pinned.add(id);
    const drop=field.filter(id=>stars[id]<3&&!pinned.has(id));
    const owned=new Set([...b.units,...b.pieces.map(p=>p[0])]),shop=new Set(b.shop),gold=b.economy?.gold;
    const rates=E.shopRates(db,capacity);
    const pool=handOnly?[]:db.heroes.filter(h=>!owned.has(h.id)&&h.id!==task?.id&&h.price>0&&
      (shop.has(h.id)||rates?.[h.price-1]!==0)&&
      (!h.unlock||b.tasks?.[h.id]?.ready)&&!b.tasks?.[h.id]?.blocked&&
      (task&&!nine?contribution(h,1,task):effects[h.id].length));
    const held=bench.filter(id=>!task||nine||contribution(cards[id],stars[id],task));
    const space=capacity-field.length;
    const prepare=id=>({
      id,points:task&&!nine?contribution(cards[id],stars[id]||1,task):0,
      effects:effects[id],star:stars[id]||1,mask:effects[id].reduce((bits,k)=>bits|(1<<k),0),
      weight:(stars[id]||1)*3+cards[id].price+Number(wanted.has(id))*3+
        Number(nine&&['2551','1562'].includes(id))*6
    });
    const outgoing=drop.map(prepare),incoming=held.map(prepare),draws=pool.map(h=>prepare(h.id));
    // Mutate only this scratch counter while exploring the combinations. In
    // particular, a unit leaving can break the very trait the new one opens.
    const tally=base.slice();
    let total=traits.length,points=current,loss=0;
    function shift(x,d){
      points+=x.points*d;
      for(const k of x.effects){
        const t=tiers[k],min=t.steps[0],was=tally[k]>=min;
        tally[k]+=d*Rules.traitWeight(db,t.name,x.star);
        const change=Number(tally[k]>=min)-Number(was);
        total+=change;
        if(base[k]>=min)loss-=change;
      }
    }
    const adds=[],outs=[],best=new Map(),lookup=new Map();
    const choose=(from,n,sign,picked,visit,at=0,weight=0)=>{
      if(!n){visit(weight);return;}
      for(let i=at;i<=from.length-n;i++){
        const x=from[i];
        shift(x,sign);picked.push(x.id);
        choose(from,n-1,sign,picked,visit,i+1,weight+sign*x.weight);
        picked.pop();shift(x,-sign);
      }
    };
    function offer(a,z){
      const missing=a?z?[a.id,z.id]:[a.id]:[];
      const cost=missing.reduce((sum,id)=>sum+cards[id].price,0);
      const seen=missing.filter(id=>shop.has(id)).length;
      const shelf=seen>0&&seen===missing.length;
      const fits=r.occupied+missing.length<=9;
      const affordable=shelf&&fits&&!!E.shopCost(gold,cost,b.funds);
      const source=missing.length===0?0:affordable?1:shelf?2:3;
      return {missing,shelf,affordable,fits,cost,source,seen,fit:missing.filter(id=>wanted.has(id)).length,
        any:(a?.mask||0)|(z?.mask||0),both:(a?.mask||0)&(z?.mask||0),a,z};
    }
    const hand=offer();
    let floor=task?current+1:0,solved=false;
    function record(value,lost,weight,group,o){
      if(task&&value<floor)return;
      const complete=!!task&&value>=target;
      const n=adds.length+o.missing.length;
      let diff,ids;
      if(!task){
        if(value<traits.length)return;
        ids=field.filter(id=>!outs.includes(id)).concat(adds,o.missing);
        diff=delta(db,ids,stars,base);
        if(!diff.gain.length&&!diff.up.length)return;
      }
      const fit=group.fit+o.fit;
      // Complete routes first. Then minimize missing cards, source (bench,
      // payable shop, other shop, unseen), steps and broken traits, in order.
      const merit=task?Math.min(value,target):0;
      const relevance=task?0:(fit?50000:0)+(diff.gain.length*2+diff.up.length-lost*2-diff.down.length)*12000;
      const score=merit*1e7-o.missing.length*1e6-o.source*1e5-n*5000-lost*400+
        fit*80-o.cost*8+weight+Math.min(total,10)+o.seen*90+relevance;
      const key=o===hand?group:o;
      // The best swap for one incoming card may drop a partner needed for
      // another trait. Retain one valid swap per (trait, card) for the lookup.
      if(!task)collectTraits(lookup,tiers,adds[0]||o.missing[0],outs[0],diff,fit,score,o);
      if(best.get(key)?.score>=score)return;
      if(complete)solved=true;
      floor=merit;
      best.set(key,{score,value,complete,adds:[...adds],remove:[...outs],missing:o.missing,
        ids:ids||field.filter(id=>!outs.includes(id)).concat(adds,o.missing),
        shelf:o.shelf,affordable:o.affordable,fits:o.fits,cost:o.cost,source:o.source,fit,diff});
    }
    // One bit per countable S19 trait. Both projected draws are one-star,
    // so a threshold two away needs both of them. Check all offers against
    // each partial board without rebuilding the roster for every pairing.
    const bits=mask=>{
      let n=0;
      while(mask){mask&=mask-1;n++;}
      return n;
    };
    const maxTraits=draws.reduce((n,x)=>Math.max(n,x.effects.length),0);
    function evaluate(group,weight,offers,extra){
      if(!extra)return record(task&&!nine?points:total,loss,weight,group,hand);
      if(nine&&total+extra*maxTraits<floor)return;
      if(!nine||tiers.length>32){
        for(const o of offers){
          shift(o.a,1);if(o.z)shift(o.z,1);
          record(task&&!nine?points:total,loss,weight,group,o);
          shift(o.a,-1);if(o.z)shift(o.z,-1);
        }
        return;
      }
      let one=0,two=0,wasActive=0;
      for(let k=0;k<tiers.length;k++){
        const min=tiers[k].steps[0],gap=min-tally[k];
        if(gap===1)one|=1<<k;
        else if(gap===2&&extra===2)two|=1<<k;
        if(base[k]>=min)wasActive|=1<<k;
      }
      if(total+bits(one|two)<floor)return;
      for(const o of offers){
        const gained=one&o.any|two&o.both;
        const value=total+bits(gained);
        if(value>=floor)record(value,loss-bits(gained&wasActive),weight,group,o);
      }
    }
    // Exhaust the held subsets in order of moves. Only then consider draws.
    // Two missing pieces are a preview of up to three changes, never a buy.
    function search(extra,limit){
      const offers=[];
      if(extra===1)for(const a of draws)offers.push(offer(a));
      if(extra===2)for(let i=0;i<draws.length;i++)for(let j=i+1;j<draws.length;j++)
        offers.push(offer(draws[i],draws[j]));
      const max=Math.min(incoming.length+extra,drop.length+space,limit);
      for(let n=Math.max(1,extra);n<=max;n++){
        choose(incoming,n-extra,1,adds,a=>{
          const group={fit:adds.filter(id=>wanted.has(id)).length};
          choose(outgoing,Math.max(0,n-space),-1,outs,z=>evaluate(group,a+z,offers,extra));
        });
        if(solved&&!extra)break;
      }
    }
    search(0,task&&!handOnly?capacity:1);
    // When a draw is needed, keep a comparison with the best no-spend
    // board, even if the first four complete options all involve shop cards.
    let handBest;
    if(task&&!solved){
      for(const row of best.values())if(!handBest||row.score>handBest.score)handBest=row;
      result.heldMax=handBest?.value??current;
    }
    if(!handOnly&&!solved)search(1,task?capacity:1);
    if(!handOnly&&task&&!solved)search(2,3);
    const rows=[...best.values()].sort((a,z)=>z.score-a.score);
    // Keep alternative one-card finishes available to the native shop reader
    // across a reroll. They are watch targets only, never additional buys.
    if(nine)result.singles=rows.filter(o=>o.complete&&o.missing.length===1)
      .slice(0,12).map(o=>o.missing[0]);
    if(!task)result.byTrait=byTrait(lookup);
    const options=[];
    const describe=row=>{
      const {diff,...option}=row;
      Object.assign(option,diff||delta(db,row.ids,stars,base));
      option.delta=changes(option);
      return option;
    };
    for(const row of rows){
      if(options.length>=4)break;
      if(solved&&!row.complete)break;
      options.push(describe(row));
    }
    result.options=options;
    result.best=options[0];
    if(handBest&&!options.some(o=>o.ids===handBest.ids))result.hand=describe(handBest);
    const first=result.best;
    if(first){
      const label=id=>cards[id].name;
      const source=(where,ids)=>ids.length?where+' · '+ids.map(label).join('、'):'';
      const available=source('本店',first.missing.filter(id=>shop.has(id)));
      const unseen=source('待找',first.missing.filter(id=>!shop.has(id)));
      const helpers=source('备战席',first.adds);
      const progress=task?'预计 '+Math.min(target,first.value)+'/'+target+(nine?'':unit):'';
      const next=result.needLevel?'到 '+required+' 级再核对':first.complete?'达标后等结算':'';
      result.hint=[available,unseen,helpers,progress,first.delta,next].filter(Boolean).join('，');
    }
    return result;
  }
  // Browse-only suggestions are deliberately stricter than a chosen goal.
  // Keep the team and its task partners, require no purchase and no lost tier.
  function nearby(db,b,c,review,watch,selected){
    if(!selected?.safe||selected.hold||selected.conflict||selected.nine)return [];
    const goals=[selected,...(selected.others||[])];
    const targets=new Set([...E.playable(c).map(h=>h.heroId),...(review?.ids||[]),...goals.map(p=>p.goal)]);
    const keep=new Set([...targets,...(watch||[])]);
    const {cards}=catalog(db);
    for(const id of b.units)if(cards[id]&&goals.some(p=>contribution(cards[id],1,p)))keep.add(id);
    const result=[];
    for(const task of Object.values(b.tasks)){
      if(!rule(task)||targets.has(task.id)||task.low)continue;
      const p=analyze(db,b,c,review,keep,task,true);
      if(!p?.safe||p.conflict||p.needLevel)continue;
      if(p.hold&&p.current>=p.target)result.push(p);
      else if(p.best?.complete&&!p.best.lose.length&&!p.best.down.length)result.push(p);
    }
    return result.sort((a,z)=>Number(!!z.hold)-Number(!!a.hold)||
      (a.best?.remove.length||0)-(z.best?.remove.length||0));
  }
  // A comparison is a reminder only. Neither a shop preview nor a different
  // tracked task is permission to buy, change the lineup or draw an arrow.
  function reminder(db,b,s,task){
    if(!s?.safe||!s.goal||s.goal!==task?.id||!rule(task)||s.nine||s.partial||
      b.combat||b.rolling||b.draft||b.choices?.some(Boolean))return;
    if(s.conflict)return {step:'读数不一致，先别拆阵',next:'核对转职、场上位置和星级'};
    if(s.needLevel)return {step:'到 '+s.needLevel+' 级再核对',next:'先保留主力，升人口后再试算'};
    if(s.hold)return {step:'保持阵容，等结算',next:'等确认解锁后再考虑换回'};
    const best=s.best;
    if(!best?.complete||best.adds.length+best.missing.length!==1)return;
    const id=best.adds[0]||best.missing[0],{cards}=catalog(db);
    const label=cards[id]?.name;
    if(!label)return;
    const who=best.remove.length?'试换下'+cards[best.remove[0]].name:'补空位';
    const why=[who+'，预计可达 '+best.value+' '+s.unit,best.delta].filter(Boolean).join('。');
    if(best.adds.length){
      const slot=s.slots[id];
      if(!Number.isInteger(slot)||!b.pieces.some(p=>p[0]===id&&p[1]===slot&&E.verifiedStar(p,b)))return;
      return {step:'备战席 '+(slot+1)+' · '+label+'可补齐',why,next:'先核对装备和星级，达标等结算'};
    }
    const inShop=best.shelf&&b.shop.includes(id);
    return {step:'留意'+label+(inShop?' · 本店可补':' · 等来牌'),why,shopHero:inShop?id:undefined,
      next:!best.fits?'备战席空间不足，先核对留牌':'只作试算，到手后再核对位置'};
  }
  // Only annotate an independently verified lineup change. The trial
  // itself cannot create a transfer or replace an existing recommendation.
  function matchesChange(s,task,change){
    const o=s?.best;
    return !!(change&&s?.safe&&s.goal===task?.id&&rule(task)&&!s.nine&&!s.partial&&!s.needLevel&&
      !s.hold&&!s.conflict&&o?.complete&&!o.missing.length&&o.adds.length===1&&o.adds[0]===change.add&&
      (o.remove[0]||'')===change.off&&o.remove.length<=1&&s.slots[change.add]+1===change.slot);
  }
  const api={activeTraits,roster,rule,analyze,nearby,reminder,matchesChange};
  if(typeof module==='object'&&module.exports)module.exports=api;
  else root.Synergy=api;
})(globalThis);
