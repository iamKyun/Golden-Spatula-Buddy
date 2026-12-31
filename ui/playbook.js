'use strict';
// Pure, bounded decisions. Called on a changed full board, never from the rapid shop loop.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const T=typeof module==='object'?require('./tempo'):root.Tempo;
  const catalog=new WeakMap();
  function index(db){
    if(!catalog.has(db))catalog.set(db,{
      h:Object.fromEntries(db.heroes.map(h=>[h.id,h])),
      i:Object.fromEntries(db.items.map(i=>[i.id,i])),
      tiers:Object.fromEntries(db.traits.map(t=>[t.name,String(t.numList||'').split('|').map(Number).filter(n=>n>0)]))
    });
    return catalog.get(db);
  }
  const trusted=(p,b)=>!!E.verifiedStar(p,b);
  const copies=p=>3**(p[2]-1);
  function counts(field,h,set){
    const traits={},stars=new Map();
    for(const [id,,star] of field)stars.set(id,Math.max(star,stars.get(id)||0));
    for(const [id,star] of stars)for(const name of h[id]?.traits||[]){
      if(set===19&&name==='合奏')continue;
      traits[name]=(traits[name]||0)+(set===19&&name==='K/DA'?star:1);
    }
    return traits;
  }
  function swaps(db,b,r,review,watch,protectedIds){
    const {h,tiers}=index(db),roster=E.playable(r.c),members=new Set(roster.map(u=>u.heroId));
    const field=b.pieces.filter(p=>p[1]==null),bench=b.pieces.filter(p=>p[1]!=null);
    const usable=p=>trusted(p,b)&&h[p[0]];
    const certain=p=>usable(p)&&b.pieces.filter(v=>v[0]===p[0]).length===1;
    const before=counts(field.filter(usable),h,db.set);
    const planned=new Set(review?.personal?review.ids:[]);
    const watched=new Set(watch),protect=new Set([...watch,...protectedIds,...members,...(review?.ids||[]),...(review?.nextIds||[])]);
    const plans=[],level=b.economy.level;
    const safe=!b.combat&&!b.rolling&&!b.draft&&!b.choices?.some(Boolean)&&field.length>0&&
      field.every(usable)&&level>0&&field.length<=level;
    if(safe)for(const p of bench.filter(certain)){
      const id=p[0],member=roster.find(u=>u.heroId===id);
      if(!member&&!review?.ids.includes(id)||b.tasks[id]&&!b.tasks[id].ready)continue;
      if(planned.size&&!planned.has(id)&&field.length>=level)continue;
      for(const off of field.length<level?[null]:field){
        if(off&&planned.has(off[0]))continue;
        if(off&&off[0]===review?.priorCarry&&id!==review.carry&&!field.some(f=>f[0]===review.carry))continue;
        if(off&&review?.personal){
          const prior=review.priorSlots.find(u=>u.id===off[0]);
          const receiver=prior?.items.length&&review.slots.find(u=>u.items.some(item=>prior.items.includes(item)));
          if(receiver&&receiver.id!==id&&!field.some(f=>f[0]===receiver.id))continue;
        }
        if(off&&(!certain(off)||off[2]>p[2]||off[2]===3||protectedIds.includes(off[0])||
          watched.has(off[0])||roster.some(u=>u.heroId===off[0]&&E.core(u))))continue;
        const after=counts([...field.filter(v=>v!==off),p],h,db.set),gains=[],lost=[];
        for(const name of new Set([...Object.keys(before),...Object.keys(after)])){
          const was=b.traits[name]>0?b.traits[name]:before[name]||0;
          const now=Math.max(0,was+(after[name]||0)-(before[name]||0));
          for(const k of tiers[name]||[]){
            if(was<k&&now>=k)gains.push(k+name);
            if(was>=k&&now<k)lost.push(name);
          }
        }
        if(lost.length)continue;
        if(off&&!member&&members.has(off[0]))continue;
        if(off&&!gains.length&&(!member&&!planned.has(id)||protect.has(off[0])))continue;
        const handoff=off&&off[0]===review?.priorCarry&&id===review?.carry;
        const score=Number(!!handoff)*6+Number(planned.has(id))*12+Number(id===review?.carry)*8+gains.length*8+Number(!!member)*3+Number(!!member&&!!E.core(member))*4+
          (p[2]-(off?.[2]||0))*3-(off?h[off[0]].price:0)*.25;
        plans.push({id,off:off?.[0],slot:p[1],star:p[2],offStar:off?.[2],score,
          reason:gains.length?'开 '+gains.join('、'):handoff?review.phase+'主 C 接装':planned.has(id)?'按'+review.phase+'棋盘补位':off?'补目标阵容':'补空位'});
      }
    }
    const best=plans.sort((a,c)=>c.score-a.score)[0];
    const sale=bench.length===9&&new Set(bench.map(p=>p[1])).size===9&&safe?bench.filter(p=>usable(p)&&p[5]>=94&&p[2]===1&&!protect.has(p[0])&&
      !b.pieces.some(x=>x!==p&&x[0]===p[0])&&!b.shop.includes(p[0])&&!b.tasks[p[0]]?.fromPanel)
      .sort((a,c)=>h[a[0]].price-h[c[0]].price)[0]:null;
    return {best,sale:sale?{id:sale[0],slot:sale[1]}:null,bench:bench.map(p=>({
      slot:p[1],id:usable(p)?p[0]:'',flag:p[1]===best?.slot?'上场':p===sale?'可卖':usable(p)&&protect.has(p[0])?'保留':''
    }))};
  }
  function equipment(db,b,r,review,transfer,quest){
    const {h,i}=index(db),members=E.playable(r.c),ordered=members.slice().sort((a,c)=>Number(!!c.isCarry)-Number(!!a.isCarry)||Number(!!E.core(c))-Number(!!E.core(a)));
    const rows=ordered.flatMap(u=>(r.c.equips||[]).filter(e=>e.heroId===u.heroId&&h[e.heroId]));
    const deployed=b.pieces.filter(p=>p[1]==null&&p[0]!==transfer?.remove&&trusted(p,b)&&
      b.pieces.filter(q=>q[0]===p[0]&&q[1]==null).length===1);
    // A saved recipient can hold a final item temporarily. Never allocate an
    // inventory copy twice or synthesize an opener-only item for a missing unit.
    const stage=review?.personal?review.slots:[];
    const stageRows=[];
    for(const p of stage){
      if(p.id===transfer?.remove||!(deployed.some(v=>v[0]===p.id)||transfer?.add===p.id))continue;
      for(const equipId of p.items){
        const own=rows.findIndex(e=>e.heroId===p.id&&e.equipId===equipId);
        if(own>=0){stageRows.push(...rows.splice(own,1));continue;}
        const loan=rows.findIndex(e=>e.equipId===equipId&&!b.units.includes(e.heroId)&&transfer?.add!==e.heroId);
        if(loan>=0){
          const [e]=rows.splice(loan,1);
          stageRows.push({...e,holder:p.id});
        }else if(!rows.some(e=>e.equipId===equipId)&&b.items.includes(equipId))
          stageRows.push({heroId:p.id,equipId,opener:true});
      }
    }
    rows.unshift(...stageRows);
    // Spend components on the final build first. Only use already completed
    // opener items on a confirmed holder who stays on the board.
    if(quest?.remix&&quest.early&&!quest.ready){
      for(const [heroId,equipId,name] of [['2551','2013','海妖之怒'],['2551','2041','水银'],
        ['1550','2028','石像鬼石板甲'],['1550','2018','冕卫']]){
        if(i[equipId]?.name===name&&b.items.includes(equipId)&&deployed.some(p=>p[0]===heroId)&&!rows.some(e=>e.equipId===equipId))
          rows.push({heroId,equipId,opener:true});
      }
    }
    const assigned=E.gear({equips:rows},b.items,i).filter(g=>g.type!=='part');
    const temporary=deployed.filter(p=>!members.some(u=>u.heroId===p[0])).sort((p,q)=>q[2]-p[2]);
    const slots=new Map();
    for(const g of assigned){
      const owner=h[g.heroId].name,ready=deployed.some(p=>p[0]===g.heroId),incoming=g.heroId===transfer?.add;
      const role=members.find(u=>u.heroId===g.heroId)?.position?.split(',')[0];
      const available=temporary.filter(p=>(slots.get(p[0])||0)<3);
      if(g.holder)g.temp=g.holder;
      else if(!b.units.includes(g.heroId)&&g.heroId!==transfer?.remove){
        const holders=quest?.remix?g.equipId==='2010'?['2551','1562']:g.heroId==='5567'?['1562','2551']:[]:[];
        const fit=holders.map(id=>available.find(p=>p[0]===id)).find(Boolean)||available.find(p=>db.heroStats?.[p[0]]?.recommendedEquips?.some(e=>e.equipId===g.equipId))||
          available.find(p=>role&&review?.build?.some(u=>u.heroBaseId===p[0]&&u.position?.split(',')[0]===role));
        if(fit)g.temp=fit[0];
      }
      g.receiver=ready||incoming?g.heroId:g.temp;
      if(g.receiver&&(slots.get(g.receiver)||0)>=3){g.receiver=null;g.temp=null;}
      if(g.receiver)slots.set(g.receiver,(slots.get(g.receiver)||0)+1);
      g.mode=g.opener?'过渡':ready?'直接给':incoming?'上场后':g.temp?'代拿':'先留';
      const recipe=g.recipe?g.recipe.map(id=>i[id]?.name||id).join(' + ')+' → ':'';
      g.tip=recipe+i[g.equipId].name+' · '+(g.temp?h[g.temp].name+'代拿，能卸下时转给'+owner:
        ready?'给'+owner:incoming?owner+'上场后再给':'先留给'+owner+'，上场再给');
    }
    assigned.sort((a,b)=>Number(!!b.receiver)-Number(!!a.receiver));
    const used=new Set(assigned.map(g=>g.heroId+'/'+g.equipId));
    const pool=b.items.slice();
    for(const g of assigned)for(const id of g.recipe||[g.equipId]){
      const ix=pool.indexOf(id);if(ix>=0)pool.splice(ix,1);
    }
    const wants=new Map();
    for(const {heroId,equipId} of rows){
      const item=i[equipId];
      if(!item||used.has(heroId+'/'+equipId))continue;
      for(const [id,pair] of [[item.synthesis1,item.synthesis2],[item.synthesis2,item.synthesis1]]){
        if(!i[id]||!i[pair]||!h[heroId])continue;
        const now=pool.includes(pair);
        const score=Number(now)*10+Number(ordered[0]?.heroId===heroId)*4+Number(b.units.includes(heroId));
        if(!wants.has(id)||wants.get(id).score<score)wants.set(id,{id,heroId,equipId,now,score});
      }
    }
    return {assigned:assigned.slice(0,3),draft:[...wants.values()].sort((a,b)=>b.score-a.score).slice(0,3)};
  }
  // Sample five slots without replacement within a shop. Only bought copies
  // remain withdrawn on the next roll. Same inputs give a stable estimate.
  const runs=2048,simCache=new Map();
  function finishChance(tier,price,left,pool,need,budget){
    if(![tier,price,left,pool,need,budget].every(Number.isInteger)||budget>200||price<1||pool<left||need<1)return null;
    if(!tier||left<need||budget<2*Math.ceil(need/5)+price*need)return 0;
    const key=[tier,price,left,pool,need,budget].join('/');
    if(simCache.has(key))return simCache.get(key);
    let seed=0x5d19241,won=0;
    function random(){
      seed^=seed<<13;seed^=seed>>>17;seed^=seed<<5;
      return (seed>>>0)/4294967296;
    }
    for(let i=0;i<runs;i++){
      let gold=budget,bought=0;
      while(gold>=2+price*(need-bought)){
        gold-=2;
        let available=pool-bought;
        for(let j=0;j<5 && available>0;j++){
          if(random()*100>=tier)continue;
          if(random()*available<left-bought){
            bought++;gold-=price;
            if(bought===need)break;
          }
          available--;
        }
        if(bought===need){won++;break;}
      }
    }
    // Zero successes out of a finite sample do not imply impossibility.
    const result=won===0?'<0.2':Math.round(won*1000/runs)/10;
    if(simCache.size>=96)simCache.delete(simCache.keys().next().value);
    simCache.set(key,result);
    return result;
  }
  function odds(db,b,id,have,need,rolls,budget=null){
    const level=b.economy.level,price=index(db).h[id]?.price;
    const rates=E.shopRates(db,level),higher=E.shopRates(db,level+1);
    if(!rates||!(price>=1&&price<=5)||b.tasks[id]&&!b.tasks[id].ready)return null;
    const per=[30,25,18,10,9][price-1],size=[14,13,14,13,8][price-1];
    const rivals=b.rivals.filter(x=>x&&E.age(b.round,x.observed)<7);
    const others=rivals.reduce((n,x)=>n+E.scoutedCopies(x,id),0);
    const left=Math.max(0,per-have-others);
    const pool=Math.max(1,(size+db.heroes.filter(h=>h.price===price&&h.unlock&&b.tasks[h.id]?.ready).length)*per-have-others);
    const chance=(tier,k)=>tier/100*Math.max(0,left-k)/Math.max(1,pool-k);
    const p=chance(rates[price-1],0);
    const next=higher?chance(higher[price-1],0):null;
    const hit=(rate,n)=>{
      if(rate==null||n==null)return null;
      const x=(1-(1-rate)**(5*n))*100;
      return x>0&&x<.1?'<0.1':Math.round(x*10)/10;
    };
    let cost=0;
    for(let k=0;k<need;k++){
      const draw=chance(rates[price-1],k);
      if(!draw){cost=null;break;}
      cost+=2/(1-(1-draw)**5)+price;
    }
    const finish=budget==null?null:finishChance(rates[price-1],price,left,pool,need,budget);
    return {one:hit(p,1),next:hit(next,1),hit:hit(p,rolls),cost:cost==null?null:Math.round(cost),others,finish};
  }
  function chase(db,b,r,route,history){
    const {gold,hp,level}=b.economy,roster=E.playable(r.c),tracks=[];
    const prev=history.findLast(t=>t.round!==b.round);
    const pressure=E.damage(b.round,hp,prev)>=12;
    for(const h of roster){
      const id=h.heroId,card=route.plan?.byId.get(id);
      if(!E.core(h)&&h.heroStarNum!==3&&!E.mergeStar(b,id)&&
        ![route.plan?.lead,route.plan?.front,route.plan?.support].includes(h))continue;
      const goal=h.heroStarNum===3&&!(card?.contested??(r.pressure>=1.5&&h.isCarry))?9:3;
      const copiesSeen=b.pieces.filter(p=>p[0]===id&&trusted(p,b)).reduce((sum,p)=>sum+copies(p),0);
      const have=Math.max(copiesSeen,Number(b.units.includes(id)));
      if(have>=goal)continue;
      const need=goal-have;
      const rolls=Number.isInteger(gold)?Math.max(0,Math.floor((gold-route.floor-h.price)/2)):null;
      const calc=odds(db,b,id,have,need,rolls);
      const uncertain=b.pieces.some(p=>p[0]===id&&!trusted(p,b))||have>0&&!copiesSeen;
      const unknown=uncertain||b.pieces.some(p=>!trusted(p,b));
      const merge=E.mergeStar(b,id);
      tracks.push({id,have,need,unknown,goal,price:h.price,rolls,calc,locked:b.tasks[id]&&!b.tasks[id].ready,
        merge,uncertain,limit:card?.limit,score:card?.score??(Number(!!h.isCarry)*4+Number(goal===9)*2+
          Number(have>0)+Number(id===route.focus)*6+Number(!!merge)*(hp!=null&&hp<=35?15:3))});
    }
    tracks.sort((a,c)=>Number(!!a.locked)-Number(!!c.locked)||Number(a.uncertain)-Number(c.uncertain)||
      Number(level>=route.target&&a.price+2>level)-Number(level>=route.target&&c.price+2>level)||c.score-a.score);
    const target=tracks[0];
    if(target?.calc&&!target.unknown&&Number.isInteger(gold)&&Number.isInteger(route.floor)){
      target.calc=odds(db,b,target.id,target.have,target.need,target.rolls,Math.max(0,gold-route.floor));
    }
    const losses=[];
    const rounds=[...history.filter(t=>t.round!==b.round),{round:b.round,hp}];
    for(let i=1;i<rounds.length;i++){
      const last=rounds[i-1],now=rounds[i];
      const loss=E.damage(now.round,now.hp,last);
      if(loss>0)losses.push(loss);
    }
    const danger=hp>0&&losses.length?Math.ceil(hp*losses.length/losses.reduce((a,b)=>a+b,0)):null;
    return {tracks:tracks.slice(0,3),danger,pressure};
  }

