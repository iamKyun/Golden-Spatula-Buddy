'use strict';
// Evaluate the actual lineup, never its title. Sample frequency is a tie-breaker,
// not an observation about what this player owns or has unlocked.
(function(root){
  function profile(E,c){
    const team=E.playable(c),lead=team.find(h=>h.isCarry)||team.find(h=>h.isCore)||team[0];
    const ids=new Set(team.map(h=>h.heroId)),stages=[];
    for(const stage of c.steps||[]){
      const n=stage.peopleNum;
      if(!Number.isInteger(n)||n<4||n>10)continue;
      const builds=(stage.builds||[]).filter(p=>p.sampleCount>0&&p.heroes?.length&&p.heroes.length<=n&&
        p.heroes.every(h=>h.heroBaseId&&!h.heroType)&&new Set(p.heroes.map(h=>h.heroBaseId)).size===p.heroes.length);
      const total=builds.reduce((v,p)=>v+Number(p.sampleCount),0);
      if(!total)continue;
      const weight=new Map();
      for(const p of builds)for(const u of p.heroes){
        const id=u.heroBaseId;
        if(ids.has(id))weight.set(id,(weight.get(id)||0)+p.sampleCount/total);
      }
      stages.push({n,weight,build:builds.reduce((a,b)=>a.sampleCount>=b.sampleCount?a:b)});
    }
    stages.sort((a,b)=>a.n-b.n);
    const geared=h=>(c.equips||[]).some(e=>e.heroId===h.heroId);
    const rest=team.filter(h=>h!==lead);
    const front=rest.filter(h=>/^[12],/.test(h.position||'')).sort((a,b)=>
      Number(!!E.core(b))-Number(!!E.core(a))||Number(geared(b))-Number(geared(a)))[0];
    const others=rest.filter(h=>h!==front);
    const support=others.find(E.core)||others.find(geared);
    return {team,lead,front,support,stages};
  }
  function assess(E,b,r,history){
    const plan=profile(E,r.c),{team,lead,front,support,stages}=plan;
    const {level,hp,gold}=b.economy||{},pieces=b.pieces||[];
    const low=hp!=null&&hp<=35;
    const prev=history.findLast(t=>t.round!==b.round);
    const loss=E.damage(b.round,hp,prev)??0;
    const urgent=low||loss>=12;
    const stage=stages.find(s=>s.n>=level);
    const rivals=(b.rivals||[]).filter(t=>t&&E.age(b.round,t.observed)<7);
    const evidence=team.map(h=>{
      const id=h.heroId,owned=pieces.filter(p=>p[0]===id);
      const stars=owned.map(p=>E.verifiedStar(p,b));
      const certain=stars.every(Boolean)&&(!b.units?.includes(id)||stars.length>0);
      const copies=certain?stars.reduce((n,v)=>n+3**(v-1),0):0;
      const field=owned.some((p,i)=>p[1]==null&&stars[i]>=2);
      const info=E.mergeInfo(b,id),merge=info?.merge||0;
      const items=(r.gears||[]).filter(g=>g.heroId===id&&g.type!=='part').map(g=>g.equipId);
      const seen=rivals.reduce((sum,t)=>{
        const count=E.scoutedCopies(t,id);
        return sum+count*(E.age(b.round,t.observed)>=4?.4:1);
      },0);
      // A single opposing two-star is less competition for a cheap unit.
      // These are priority penalties, not a claim about the remaining pool.
      const contested=seen>=Math.max(3,7-h.price)||r.pressure>=1.5&&(h===lead||seen>=1);
      const allowed=!b.tasks?.[id]||b.tasks[id].ready;
      const needed=!stars.includes(3)&&(!stars.includes(2)||h.heroStarNum===3&&!contested);
      const sample=stage?.weight.get(id)||0;
      const importance=h===lead?4:E.core(h)?2:h===front||h===support?1:0;
      const fit=importance+Math.min(2,items.length)*3+(field?0:sample)+
        (h===front&&!field&&urgent?3:0)-Math.min(4,seen*.85);
      return {id,h,certain,copies,merge,...info,field,items,seen,contested,allowed,needed,fit,sample};
    });
    const candidates=evidence.filter(x=>x.h.heroStarNum===3&&x.h.price>=1&&x.h.price<=3);
    const main=candidates.filter(x=>E.core(x.h));
    const chase=(main.length?main:candidates).filter(x=>x.allowed&&x.certain&&x.needed&&!x.contested&&
      !(r.pressure>=1.5&&!x.copies)&&(!low||x.copies<3||x.merge===3));
    const score=x=>x.fit+Math.min(8,x.copies)*.9+(x.merge===3?8:0)+(x.h.price+4===level?1:0);
    const focus=chase.sort((a,b)=>score(b)-score(a)||b.h.price-a.h.price)[0];
    const stable=level>=8&&team.length>level&&evidence.filter(x=>E.core(x.h)||x.h===lead||x.h===front)
      .every(x=>x.field);
    const target=focus?focus.h.price+4:stable?Math.min(level+1,10):lead.price>=5?9:8;
    const eligible=evidence.filter(x=>x.allowed&&x.certain&&x.needed&&x.h.price>0&&x.h.price<=5);
    // Retain a few options for a shop. Never treat the other four shelf cards
    // as additional held copies, nor combine alternative sample lineups.
    for(const x of eligible){
      const upgrade=x.merge===2&&(urgent||level>=target)?(urgent?16:4):x.merge?3:0;
      x.score=x.fit+upgrade+Number(x.copies>0)+(focus===x?6:0)+
        (focus===x&&x.copies>=6?4:0)+(x.h===front&&urgent?2:0);
      x.limit=low?3:x.contested&&!x.merge?2:x.merge||x.copies>=6||urgent?5:
        x.items.length||x.copies?4:gold>=70?4:3;
    }
    const byId=new Map(evidence.map(x=>[x.id,x]));
    // Reaching the preferred shop level is not a cap on fielding one more
    // owned unit. Only a later trial can tell whether that slot is worth it.
    const nextLevel=Number.isInteger(level)&&level>=1&&level<10&&!b.economy.levelHeld?level+1:null;
    return {...plan,target,nextLevel,stable,focus:focus?.h,loss,urgent,byId};
  }
  // Trials are pure and keyed. Changing evaluation order must not change a
  // choice or advance a pending deployment / roll counter.
  function choosePlan(goal,danger,options){
    const up=options.find(o=>o.key==='level'),roll=options.find(o=>o.key==='roll');
    if(!up)return roll?'roll':'hold';
    const finishPair=roll?.star===2;
    if(up.now){
      if(finishPair&&(goal==='safe'||danger&&goal!=='win'))return 'roll';
      return 'level';
    }
    if(!roll)return 'hold';
    // Only defer an affordable search for a reachable breakpoint. An
    // arbitrary high-level plan must not suppress a needed two-star.
    if(!danger&&goal==='win'&&up.gap<=roll.cost)return 'hold';
    return 'roll';
  }
  const api={profile,assess,choosePlan};
  if(typeof module==='object'&&module.exports)module.exports=api;else root.Strategy=api;
})(globalThis);
