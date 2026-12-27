'use strict';
// Pure, bounded decisions. Called on a changed full board, never from the rapid shop loop.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const catalog=new WeakMap();
  function index(db){
    if(!catalog.has(db))catalog.set(db,{
      h:Object.fromEntries(db.heroes.map(h=>[h.id,h])),
      i:Object.fromEntries(db.items.map(i=>[i.id,i])),
      tiers:Object.fromEntries(db.traits.map(t=>[t.name,String(t.numList||'').split('|').map(Number).filter(n=>n>0)]))
    });
    return catalog.get(db);
  }
  const trusted=(p,b)=>p[0]&&b.units.includes(p[0])&&p[5]>=82&&p[2]>=1&&p[2]<=3;
  const copies=p=>3**(p[2]-1);
  function counts(field,h){
    const traits={};
    for(const id of new Set(field))for(const name of h[id]?.traits||[])traits[name]=(traits[name]||0)+1;
    return traits;
  }
  function swaps(db,b,r,review,watch,protectedIds){
    const {h,tiers}=index(db),roster=E.playable(r.c),members=new Set(roster.map(u=>u.heroId));
    const field=b.pieces.filter(p=>p[1]==null),bench=b.pieces.filter(p=>p[1]!=null);
    const usable=p=>trusted(p,b)&&h[p[0]];
    const seen=field.filter(usable).map(p=>p[0]),before=counts(seen,h);
    const protect=new Set([...watch,...protectedIds,...members,...(review?.ids||[])]);
    const plans=[];
    const safe=field.every(usable)&&b.economy.level&&field.length<=b.economy.level;
    if(safe)for(const p of bench.filter(usable)){
      const id=p[0];
      if(!members.has(id)&&!review?.ids.includes(id))continue;
      for(const off of field.length<b.economy.level?[null]:field){
        if(off&&(off[2]>p[2]||protectedIds.includes(off[0])||roster.some(u=>u.heroId===off[0]&&E.core(u))))continue;
        const remain=field.filter(v=>v!==off).map(v=>v[0]);
        if(remain.includes(id))continue;
        const after=counts([...remain,id],h),gains=[],lost=[];
        for(const name of new Set([...Object.keys(before),...Object.keys(after)])){
          const was=b.traits[name]>0?b.traits[name]:before[name]||0;
          const now=Math.max(0,was+(after[name]||0)-(before[name]||0));
          for(const k of tiers[name]||[]){
            if(was<k&&now>=k)gains.push(k+name);
            if(was>=k&&now<k)lost.push(name);
          }
        }
        if(lost.length)continue;
        const upgrade=off&&off[0]===id&&off[2]<p[2];
        if(off&&!upgrade&&!gains.length&&(!members.has(id)||protect.has(off[0])))continue;
        const score=gains.length*5+Number(!!upgrade)*4+Number(members.has(id))*2+p[2];
        plans.push({id,off:off?.[0],slot:p[1],score,reason:gains.length?'开 '+gains.join('、'):upgrade?'换高星':off?'补目标阵容':'补空位'});
      }
    }
    const best=plans.sort((a,c)=>c.score-a.score)[0];
    const sale=bench.length===9&&safe?bench.filter(p=>usable(p)&&p[5]>=94&&p[2]===1&&!protect.has(p[0])&&
      !b.pieces.some(x=>x!==p&&x[0]===p[0])&&!b.shop.includes(p[0])&&!b.tasks[p[0]]?.fromPanel)
      .sort((a,c)=>h[a[0]].price-h[c[0]].price)[0]:null;
    return {best,sale:sale?{id:sale[0],slot:sale[1]}:null,bench:bench.map(p=>({
      slot:p[1],id:usable(p)?p[0]:'',flag:p[1]===best?.slot?'上场':p===sale?'可卖':usable(p)&&protect.has(p[0])?'保留':''
    }))};
  }
  function equipment(db,b,r,review){
    const {h,i}=index(db),members=E.playable(r.c),ordered=members.slice().sort((a,c)=>Number(!!c.isCarry)-Number(!!a.isCarry)||Number(!!E.core(c))-Number(!!E.core(a)));
    const rows=ordered.flatMap(u=>(r.c.equips||[]).filter(e=>e.heroId===u.heroId));
    const assigned=E.gear({equips:rows},b.items,i).filter(g=>g.type!=='part');
    const deployed=b.pieces.filter(p=>p[1]==null&&trusted(p,b));
    const temporary=deployed.filter(p=>!members.some(u=>u.heroId===p[0])).sort((p,q)=>q[2]-p[2]);
    for(const g of assigned){
      if(b.units.includes(g.heroId))continue;
      const role=members.find(u=>u.heroId===g.heroId)?.position?.split(',')[0];
      const fit=temporary.find(p=>db.heroStats?.[p[0]]?.recommendedEquips?.some(e=>e.equipId===g.equipId))||
        temporary.find(p=>role&&review?.build?.some(u=>u.heroBaseId===p[0]&&u.position?.split(',')[0]===role));
      if(fit)g.temp=fit[0];
    }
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
  // S19 19.2 reference only. Equal pool weights adjusted by observed copies, ignoring unrevealed shops.
  const rates={3:[75,25,0,0,0],4:[55,30,15,0,0],5:[45,33,20,2,0],6:[30,40,25,5,0],
    7:[16,30,43,10,1],8:[15,20,32,30,3],9:[10,17,25,33,15],10:[5,10,20,40,25]};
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
    if(db.set!==19||!/^19\.2[a-z]?$/i.test(db.version)||!rates[level]||!(price>=1&&price<=5)||b.tasks[id]&&!b.tasks[id].ready)return null;
    const per=[30,25,18,10,9][price-1],size=[14,13,14,13,8][price-1];
    const rivals=b.rivals.filter(x=>x&&E.age(b.round,x.observed)<7);
    const others=rivals.reduce((n,x)=>n+(x.copies?.[id]??Number(x.units?.includes(id)||false)),0);
    const left=Math.max(0,per-have-others);
    const pool=Math.max(1,(size+db.heroes.filter(h=>h.price===price&&h.unlock&&b.tasks[h.id]?.ready).length)*per-have-others);
    const chance=(tier,k)=>tier/100*Math.max(0,left-k)/Math.max(1,pool-k);
    const p=chance(rates[level][price-1],0);
    const next=rates[level+1]?chance(rates[level+1][price-1],0):null;
    const hit=(rate,n)=>{
      if(rate==null||n==null)return null;
      const x=(1-(1-rate)**(5*n))*100;
      return x>0&&x<.1?'<0.1':Math.round(x*10)/10;
    };
    let cost=0;
    for(let k=0;k<need;k++){
      const draw=chance(rates[level][price-1],k);
      if(!draw){cost=null;break;}
      cost+=2/(1-(1-draw)**5)+price;
    }
    const finish=budget==null?null:finishChance(rates[level][price-1],price,left,pool,need,budget);
    return {one:hit(p,1),next:hit(next,1),hit:hit(p,rolls),cost:cost==null?null:Math.round(cost),others,finish};
  }
  function chase(db,b,r,route,history){
    const {gold,hp,level}=b.economy,roster=E.playable(r.c),tracks=[];
    for(const h of roster){
      if(!E.core(h)&&h.heroStarNum!==3)continue;
      const id=h.heroId,goal=h.heroStarNum===3?9:3;
      const copiesSeen=b.pieces.filter(p=>p[0]===id&&trusted(p,b)).reduce((sum,p)=>sum+copies(p),0);
      const have=Math.max(copiesSeen,Number(b.units.includes(id)));
      if(have>=goal)continue;
      const need=goal-have;
      const rolls=Number.isInteger(gold)?Math.max(0,Math.floor((gold-route.floor-h.price)/2)):null;
      const calc=odds(db,b,id,have,need,rolls);
      const unknown=b.pieces.some(p=>!trusted(p,b))||have>0&&!copiesSeen;
      tracks.push({id,have,need,unknown,goal,price:h.price,rolls,calc,locked:b.tasks[id]&&!b.tasks[id].ready,
        score:Number(h.isCarry)*4+Number(goal===9)*2+Number(have>0)});
    }
    tracks.sort((a,c)=>Number(!!a.locked)-Number(!!c.locked)||c.score-a.score);
    const target=tracks[0];
    if(target?.calc&&!target.unknown&&Number.isInteger(gold)&&Number.isInteger(route.floor)){
      target.calc=odds(db,b,target.id,target.have,target.need,target.rolls,Math.max(0,gold-route.floor));
    }
    const losses=[];
    const rounds=[...history.filter(t=>t.round!==b.round),{round:b.round,hp}];
    for(let i=1;i<rounds.length;i++){
      const last=rounds[i-1],now=rounds[i];
      if(last.hp!=null&&now.hp!=null&&last.hp>now.hp&&E.age(now.round,last.round)===1)losses.push(last.hp-now.hp);
    }
    const danger=hp>0&&losses.length?Math.ceil(hp*losses.length/losses.reduce((a,b)=>a+b,0)):null;
    const t=tracks[0],low=hp!=null&&(hp<=35||danger!=null&&danger<=2);
    const canLevel=level&&route.cost!=null&&gold!=null&&gold>=route.cost;
    let advice=route.next;
    if(t&&!t.locked&&level){
      if(!low&&level<route.target&&t.calc?.next>t.calc.one)advice=canLevel&&gold-route.cost>=route.floor?'先升 '+(level+1)+' 级，约 '+route.cost+' 金':'存钱升 '+(level+1)+' 级，先不 D';
      else if(t.rolls===0&&!low)advice='到利息线，先停 D';
      else if(low)advice='先补两星稳血，成型停搜';
      else if(t.rolls>0&&level>=route.target)advice='最多 D '+t.rolls+' 次，留 '+t.price+' 金买牌';
    }
    return {tracks:tracks.slice(0,3),danger,advice};
  }