function positioning(db,b,r,review,swap){
    const {h}=index(db),team=E.playable(r.c),known=b.pieces.filter(p=>p[1]==null&&trusted(p,b)).map(p=>p[0]);
    if(swap){
      if(swap.off&&known.includes(swap.off))known.splice(known.indexOf(swap.off),1);
      known.push(swap.id);
    }
    const side=b.rivals.filter(t=>t?.side&&E.age(b.round,t.observed)<4).reduce((sum,t)=>sum+t.side,0);
    const current=review?.personal&&review.carry?review.build.find(p=>p.heroBaseId===review.carry):null;
    const carry=current?{heroId:current.heroBaseId,position:current.position}:team.find(u=>u.isCarry),col=Number(carry?.position?.split(',')[1]);
    const reflect=!!(side&&col&&Math.sign(col-4)===Math.sign(side));
    const positions=[];
    for(const id of known){
      const reference=review?.build?.find(u=>u.heroBaseId===id);
      const p=(review?.personal&&reference)||team.find(u=>u.heroId===id)||reference;
      if(!h[id]||!p?.position)continue;
      const [row,x]=p.position.split(',').map(Number);
      if(!(row>=1&&row<=4&&x>=1&&x<=7))continue;
      let column=reflect?8-x:x;
      if(positions.some(u=>u.row===row&&u.col===column)){
        const near=[1,2,3,4,5,6,7].filter(c=>!positions.some(u=>u.row===row&&u.col===c));
        if(!near.length)continue;
        column=near.sort((a,b)=>Math.abs(a-column)-Math.abs(b-column))[0];
      }
      positions.push({id,row,col:column,carry:id===carry?.heroId});
    }
    const note=side?'已侦察主力偏'+(side>0?'右':'左')+'，后排可试'+(side>0?'左':'右')+'侧':'按已识别上场弈子排位';
    return {positions,note,side};
  }
  function scout(db,f,round){
    const units=E.unique((f.units||[]).filter(id=>index(db).h[id]));
    const r=E.rank(db,{...f,units,shop:[],items:[],traits:f.traits||{}})[0];
    if(!r||!(r.matched.length>=2||r.matched.length&&r.overlap.length||r.overlap.length>=2))return null;
    const carry=E.playable(r.c).find(u=>u.isCarry)?.heroId;
    const own={units,pieces:(f.pieces||[]).map(p=>[p.name,p.slot,p.star,p.x,p.y,p.confidence])};
    const seen={},verified=own.pieces.filter(p=>E.verifiedStar(p,own));
    for(const [id,,star] of verified)seen[id]=(seen[id]||0)+3**(star-1);
    const field=own.pieces.filter(p=>p[1]==null),known=verified.filter(p=>p[1]==null);
    const x=known.find(p=>p[0]===carry)?.[3];
    return {id:r.c.compId,units,observed:round,inferred:true,method:'画面推测',copies:seen,
      field:field.length,known:known.length,strong:known.filter(p=>p[2]>=2).length,side:x>550?1:x<450?-1:0};
  }
  function rivalSlot(rivals,entry){
    const at=T.turn(entry.observed);
    if(at==null)return -1;
    const same=rivals.findIndex(t=>t?.inferred&&t.id===entry.id&&
      (entry.units.length===0||t.units.filter(id=>entry.units.includes(id)).length>=Math.ceil(Math.min(entry.units.length,t.units.length)*.5)));
    if(same>=0)return T.turn(rivals[same].observed)>at?-1:same;
    return rivals.findIndex(t=>!t||t.inferred&&(T.turn(t.observed)??-Infinity)<=at-7);
  }
  function reroll(picks){
    if(picks.length!==3||picks[0].score>=33)return null;
    const last=picks.at(-1);
    return last.score<13&&picks[0].score<25?last.i:null;
  }
  // Prefer a named task helper only if it belongs to the selected team or
  // current build. Never add a new recruit by matching arbitrary guide text.
  function transitionPlan(db,b,r,review,quest,recruits,route){
    const {h}=index(db),level=b.economy.level,team=E.playable(r.c);
    const carry=team.find(u=>u.isCarry)||team[0],gate=b.tasks[carry.heroId];
    const ready=id=>h[id]&&(!b.tasks[id]||b.tasks[id].ready);
    const held=id=>b.units.includes(id),names=ids=>ids.map(id=>h[id].name).join('、');
    const pending=quest&&!quest.ready;
    let ids=[],source='';
    if((quest?.remix||quest?.dynamic)&&level){
      ids=quest.display;
      source=quest.phase;
    }else if(pending&&level){
      const [elise,annie,illaoi,braum,mel,qiyana,,bard]=quest.ids;
      const ziggs=h['1563']?.name==='吉格斯'&&!held(mel)?'1563':mel;
      ids=level>=8?quest.ids.slice(0,level):[elise,annie,illaoi,qiyana,braum,ziggs,bard].slice(0,level);
      source='解锁方案';
    }else if(review&&!quest){
      ids=review.ids;
      source=review.personal?review.phase+'棋盘':review.sample?review.sample+' 局样本':'对局样本';
    }else if(level&&!quest?.ready){
      // No same-level sample. Keep the observed board, then fill open slots
      // from attainable team members. This estimate never authorizes a buy.
      const field=b.pieces.filter(p=>p[1]==null&&trusted(p,b)).map(p=>p[0]);
      const bench=team.filter(u=>held(u.heroId)).map(u=>u.heroId);
      const cheap=team.filter(u=>u.price<=Math.max(1,level-3)&&ready(u.heroId))
        .sort((a,c)=>a.price-c.price).map(u=>u.heroId);
      ids=E.unique([...field,...bench,...cheap]).filter(ready).slice(0,level);
      source='本地推算';
    }
    const missing=ids.filter(id=>!held(id));
    const helpers=(gate?.helpers||[]).filter(ready);
    const allowed=recruits.filter(u=>ready(u.heroId)&&(!pending||quest.recruit.includes(u.heroId)));
    const priority=u=>helpers.includes(u.heroId)?20:review?.personal&&review.carry===u.heroId?10:
      (u.isCarry&&(!level||level>=route.target)?3:missing.includes(u.heroId)?2:u.role==='升星'?1:0)+
      (route.plan?.byId.get(u.heroId)?.score||0)*.2;
    // When the final board is still several levels away, prefer the current
    // transition and inexpensive upgrades. This ranking never grants a buy.
    const building=level&&level+1<route.target&&!quest;
    const rates=building&&E.shopRates(db,level);
    const tier=u=>!building?0:helpers.includes(u.heroId)?3:
      review?.ids.includes(u.heroId)||u.role==='升星'?2:missing.includes(u.heroId)?1:0;
    const find=allowed.filter(u=>!b.shop.includes(u.heroId)&&(!rates||rates[u.price-1]>0))
      .sort((a,c)=>(c.merge||0)-(a.merge||0)||tier(c)-tier(a)||
        (building&&!tier(a)?a.price-c.price:0)||priority(c)-priority(a)).slice(0,3).map(u=>u.heroId);
    const replace=team.filter(u=>E.core(u)&&h[u.heroId]&&!ids.includes(u.heroId)&&!b.tasks[u.heroId]?.blocked)
      .sort((a,c)=>Number(!!c.isCarry)-Number(!!a.isCarry)).map(u=>u.heroId).slice(0,2);
    let swap='',returnTo=null;
    if(quest?.remix||quest?.dynamic)swap='';
    else if(pending)swap='确认史密奇解锁后，按星级和装备逐个换回成型牌';
    else if(gate?.blocked)swap='主力形态互斥，先核对备选阵容';
    else if(quest?.ready)swap=quest.transfer?.step||quest.step;
    else if(review?.personal&&review.nextIds.length){
      const ids=review.nextIds.slice(0,3);
      const when='到 '+review.nextLevel+' 级且确认来牌后';
      returnTo={ids,when,cue:review.nextLevel+' 级转'+review.nextPhase};
      swap=when+'，优先补 '+names(ids)+'，接装人到场再换';
    }else if(replace.length&&!review?.personal){
      const locked=replace.some(id=>!ready(id)),later=level&&level<route.target;
      const when=locked?'确认解锁并拿到牌后':later?'到 '+route.target+' 级且拿到牌后':'拿到牌并核对星级后';
      returnTo={ids:replace,when,cue:locked?'解锁到手':later?route.target+' 级到手':'核对星级'};
      swap=when+'，优先补 '+names(replace);
    }else if(missing.length&&level&&level<route.target)swap='升到 '+(level+1)+' 级后，按新人口重排';
    const temporary=ids.length?level+' 级'+(review?.personal?source:source==='本地推算'?'留牌参考':'过渡')+' · '+names(ids):'';
    return {ids,source,missing,find,temporary,swap,returnTo,phase:review?.phase,carry:review?.carry,note:review?.note};
  }
  // A projection prices exactly one visible card. The actual state, the
  // interest line and the level are unchanged until the next full reading.
  function levelBudget(e,route,purchase){
    const {cost,target}=route;
    // Below the cap at most 9 gold is spendable in any one bracket. A
    // larger purchase only becomes possible once the final reserve is met.
    const floor=route.floor==null?null:Math.max(route.funds?.protect||0,route.levelReserve??
      (cost>=10?(e.hp!=null&&e.hp<=35?Math.min(10,route.funds?.cap??50):route.funds?.cap??50):route.floor));
    const balance=purchase?.left??e.gold;
    if(!e.level||e.level>=target||cost==null||floor==null||balance==null)return null;
    return {level:e.level+1,cost,floor,threshold:cost+floor,gap:Math.max(0,cost+floor-balance),left:balance-cost,afterBuy:!!purchase};
  }
  function nextCheckpoint(b,tempo,route,name){
    const {level,gold,hp}=b.economy,info=route.situation;
    const due=b.priorTurns?.findLast(t=>t.at===b.round&&t.goal>=level&&t.round!==b.round&&E.age(b.round,t.round)<=3);
    if(due){
      const lost=due.streak>=2&&b.streak!=null&&info.streak<2;
      tempo.review='复核 '+due.round+' 的计划 · '+(level>=due.goal?'已到 '+due.goal+' 级':
        lost?'连胜已断，重算预算':due.fill&&due.fill!==tempo.fill?.id?'补位已变，重新评估':
        tempo.upgrade?.gap===0?'预算已够':tempo.bank?'先保投资':'仍需稳住经济');
    }
    if(!level||level>=route.target||level>=10||!Number.isInteger(gold)||tempo.roll?.max||tempo.roll?.stopped||
      tempo.upgrade?.gap===0||info.low||tempo.bank||tempo.guarding||route.levelReserve!=null)return;
    const round=T.checkpoint(b.round);
    if(!round)return;
    const floor=Math.max(route.funds?.protect||0,Math.min(20,Math.floor(gold/10)*10));
    const funded=route.cost!=null&&gold>=route.cost+floor;
    const mode=info.losing&&route.funds?.cap!==0||route.cost!=null&&!funded?'wait':tempo.fill&&funded&&
      hp!=null&&(info.tempo||info.danger)?'push':'check';
    const next=level+1,who=tempo.fill?name(tempo.fill.id):'';
    tempo.checkpoint={round,level:next,mode};
    const reason=info.losing&&route.funds?.cap!==0?'连败先保利息':info.tempo?'保连胜':info.danger?'稳血':route.funds?.cap===0?'看场面强度':'看补位与利息';
    tempo.next=round+' '+(mode==='wait'?'暂缓升 '+next+'，'+(info.losing?reason:'等经验和余额再算'):
      mode==='push'?'守住 '+floor+' 金就升 '+next+' 补'+who+'，'+reason:
      '复核升 '+next+(who?' 补'+who:'，有补位再升')+'，'+(route.cost==null?'先核对经验':reason));
  }
  function operatingAdvice(b,route,gate,quest,track,offer,stopAt){
    const {level,gold,hp}=b.economy,{floor,cost,target}=route;
    const low=hp!=null&&hp<=35,blocked=gate&&!gate.ready||quest&&!quest.ready;
    const purchase=offer?.budget,up=levelBudget(b.economy,route,purchase);
    const info=route.situation||{},funds=route.funds||{cap:50,protect:0};
    const saved=up&&!low?up.floor:floor;
    const reserve=saved?'留 '+saved+' 金':'';
    if(funds.checking)return {hold:true,action:'核对投资图标，先不花钱',budget:'等下一帧确认已选强化',next:'读清后重新计算预算'};
    if(funds.protect>gold&&Number.isInteger(gold)){
      const count=T.reward(gold);
      return {bank:funds.protect,hold:true,action:funds.name+' · 存到 '+funds.protect+' 金',
        budget:'还差 '+(funds.protect-gold)+' 金，当前余额在回合开始时可得 '+count+' 次永久刷新',
        next:'先用现有牌补强，买牌、升级和付费刷新都留 '+funds.protect+' 金'};
    }
    if(!level||gold==null){
      const missing=!level?'等级':'金币';
      return {action:'先核对'+missing+'，暂不 D',budget:missing+'未读清，暂不安排升级或刷新',next:'补齐读数后重算预算'};
    }
    if(quest?.met&&!quest.ready)return {action:quest.step,budget:'先不 D，保留任务牌打完这轮',next:'结算后确认史密奇是否解锁'};
    if(offer&&!purchase)return {action:offer.focus,budget:offer.detail,next:'核对余额和新商店后再决定'};
    if(purchase){
      const card=offer.targets[0];
      const next=card.merge?'买后核对'+card.heroName+'是否已合 '+card.merge+' 星':'买后复核持有与余额，再决定是否刷新';
      const gap=!low&&up?(up.gap?'升 '+up.level+' 级'+reserve+'还差 '+up.gap+' 金':'升 '+up.level+' 级后还剩 '+up.left+' 金'):'';
      return {action:card.merge?'先合 '+card.merge+' 星，暂不 D':'先看本店，暂不 D',
        budget:offer.detail+gap,next,upgrade:low?null:up,purchase};
    }
    const canSeek=track&&!blocked&&!track.locked&&!track.uncertain&&track.price>0&&track.price<=5&&
      track.calc?.one!==0&&(!low||track.have<3||track.merge)&&!b.shop?.includes(track.id);
    // Only a confirmed pair can justify rolling below the preferred level.
    const early=(low||info.danger||route.plan?.loss>=12&&level===target-1)&&track?.merge===2&&level>=track.price+2;
    const fastFloor=Math.max(funds.protect,Math.min(20,Math.floor(gold/10)*10));
    const stabilize=early&&!low&&info.danger&&canSeek;
    const rush=route.fill&&!quest&&!route.levelReserve&&up&&level<target&&
      (info.tempo||info.danger)&&(!early||!canSeek)&&gold>=cost+fastFloor&&
      (info.danger||b.round!=='2-3')&&(low||up.gap>0);
    if(rush)return {rush:true,action:'提前升 '+up.level+' 级，补即战力',budget:'花 '+cost+' 金，升级后剩 '+(gold-cost)+' 金',
      upgrade:{...up,floor:fastFloor,threshold:cost+fastFloor,gap:0},next:'补完核对星级和局势，暂不 D'};
    if(funds.protect&&up&&up.left<funds.protect&&!(early&&canSeek)){
      const left=up.left>=0?'现在升 '+up.level+' 级只剩 '+up.left+' 金':'现在升 '+up.level+' 级要 '+cost+' 金';
      return {guarding:true,hold:true,upgrade:up,action:funds.name+' · 守住 '+funds.protect+' 金',
        budget:left+'，守住投资还差 '+(funds.protect-up.left)+' 金',
        next:'只花超过 '+funds.protect+' 金的部分，经验变化后重算'};
    }
    if(info.losing&&!quest&&funds.cap>0){
      const at=(Math.floor(gold/10)+1)*10;
      return {hold:true,saving:up&&at<=funds.cap&&at<up.threshold?at:undefined,upgrade:up&&up.gap>0?up:null,
        action:at<=funds.cap?'保利息，存到 '+at+' 金':'先留钱，不刷新',
        budget:'血量还能承受，优先接对子，暂缓升级',next:'若一轮掉 12 血或场面落后，再考虑补强'};
    }
    const when=Math.max(target,(track?.price||0)+2);
    const reserveGold=(stabilize?fastFloor:floor)+Math.max(route.carryPrice||0,track?.price||0);
    const available=Math.max(0,Math.floor((gold-Math.max(reserveGold,stopAt??0))/2));
    const rolls=canSeek&&(level>=when||early)?Math.min(low||early?3:5,track.limit||5,available,stabilize?3:Math.min(track.rolls||0,route.rolls||0)):0;
    if(rolls){
      // Keep the actual end balance, including odd gold and the short burst cap.
      // Repeated full reads during a burst must not move that stop lower.
      const keep=gold-2*rolls,stop=track.merge?'合 '+track.merge+' 星停':'来牌即停';
      const roll={id:track.id,max:rolls,keep,reserveGold,stop,star:track.merge||0,level};
      return {roll,stabilize,action:'最多 D '+rolls+' 次'+(low||stabilize?'稳血':''),budget:'到 '+keep+' 金停，'+stop,
        next:'目标来牌、换店或余额不足就停，按新局势重算'};
    }
    if(canSeek&&stopAt!=null&&gold<stopAt+2)return {action:'这轮停 D',budget:'已到本轮停手线',next:'等下一轮重算',
      roll:{id:track.id,max:0,level,stopped:true,keep:stopAt}};
    if(low)return {action:'先补两星，暂不 D',budget:'血量偏低，优先用现有对子补战力，暂缓升级',
      next:'战斗后复核掉血和前排星级'};
    if(level<target){
      const label='升 '+(level+1)+' 级',gap=up?.gap;
      const budget=cost==null?[reserve,'经验未读清，先不 D'].filter(Boolean).join('，'):
        label+'约 '+cost+' 金，'+(gap>0?(reserve?reserve+'还差 ':'还差 ')+gap+' 金':'升完剩 '+(gold-cost)+' 金');
      // Price the full upgrade separately. As XP arrives its cost changes,
      // so a distant reserve is not this turn's savings instruction.
      const saving=(Math.floor(gold/10)+1)*10;
      if(up&&saving<=funds.cap&&saving<up.threshold&&route.levelReserve==null){
        return {saving,action:'存到 '+saving+' 金，先不 D',upgrade:up,
          budget:'再存 '+(saving-gold)+' 金到下一档利息',next:'经验变化后重算'+label+'的费用'};
      }
      const roll=canSeek&&when===level+1?{id:track.id,max:0,level:when,keep:reserveGold,stop:'到级再看预算'}:null;
      return {action:gap===0?label+'，先不 D':'存钱'+label+'，先不 D',budget,upgrade:up,roll,
        next:gap===0?'升级后核对新人口和余额':'经验变化后重算'+label+'的费用'};
    }
    if(blocked)return {action:'留任务牌，暂不 D',budget:[reserve,'解锁前不单独搜主力'].filter(Boolean).join('，'),
      next:gate?.blocked?'核对可复用的备选阵容':'看任务栏是否明确解锁'};
    if(canSeek&&level>=when&&gold<reserveGold+2)return {action:'先留钱，不刷新',
      budget:'攒到 '+(reserveGold+2)+' 金再 D，留 '+reserveGold+' 金',next:'先核对新商店和星级',
      roll:{id:track.id,max:0,level:when,keep:reserveGold,stop:'等金币',threshold:reserveGold+2}};
    return {action:'先留钱，不刷新',budget:[reserve,'优先补现有对子'].filter(Boolean).join('，'),next:'核对主力星级和新商店'};
  }
  // Spend decisions are bound to the exact snapshot separately. This key only
  // determines when a new paid review is useful. Keep augment slots ordered.
  function reviewKey(c,goals,team){
    const sorted=xs=>[...xs].sort();
    const relevant=new Set([...team,...c.transition,...(c.smeech||[])]);
    const progress=goals.map(t=>[t.id,t.ready,t.blocked,t.fromPanel,t.reading?.stale,
      t.goldTarget&&!t.fromPanel&&t.value!=null?t.value>=t.goldTarget:t.value,t.target]);
    const plan=c.adapt;
    const direction=plan&&[plan.focus,plan.seek,plan.contested,sorted(plan.gear||[])];
    return JSON.stringify([c.version,c.round,c.level,direction,c.streak,c.investment_group,c.scouts,c.hp==null?null:[c.hp<=35,Math.floor(c.hp/10)],
      c.lock,c.lineup,c.formation,c.candidates[0]?.id,c.swap,c.trait_plan?.tracked||false,sorted(c.units.filter(id=>relevant.has(id))),
      sorted(c.pieces.filter(([id])=>relevant.has(id))),sorted(c.augments),c.choices,c.deployment,progress]);
  }
  // Keep the review clock separate from action validity. A new turn, an
  // actionable card or the result of a play can interrupt a long hold.
  function reviewSignal(c,goals,team){
    const relevant=new Set([...team,...c.transition,...(c.smeech||[])]);
    const sorted=xs=>[...xs].sort();
    return JSON.stringify([c.version,c.round,c.lock,c.lineup,c.formation,c.level,c.choices,c.streak,c.investment_group,c.scouts,sorted(c.augments),
      sorted(c.units.filter(id=>relevant.has(id))),sorted(c.pieces.filter(([id])=>relevant.has(id))),
      c.deployment,c.trait_plan?.tracked||false,goals.map(t=>[t.id,!!t.ready,!!t.blocked,!!t.met]),sorted(c.confirmed||[])]);
  }
  function reviewSchedule(turn,review,now){
    const {context:c,signal}=turn;
    const urgent=c.hp!=null&&c.hp<=35||c.adapt?.loss>=12;
    const acting=['buy','deploy','level','roll','augment'].includes(review?.action);
    const fallback=urgent?0:acting?1:turn.quest&&!turn.quest.ready?5:review?.action==='hold'?8:3;
    const suggested=review?.after;
    const seconds=Number.isInteger(suggested)&&suggested>=0&&suggested<=30?suggested:fallback;
    return {signal,hp:c.hp,until:now+1000*(urgent?Math.min(1,seconds):seconds)};
  }
  function reviewDelay(previous,turn,newCard,timer,now){
    if(!previous||previous.signal!==turn.signal||newCard)return 0;
    const hp=turn.context.hp;
    if(hp!=null&&previous.hp!=null&&hp<previous.hp&&(hp<=35||previous.hp-hp>=8))return 0;
    // Don't wait beyond the remaining preparation time. Never use the
    // countdown alone as a reason to call the provider again.
    const remaining=Number.isFinite(timer)&&timer>=0?Math.max(0,timer-3)*1000:Infinity;
    return Math.max(0,Math.min(previous.until-now,remaining));
  }
  // Pick only the rules that explain this turn. Their bodies live in the
  // native knowledge catalog. These keys grant no purchase or spend authority.
  function strategyKeys(b,r,play,blocked,route){
    if(b.choices.some(Boolean))return ['augment'];
    if(b.draft)return ['gear'];
    const {roll,upgrade,purchase}=play.tempo;
    const low=b.economy.hp!=null&&b.economy.hp<=35;
    const routeKey=route.focus?'chase':route.target===9?'nine':route.target===8&&route.carryPrice===4?'four':'';
    const cards=[blocked&&'unlock',purchase&&'shop',play.transfer&&'deploy',
      roll?.stopped&&'stop',low?'stabilize':play.money.pressure&&'pressure',
      !purchase&&upgrade&&'level',roll?.max&&'roll',
      (roll?.star||r.offer?.targets[0]?.merge)&&'merge',r.pressure>=1.5&&'contest',
      !blocked&&!low&&!roll?.stopped&&routeKey,play.gear.assigned.length&&'gear',play.transition.temporary&&'transition'].filter(Boolean);
    return cards.length?cards.slice(0,3):['save'];
  }
  function plan(db,b,r,rows,review,route,picks,history,watch,quest,recruits,priorRoll,synergy){
    const {h,i}=index(db),name=id=>h[id]?.name||'';
    const urgent=E.unique([...E.playable(r.c).map(u=>u.heroId),review?.waitingCarry]).map(id=>b.tasks[id]).filter(t=>t&&!t.ready)
      .sort((a,c)=>Number(!!c.fromPanel)-Number(!!a.fromPanel)||Number(!!c.deadline)-Number(!!a.deadline));
    const protect=urgent.flatMap(t=>b.units.filter(id=>h[t.id]?.unlock?.includes(name(id))||
      h[id]?.traits.some(trait=>h[t.id]?.unlock?.includes(trait))));
    const choices=rows.slice(0,3);
    if(!b.lock)for(const row of choices.slice(1))protect.push(...row.matched.map(u=>u.heroId));
    if(quest)protect.push(...quest.keep);
    if(synergy?.goal&&synergy.best)protect.push(...synergy.best.adds);
    if(review?.personal&&review.priorCarry&&!review.carry)protect.push(review.priorCarry);
    const move=swaps(db,b,r,review,watch,protect);
    if(quest&&(quest.remix||!quest.ready||quest.transfer)){
      // Never dismantle the temporary board or sell a unit mid-transition.
      move.best=move.sale=null;
      for(const p of move.bench){
        if(quest.transfer?.add===p.id)p.flag='上场';
        else if(!quest.ready&&quest.keep.includes(p.id))p.flag='解锁';
        else if(p.flag==='上场'||p.flag==='可卖')p.flag='';
      }
    }
    const inactive=b.combat||b.rolling||b.draft||b.choices.some(Boolean);
    if(inactive){move.best=null;move.sale=null;move.bench=[];}
    const s=move.best,sale=move.sale;
    const transfer=inactive?null:quest?.transfer?{...quest.transfer}:(s?{add:s.id,remove:s.off||null,slot:s.slot,
      reason:s.reason,step:(s.off?'下'+name(s.off)+'，上':'有空位上')+name(s.id),
      detail:s.reason+'，先核对星级和装备'+(s.off?'，换下的牌留在备战席':'')+'。'}:null);
    if(transfer){
      const on=b.pieces.find(p=>p[1]!=null&&p[0]===transfer.add),off=b.pieces.find(p=>p[1]==null&&p[0]===transfer.remove);
      if(on){transfer.slot=on[1];transfer.star=on[2];}
      if(off)transfer.offStar=off[2];
    }
    const gear=equipment(db,b,r,review,transfer,quest),money=chase(db,b,r,route,history);
    if(inactive)gear.assigned=[];
    const transition=transitionPlan(db,b,r,review,quest,recruits,route);
    const layout=positioning(db,b,r,review,s);
    const refresh=reroll(picks),pick=picks[0],g=gear.assigned[0],t=money.tracks[0];
    const draft=gear.draft.map(g=>i[g.id].name);
    const change=transfer?.step||'';
    const sell=sale?'备战席满，可卖 '+name(sale.id)+' · 先核对装备':'';
    const equip=g?.receiver?i[g.equipId].name+(g.temp?' 给 '+name(g.temp)+' 代拿':g.mode==='上场后'?' 等 '+name(g.heroId)+' 上场再给':' 给 '+name(g.heroId)):'';
    const aim=t?name(t.id)+(t.locked?' 待解锁':t.unknown?' 已见 '+t.have+' 张':' 还差 '+t.need+' 张'):'';
    const hex=pick?.score?'第 '+(pick.i+1)+' 项 · '+pick.name:'暂无明显偏好';
    const urgentTask=urgent.find(t=>t.fromPanel&&!t.reading?.stale||t.deadline)||
      urgent.find(t=>synergy?.hint&&t.id===synergy.goal&&!synergy.needLevel)||
      urgent.find(t=>t.min===b.economy.level+1||t.next?.includes('可补任务'));
    const mission=urgentTask?name(urgentTask.id)+' · '+(synergy?.hint&&urgentTask.id===synergy.goal&&synergy.hint||urgentTask.next||urgentTask.note):'';
    const carry=route.plan?.lead||E.playable(r.c).find(u=>u.isCarry)||E.playable(r.c)[0];
    const info=T.situation(E,b,r,history);
    const eligible=money.tracks.filter(u=>!u.locked&&!u.uncertain&&u.calc?.one!==0&&(!info.low||u.have<3||u.merge));
    const seek=(info.danger&&eligible.find(u=>u.merge===2&&info.level>=u.price+2))||eligible[0];
    route.situation=info;
    delete route.fill;
    delete route.fillFormation;
    if(!inactive&&!quest&&!transfer&&!r.offer&&info.level>0&&info.level<Math.min(10,route.target)&&
      info.known===info.level&&info.count===info.level){
      const after={...b,economy:{...b.economy,level:info.level+1}};
      const stage=E.transition(db,after,r);
      const next=swaps(db,after,r,stage,watch,protect).best;
      if(next&&!next.off){
        if(stage?.planned&&stage.ids.includes(next.id)&&!review?.ids.includes(next.id)){
          route.fillFormation=stage.planned;
        }
        const cell=positioning(db,b,r,stage,next).positions.find(p=>p.id===next.id);
        const used=occupiedCells(b);
        const free=cell&&used.length===info.count&&!used.some(([a,c])=>a===cell.row&&c===cell.col);
        route.fill={id:next.id,slot:next.slot,star:next.star,reason:next.reason,level:info.level+1,
          ...(free?{row:cell.row,col:cell.col}:{})};
      }
    }
    const key=b.round&&seek?JSON.stringify([b.round,r.c.compId,b.lock,b.economy.level,seek.id]):'';
    const prior=key&&priorRoll?.key===key?priorRoll:null;
    const stop=prior&&(prior.done||seek.have>prior.have)?Math.max(prior.keep,b.economy.gold??0):prior?.keep;
    const tempo=operatingAdvice(b,route,b.tasks[carry.heroId],quest,seek,r.offer,stop);
    if(quest?.dynamic||quest?.recovery||quest?.remix&&(transfer||quest.met&&!quest.ready)){
      delete tempo.upgrade;delete tempo.roll;delete tempo.saving;
      Object.assign(tempo,{action:quest.step,budget:quest.detail,next:'换人或结算后重新核对'});
    }
    if(route.fill&&!tempo.bank&&!tempo.guarding&&!tempo.roll?.max)tempo.fill=route.fill;
    if(!inactive&&!transfer&&!quest&&!r.offer&&!route.funds?.checking)nextCheckpoint(b,tempo,route,name);
    if(inactive)delete tempo.roll;
    tempo.window=key&&tempo.roll?.max?{key,keep:tempo.roll.keep,have:seek.have}:
      prior&&tempo.roll?.stopped?{...prior,done:true}:prior;
    const timing={id:tempo.roll?.id||'',max:tempo.roll?.max||0,keep:tempo.roll?.keep||0,
      level:!inactive&&!tempo.purchase&&tempo.upgrade?.gap===0};
    if(tempo.rush)timing.rush=true;
    if(tempo.stabilize)timing.stabilize=true;
    if(tempo.hold||tempo.bank)timing.hold=true;
    if(tempo.fill){
      timing.fill=tempo.fill.id;
      if(route.fillFormation)timing.fill_formation=route.fillFormation;
    }
    if(tempo.checkpoint)timing.checkpoint=tempo.checkpoint;
    if(tempo.roll?.max)tempo.focus='D '+tempo.roll.max+' 次内找'+name(tempo.roll.id)+'，'+tempo.roll.keep+' 金停';
    if(tempo.roll&&!tempo.roll.stopped&&!tempo.checkpoint)tempo.next=(tempo.roll.max?'找'+name(tempo.roll.id)+'，'+tempo.roll.stop:
      tempo.roll.threshold?'攒到 '+tempo.roll.threshold+' 金再找'+name(tempo.roll.id):tempo.roll.level+' 级再看'+name(tempo.roll.id)+'，按余额决定是否 D');
    if(tempo.fill&&!tempo.checkpoint)tempo.next='升 '+tempo.fill.level+' 级后补'+name(tempo.fill.id)+'，'+tempo.fill.reason+'。'+tempo.next;
    tempo.why=[route.funds?.cap===0&&'花到上头 · 无利息',
      route.funds?.xpPerBuy===6&&'升级咯！每次买 6 经验',route.funds?.xpPrice===3&&'上进心 · 每次 3 金',
      tempo.guarding?tempo.budget:route.funds?.protect&&route.funds.name+' 保留 '+route.funds.protect+' 金',info.summary,tempo.review].filter(Boolean).join(' · ');
    if(info.streak&&tempo.checkpoint&&!tempo.bank)tempo.action=T.streakLabel(info.streak)+' · '+tempo.action.replace('，先不 D','');
    if(!quest||quest.ready)route.next=tempo.action;
    const choice=b.choices.some(Boolean);
    const urgentNow=urgentTask&&!urgentTask.low&&mission;
    const immediate=choice?hex+(refresh!=null?' · 可刷第 '+(refresh+1)+' 格':''):
      b.draft?(draft.length?'优先 '+draft.join(' / '):'选秀 · 等待装备信息'):
      change||r.offer?.focus||sell||tempo.bank&&tempo.action||urgentNow||equip||tempo.focus||tempo.action;
    if(tempo.saving&&!inactive&&!quest&&immediate===tempo.action)timing.saving=tempo.saving;
    const card=route.plan?.byId.get(seek?.id);
    const adapt=route.plan?{target:route.target,focus:route.focus,seek:seek?.id||'',front:route.plan.front?.heroId||'',
      support:route.plan.support?.heroId||'',loss:route.plan.loss,gear:card?.items.slice(0,3)||[],
      seen:Math.round(card?.seen||0),contested:!!card?.contested}:undefined;
    const forecast=t?.calc?.finish==null?'':'按已知卡池和本轮预算模拟，搜齐'+name(t.id)+'约'+t.calc.finish+'%';
    const goal=route.focus?'目标 '+route.target+' 级追'+name(route.focus)+'三星':
      '目标 '+route.target+' 级，主力'+name(carry.heroId);
    const close=b.economy.level&&route.target<=b.economy.level+1;
    const memory=[change,tempo.action,tempo.why,tempo.budget,tempo.next,close&&goal,...gear.assigned.map(u=>u.tip),sell,close&&aim,close&&forecast,mission,layout.side?layout.note:'',b.draft&&draft.length?'选秀 '+draft.slice(0,2).join(' 或 '):'']
      .filter(Boolean).join('。').slice(0,205);
    const play={move,gear,money,layout,refresh,transfer,timing,change,sell,equip,aim,mission,missionId:urgentTask?.id,immediate,memory,draft,transition,tempo,adapt};
    play.adjustment=quest?.remix||quest?.dynamic?quest.detail:explain(db,b,r,play,route);
    play.goal=quest?.remix||quest?.dynamic?(quest.ready?'先稳九人口，再看补位':'九级同场激活九个非单人羁绊'):goal;
    play.strategies=strategyKeys(b,r,play,quest&&!quest.ready||urgent.some(t=>t.id===carry.heroId),route);
    return play;
  }
  function explain(db,b,r,play,route){
    const {h,i}=index(db),a=play.adapt;
    if(!a||b.choices.some(Boolean)||b.draft)return '';
    if(play.tempo.bank||play.tempo.checkpoint&&play.tempo.why)return play.tempo.why;
    if(play.tempo.saving&&play.tempo.upgrade&&b.economy.xp){
      const {gold,xp}=b.economy;
      return '当前 '+gold+' 金，升 '+play.tempo.upgrade.level+' 级还差 '+(xp[1]-xp[0])+' 经验';
    }
    const lead=route.plan.lead.heroId,gate=b.tasks[lead];
    if(gate&&!gate.ready&&h[lead])return h[lead].name+(gate.blocked?'形态互斥，保留过渡牌':'待解锁，先保留任务牌');
    const buy=r.offer?.budget&&r.offer.targets[0],id=buy?.heroId||a.seek;
    const card=route.plan.byId.get(id),who=h[id]?.name;
    const rival=route.plan.byId.get(lead),parts=[];
    if(buy)parts.push(buy.heroName+(buy.merge?'可合'+buy.merge+'星':'本店可拿'));
    if(a.loss>=12)parts.push('上轮掉 '+a.loss+' 血');
    else if(b.economy.hp!=null&&b.economy.hp<=35&&id===a.front)parts.push('剩 '+b.economy.hp+' 血，先补前排');
    if(who&&card){
      if(!buy&&card.merge)parts.push(who+'差一张合'+card.merge+'星');
      if(!buy&&h[lead]&&rival?.contested&&id!==lead){
        const pressure=rival.seen>=1?'对手约有 '+Math.round(rival.seen)+' 张'+h[lead].name:h[lead].name+'有同行';
        parts.push(pressure+'，先补'+who);
      }else if(card.contested&&card.h.heroStarNum===3)parts.push(who+'有同行，先保两星');
      if(card.items.length&&i[card.items[0]])parts.push(i[card.items[0]].name+'适合'+who);
      if(!buy&&!card.merge&&card.copies>=4)parts.push(who+'已持有 '+card.copies+' 张');
      if(!parts.length&&play.tempo.roll?.max){
        const star=card.copies>=3?3:2;
        parts.push((id===a.front?'前排':id===lead?'主力':'优先补强')+who+'还差 '+((star===3?9:3)-card.copies)+' 张合'+star+'星');
      }
      if(!buy&&play.tempo.upgrade&&!parts.length)parts.push(play.tempo.budget);
    }
    return parts.slice(0,2).join('，');
  }
  // Only attach art to the current, verified action. Never extract a name
  // from arbitrary strategy text or fall back to the previously seen hero.
  function overlayFocus({b,r,play,quest,recruits},line){
    if(b.combat||b.rolling||!line)return {};
    if(quest&&line===quest.step)return quest.focus;
    if(line===r.offer?.focus)return {shopHero:r.offer.targets[0].heroId};
    const buy=recruits.find(h=>line==='拿下'+h.heroName+' · '+h.price+' 金'&&b.shop.includes(h.heroId));
    if(buy)return {shopHero:buy.heroId};
    if(line===play.change)return {portrait:play.transfer?.add};
    if(line===play.tempo?.focus)return {portrait:play.tempo.roll.id};
    if(line===play.sell)return {portrait:play.move.sale?.id};
    if(line===play.equip)return {portrait:play.gear.assigned[0]?.receiver};
    if(line===play.mission)return {portrait:play.missionId};
    return {};
  }
  // Match only the canonical heading generated by the native action validator.
  // Free-form reasoning never supplies a hero, a cost or an item.
  function checkedRoll(db,b,roll,title){
    if(!roll?.max||!title)return;
    const name=index(db).h[roll.id]?.name;
    for(let n=1;n<=roll.max;n++){
      const keep=b.economy.gold-2*n;
      if(title==='最多 D '+n+' 次找'+name+' · '+keep+' 金停')return {...roll,max:n,keep};
    }
  }
  function hudPlan(db,{b,r,play,quest,swap},title=''){
    if(b.combat||b.rolling||b.draft||b.choices.some(Boolean)||swap||title.startsWith('考虑转向'))return;
    const {h,i}=index(db),{tempo,transfer}=play;
    const held=(id,bench)=>b.pieces.filter(p=>p[0]===id&&(p[1]!=null)===bench);
    const known=(id,bench)=>{
      const same=held(id,bench);
      return h[id]&&same.length===1&&trusted(same[0],b)?same[0]:null;
    };
    const add=transfer&&known(transfer.add,true);
    const change=(!title||title===transfer?.step)&&add&&add[1]===transfer.slot&&(!transfer.remove||known(transfer.remove,false))?
      {add:transfer.add,off:transfer.remove||'',slot:add[1]+1}:null;
    if(!tempo.bank&&quest&&!quest.ready&&!change&&(!quest.remix||quest.met||!quest.early))return;
    const gear=[];
    for(const g of play.gear.assigned){
      if(!i[g.equipId]||!h[g.heroId]||g.receiver&&g.receiver===change?.off)continue;
      const to=g.receiver||g.heroId;
      if(g.receiver&&!known(to,false)&&to!==change?.add)continue;
      gear.push({item:g.equipId,to,mode:!g.receiver?'save':g.temp?'loan':to===change?.add?'after':'give'});
    }
    const {upgrade:up,roll,fill}=tempo,{gold,level}=b.economy;
    let pace;
    if(!r.offer&&!tempo.purchase&&!b.shop.includes(roll?.id)&&Number.isInteger(gold)&&(level||tempo.bank)){
      const active=checkedRoll(db,b,roll,title);
      const allow=!title||title===transfer?.step;
      if(tempo.bank&&(allow||title==='先留钱，不刷新'))pace={kind:'bank',at:tempo.bank};
      else if(tempo.guarding&&up&&(allow||title==='先留钱，不刷新'))pace={kind:'level',level:up.level,at:up.threshold,now:false,fill:'',seek:'',when:0};
      else if(tempo.checkpoint&&!change&&(allow||title==='先留钱，不刷新')){
        const point=tempo.checkpoint;
        pace={kind:'plan',...point,fill:point.mode!=='wait'&&fill&&known(fill.id,true)?fill.id:''};
      }else if(tempo.saving){
        if(title==='先留钱，不刷新'||allow&&(play.immediate===tempo.action||change||gear.length))
          pace={kind:'save',level,at:tempo.saving};
      }else if(title==='先留钱，不刷新'||tempo.hold)pace={kind:'hold'};
      else if(active||allow&&roll?.max){
        const {id,max,keep,star}=active||roll;
        if(h[id]&&gold-2*max===keep)pace={kind:'roll',id,max,keep,star,...(tempo.stabilize?{stabilize:true}:{})};
      }else if((allow||title==='升到 '+up?.level+' 级 · 约 '+up?.cost+' 金')&&up&&!up.afterBuy){
        const later=roll?.level===up.level&&h[roll.id]?roll:null;
        pace={kind:'level',level:up.level,at:up.threshold,now:!up.gap,...(tempo.rush?{rush:true}:{}),
          ...(quest?.remix&&quest.prepare&&level===8&&b.economy.hp>35&&!quest.ready?{remix:true}:{}),
          fill:fill&&known(fill.id,true)?fill.id:'',seek:later?.id||'',when:later?.level||0};
      }else if(allow&&roll?.stopped)pace={kind:'done',id:roll.id};
      else if(allow&&roll?.threshold)pace={kind:'wait',at:roll.threshold,id:roll.id};
      else if(allow&&roll?.level===level+1)pace={kind:'later',level:roll.level,id:roll.id};
    }
    if(!change&&!gear.length&&!pace)return;
    return {change,gear,pace};
  }
  // Only game IDs and suggested cells go to the planner. Real pixel
  // anchors stay with the native renderer and are looked up at display time.
  function boardMarks(db,turn){
    const {b,play,r,quest,swap}=turn;
    if(!b.round||b.combat||b.rolling||b.draft||b.choices.some(Boolean)||swap)return [];
    const hud=hudPlan(db,turn);
    const unique=(id,bench)=>{
      const pieces=b.pieces.filter(p=>p[0]===id);
      return pieces.length===1&&(pieces[0][1]!=null)===bench&&trusted(pieces[0],b);
    };
    const marks=[];
    const move=hud?.change;
    if(move&&unique(move.add,true)&&(!move.off||unique(move.off,false)))
      marks.push({kind:'deploy',id:move.add,off:move.off});
    if(r.offer?.budget&&!quest?.transfer){
      const full=E.benchFull(b);
      for(const h of turn.recruits||r.offer.targets){
        const id=h.heroId;
        if(b.shop.includes(id)&&(!full||E.mergeStar(b,id))&&E.shopCost(b.economy.gold,h.price,b.funds)&&
          turn.context?.buyable?.includes(id)&&(!quest||quest.ready||quest.recruit.includes(id)))marks.push({kind:'shop',id});
      }
    }
    if(quest&&(!quest.ready||quest.recovery))return marks;
    for(const g of hud?.gear||[]){
      if(['give','loan'].includes(g.mode)&&unique(g.to,false)&&b.items.includes(g.item))
        marks.push({kind:'equip',id:g.to,item:g.item});
    }
    for(const id of E.unique([...E.playable(r.c).map(h=>h.heroId),...(turn.review?.personal?turn.review.ids:[])])){
      if(!unique(id,false)||id===move?.off)continue;
      const p=play.layout.positions.find(p=>p.id===id);
      // A manually created lineup may have no reference cell at all.
      marks.push({kind:'position',id,row:p?.row||0,col:p?.col||0});
    }
    return marks.slice(0,16);
  }
  function occupiedCells(b){
    // Estimate only when the feet of a field piece land near a unique
    // cell centre. An unidentified piece also makes a cell unsafe to mark.
    const cells=[];
    for(const [,slot,,x,y] of b.pieces){
      if(slot!=null||!Number.isFinite(x)||!Number.isFinite(y))continue;
      const row=Math.round((y+109-361)/65);
      const step=57+2*row,offset=row%2?-14:14;
      const col=4+Math.round((x-500-offset)/step);
      if(row<1||row>4||col<1||col>7||Math.abs(x-500-offset-(col-4)*step)>24||
        Math.abs(y+109-361-row*65)>24||cells.some(([r,c])=>r===row&&c===col))continue;
      cells.push([row,col]);
    }
    return cells;
  }
  function checkedMark(db,turn,mark,options){
    if(!mark)return;
    const marks=options||boardMarks(db,turn);
    const option=marks.find(m=>m.id===mark.id&&m.kind===mark.kind);
    if(!option)return;
    if(mark.kind==='shop')return Object.keys(mark).length===2?option:undefined;
    if(mark.kind==='deploy')return option.off===mark.off?option:undefined;
    if(mark.kind==='equip')return marks.find(m=>m.kind==='equip'&&m.id===mark.id&&m.item===mark.item);
    const {row,col}=mark;
    if(!Number.isInteger(row)||!Number.isInteger(col)||row<1||row>4||col<1||col>7||
      option.row&&option.row!==row||occupiedCells(turn.b).some(([r,c])=>r===row&&c===col)||
      turn.play.layout.positions.some(p=>p.id!==mark.id&&p.row===row&&p.col===col))return;
    return {...option,row,col};
  }
  const api={reviewSignal,reviewSchedule,reviewDelay,boardMarks,occupiedCells,checkedMark,plan,hudPlan,checkedRoll,operatingAdvice,levelBudget,transitionPlan,reviewKey,overlayFocus,odds,finishChance,scout,rivalSlot,reroll,chase,positioning,equipment,swaps};
  if(typeof module==='object'&&module.exports)module.exports=api;else root.Playbook=api;
})(globalThis);