function positioning(db,b,r,review,swap){
    const {h}=index(db),team=E.playable(r.c),known=b.pieces.filter(p=>p[1]==null&&trusted(p,b)).map(p=>p[0]);
    if(swap){
      if(swap.off)known.splice(known.indexOf(swap.off),1);
      known.push(swap.id);
    }
    const side=b.rivals.filter(t=>t?.side&&E.age(b.round,t.observed)<4).reduce((sum,t)=>sum+t.side,0);
    const carry=team.find(u=>u.isCarry),col=Number(carry?.position?.split(',')[1]);
    const reflect=!!(side&&col&&Math.sign(col-4)===Math.sign(side));
    const positions=[];
    for(const id of known){
      const p=team.find(u=>u.heroId===id)||review?.build?.find(u=>u.heroBaseId===id);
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
    const seen={},pieces=(f.pieces||[]).filter(p=>p.name&&units.includes(p.name)&&p.confidence>=82);
    for(const p of pieces)if(p.star>=1&&p.star<=3)seen[p.name]=(seen[p.name]||0)+3**(p.star-1);
    const x=pieces.find(p=>p.name===carry&&p.slot==null)?.x;
    return {id:r.c.compId,units,observed:round,inferred:true,method:'画面推测',copies:seen,side:x>550?1:x<450?-1:0};
  }
  function rivalSlot(rivals,entry){
    const same=rivals.findIndex(t=>t?.inferred&&t.id===entry.id&&
      (entry.units.length===0||t.units.filter(id=>entry.units.includes(id)).length>=Math.ceil(Math.min(entry.units.length,t.units.length)*.5)));
    if(same>=0)return same;
    const free=rivals.findIndex(t=>!t||t.inferred&&E.age(entry.observed,t.observed)>=7);
    return free;
  }
  function reroll(picks){
    if(picks.length!==3||picks[0].score>=33)return null;
    const last=picks.at(-1);
    return last.score<13&&picks[0].score<25?last.i:null;
  }
  function plan(db,b,r,rows,review,route,picks,history,watch,quest){
    const {h,i}=index(db),name=id=>h[id]?.name||'';
    const urgent=E.playable(r.c).map(u=>b.tasks[u.heroId]).filter(t=>t&&!t.ready)
      .sort((a,c)=>Number(!!c.fromPanel)-Number(!!a.fromPanel)||Number(!!c.deadline)-Number(!!a.deadline));
    const protect=urgent.flatMap(t=>b.units.filter(id=>h[t.id]?.unlock?.includes(name(id))||
      h[id]?.traits.some(trait=>h[t.id]?.unlock?.includes(trait))));
    const choices=rows.slice(0,3);
    if(!b.lock)for(const row of choices.slice(1))protect.push(...row.matched.map(u=>u.heroId));
    if(quest)protect.push(...quest.keep);
    const move=swaps(db,b,r,review,watch,protect);
    if(quest&&(!quest.ready||quest.transfer)){
      // Never dismantle the temporary board or sell a unit mid-transition.
      move.best=move.sale=null;
      for(const p of move.bench){
        if(quest.transfer?.add===p.id)p.flag='上场';
        else if(!quest.ready&&quest.keep.includes(p.id))p.flag='解锁';
        else if(p.flag==='上场'||p.flag==='可卖')p.flag='';
      }
    }
    if(b.combat||b.rolling||b.draft||b.choices.some(Boolean)){move.best=null;move.sale=null;move.bench=[];}
    const gear=equipment(db,b,r,review),money=chase(db,b,r,route,history);
    const layout=positioning(db,b,r,review,move.best);
    const refresh=reroll(picks),pick=picks[0],g=gear.assigned[0],s=move.best,sale=move.sale,t=money.tracks[0];
    const draft=gear.draft.map(g=>i[g.id].name);
    const change=s?(s.off?'下 '+name(s.off)+'，':'')+'上 '+name(s.id)+' · '+s.reason:'';
    const sell=sale?'备战席满，可卖 '+name(sale.id)+' · 先核对装备':'';
    const equip=g?i[g.equipId].name+' 给 '+name(g.heroId)+(g.temp?'，'+name(g.temp)+' 先打工':''):'';
    const aim=t?name(t.id)+(t.locked?' 待解锁':t.unknown?' 已见 '+t.have+' 张':' 还差 '+t.need+' 张'):'';
    const hex=pick?.score?'第 '+(pick.i+1)+' 项 · '+pick.name:'暂无明显偏好';
    const urgentTask=urgent.find(t=>t.fromPanel||t.deadline||t.min===b.economy.level+1||t.next?.includes('可上场'));
    const mission=urgentTask?name(urgentTask.id)+' · '+(urgentTask.next||urgentTask.note):'';
    const choice=b.choices.some(Boolean);
    const immediate=choice?hex+(refresh!=null?' · 可刷第 '+(refresh+1)+' 格':''):
      b.draft?(draft.length?'优先 '+draft.join(' / '):'选秀 · 等待装备信息'):
      change||sell||mission||r.offer?.focus||equip||money.advice;
    const forecast=t?.calc?.finish==null?'':'按已知卡池和本轮预算模拟，搜齐'+name(t.id)+'约'+t.calc.finish+'%';
    const memory=[change,sell,equip,aim,forecast,money.advice,mission,layout.side?layout.note:'',draft.length?'选秀 '+draft.slice(0,2).join(' 或 '):'']
      .filter(Boolean).join('。').slice(0,205);
    return {move,gear,money,layout,refresh,change,sell,equip,aim,mission,missionId:urgentTask?.id,immediate,memory,draft};
  }
  // Only attach art to the current, verified action. Never extract a name
  // from arbitrary strategy text or fall back to the previously seen hero.
  function overlayFocus({b,r,play,quest,recruits},line){
    if(b.combat||b.rolling||!line)return {};
    if(quest&&line===quest.step)return quest.focus;
    if(line===r.offer?.focus)return {shopHero:r.offer.targets[0].heroId};
    const buy=recruits.find(h=>line==='拿下'+h.heroName+' · '+h.price+' 金'&&b.shop.includes(h.heroId));
    if(buy)return {shopHero:buy.heroId};
    if(line===play.change)return {portrait:play.move.best?.id};
    if(line===play.sell)return {portrait:play.move.sale?.id};
    if(line===play.equip)return {portrait:play.gear.assigned[0]?.heroId};
    if(line===play.mission)return {portrait:play.missionId};
    return {};
  }
  const api={plan,overlayFocus,odds,finishChance,scout,rivalSlot,reroll,chase,positioning,equipment,swaps};
  if(typeof module==='object'&&module.exports)module.exports=api;else root.Playbook=api;
})(globalThis);
