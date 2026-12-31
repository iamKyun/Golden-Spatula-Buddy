'use strict';
// Match-scoped evidence only. No raw OCR, screenshots, opponent names or model prose.
(function(root){
  function funds(db,b){
    const checked=(id,name)=>db.set===19&&db.hex?.[id]===name;
    const picked=(id,name)=>checked(id,name)&&b.augments?.includes(id);
    const group=b.investmentGroup&&checked('20009','投资+')&&checked('30009','投资++');
    const name=picked('30009','投资++')?'投资++':picked('20009','投资+')?'投资+':group?'投资系列':'';
    const cap=picked('1003','花到上头')?0:picked('1713','对冲基金')?100:picked('30217','投资策略 II')?70:50;
    const xpPerBuy=picked('3008','升级咯！')?6:4,xpPrice=picked('30028','上进心')?3:4;
    return {protect:name?80:0,cap,name,xpPerBuy,xpPrice,checking:!!b.checkingInvestment&&!name&&checked('20009','投资+')&&checked('30009','投资++')};
  }
  function levelCost(xp,money){
    return Array.isArray(xp)&&xp.length===2&&xp.every(Number.isInteger)&&xp[0]>=0&&xp[1]>xp[0]&&xp[1]<=200?
      (money?.xpPrice||4)*Math.ceil((xp[1]-xp[0])/(money?.xpPerBuy||4)):null;
  }
  const reward=gold=>Number.isInteger(gold)?Math.max(0,Math.min(3,Math.floor(gold/10)-5)):null;
  const streakLabel=n=>n>0?n+' 连胜':n<0?-n+' 连败':'';
  // The round is painted separately. Keep zero gold and omit unknown readings.
  function scene(b){
    const {level,hp,gold,levelHeld}=b.economy||{};
    const valid=(n,min,max)=>Number.isInteger(n)&&n>=min&&n<=max;
    const parts=[valid(level,1,11)&&(levelHeld?'沿用':'')+level+'级',valid(hp,0,100)&&hp+'血',
      valid(gold,0,999)&&gold+'金',valid(b.streak,-30,30)&&streakLabel(b.streak).replace(' ','')].filter(Boolean);
    const line=parts.join(' · ');
    return line.length<=22?line:parts.join('·');
  }
  // Keep the accepted rounds in sync with coach/tools/tempo.rs. Treat a
  // missing, malformed or future observation as unusable, never as age zero.
  function turn(round){
    const m=typeof round==='string'&&/^([1-9]|10)-([1-7])$/.exec(round);
    return m?Number(m[1])*7+Number(m[2]):null;
  }
  function age(round,observed){
    const a=turn(round),b=turn(observed);
    return a!=null&&b!=null&&a>=b?a-b:Infinity;
  }
  function damage(round,hp,prev){
    const elapsed=age(round,prev?.round);
    if(elapsed!==1&&!(elapsed===2&&round.endsWith('-5')&&prev.round.endsWith('-3')))return null;
    if(![hp,prev.hp].every(n=>Number.isInteger(n)&&n>=0&&n<=100))return null;
    return Math.max(0,prev.hp-hp);
  }
  const checkpoint=round=>{
    if(turn(round)==null)return '';
    const [stage,step]=round.split('-').map(Number);
    if(stage<2||stage>6)return '';
    if(step>=6)return (stage+1)+'-2';
    if(stage>=3&&step===1)return stage+'-2';
    return step>=2&&step<=4?stage+'-5':'';
  };
  // Match a confirmed icon group to its own choice screen only. A seen
  // choice on its own never becomes an owned augment, even after a timeout.
  function tracker(){
    let pending=null,icons=[],priorText=[],lastRound='',streak=null,seen=null,manual=null;
    const blocked=new Set(),confirmed=new Set();
    let shared=[];
    const same=(a,b)=>a.length===b.length&&a.every((v,i)=>v===b[i]);
    const investment=g=>same(g,['20009','30009'])||g.length===1&&['20009','30009'].includes(g[0]);
    const reject=ids=>ids.some(id=>blocked.has(id));
    function confirm(ids,eligible=false){
      if(!ids.length||reject(ids)||ids.some(id=>confirmed.has(id)))return;
      const hit=eligible&&pending?ids.filter(id=>pending.ids.includes(id)):[];
      const key=ids.length===1?ids[0]:hit.length===1?hit[0]:'';
      if(key){
        if(confirmed.size>=8)return;
        confirmed.add(key);
        shared=shared.filter(g=>!g.includes(key));
        if(pending?.ids.includes(key))pending=null;
      }else if(!shared.some(g=>same(g,ids)))shared.push(ids);
    }
    function interrupt(){
      pending=null;icons=[];priorText=[];lastRound='';seen=streak=null;
    }
    function observe(db,f){
      if(!f.match||f.scout||f.replay||f.finished||f.lineupPage||f.draft||f.rolling||f.combat||!f.round){
        interrupt();return;
      }
      if(lastRound&&lastRound!==f.round)interrupt();
      lastRound=f.round;
      if(manual?.round!==f.round)manual=null;
      if(streak?.round!==f.round)streak=null;
      if(pending?.round!==f.round)pending=null;
      const valid=id=>typeof id==='string'&&!!db.hex?.[id];
      if(f.choices?.length){
        const previous=pending?.slots??icons.length;
        interrupt();pending={round:f.round,ids:f.choices.filter(valid),slots:previous};return;
      }
      if(Number.isInteger(f.streak)&&Math.abs(f.streak)<=30&&f.streak!==0){
        if(seen?.round===f.round&&seen.n===f.streak)streak={round:f.round,n:f.streak};
        else if(streak?.n!==f.streak)streak=null;
        seen={round:f.round,n:f.streak};
      }else seen=streak=null;
      const text=[...new Set((f.picked||[]).filter(valid))];
      for(const id of text)if(priorText.includes(id)||pending?.ids.includes(id)&&text.filter(x=>pending.ids.includes(x)).length===1)confirm([id]);
      priorText=text;
      const groups=(f.augmentIcons||[]).slice(0,3).map(g=>Array.isArray(g)&&g.every(valid)?[...new Set(g)].sort():[]);
      for(const [i,g] of groups.entries())if(g.length&&same(g,icons[i]||[])&&groups.filter(a=>same(a,g)).length===1){
        // Only a newly appended slot can disambiguate the most recent choice.
        confirm(g,i===pending?.slots&&i===groups.length-1);
      }
      icons=groups;
    }
    return {observe,values:round=>{
      const s=manual?.round===round?manual:streak?.round===round?streak:null;
      const investmentGroup=shared.some(investment);
      const checkingInvestment=!investmentGroup&&!confirmed.has('20009')&&!confirmed.has('30009')&&
        icons.some(g=>investment(g)&&!reject(g));
      return {augments:[...confirmed],uncertainHex:shared.map(g=>g.slice()),investmentGroup,checkingInvestment,
        streak:s?.n??null,streakManual:!!s&&s===manual};
    },choose(id){
      blocked.delete(id);pending=null;confirm([id]);
    },remove(id){
      confirmed.delete(id);
      for(const g of shared)if(g.includes(id))for(const x of g)blocked.add(x);
      shared=shared.filter(g=>!g.includes(id));
      blocked.add(id);pending=null;
    },setStreak(round,n){manual=Number.isInteger(n)&&Math.abs(n)<=30&&round?{round,n}:null;},
    interrupt};
  }
  // Estimate outside strength from *visible field units* on recent scouting
  // trips. A comp selection or unseen slot cannot supply a star or a result.
  function recentBoards(b){
    return (b.rivals||[]).filter(t=>t&&age(b.round,t.observed)<4&&
      [t.field,t.known,t.strong].every(Number.isInteger)&&t.field<=12&&t.known<=t.field&&t.strong>=0&&t.strong<=t.known);
  }
  function scouts(E,b,r){
    const ids=new Set(E.playable(r.c).map(t=>t.heroId));
    return recentBoards(b).slice(0,7).map(t=>({
      round:t.observed,field:t.field||0,known:t.known||0,strong:t.strong||0,
      overlap:E.unique(t.units||[]).filter(id=>ids.has(id)).slice(0,12).map(id=>[id,E.scoutedCopies(t,id)])
    }));
  }
  function situation(E,b,r,history){
    const {hp,level}=b.economy||{};
    const field=(b.pieces||[]).filter(p=>p[1]==null);
    const known=field.filter(p=>E.verifiedStar(p,b));
    const strong=known.filter(p=>p[2]>=2).length;
    const recent=recentBoards(b);
    const boards=recent.filter(t=>t.field>=3&&t.known===t.field);
    const comparable=known.length===field.length&&known.length>=3&&known.length<=level&&
      new Set(known.map(p=>p[0])).size===known.length;
    const behind=boards.filter(t=>comparable&&
      (t.field>field.length&&t.strong>=strong||t.strong>=strong+2&&t.field>=field.length)).length;
    const prev=history.findLast(t=>t.round!==b.round);
    const loss=damage(b.round,hp,prev);
    const streak=b.streak||0,low=hp!=null&&hp<=35;
    const danger=low||loss>=12||hp!=null&&(hp<=55&&streak<=-2||hp<=65&&behind>=2);
    const tempo=streak>=2&&hp!=null&&!low;
    const losing=streak<=-2&&!danger;
    const peers=r.contested?.filter(t=>t.pressure>=.5).length||0;
    const summary=[streakLabel(streak),loss>0&&'上轮掉 '+loss+' 血',low&&'仅剩 '+hp+' 血',
      behind&&'已看 '+boards.length+' 家，'+behind+' 家场面更强',peers&&'约 '+peers+' 家同行'].filter(Boolean).join(' · ');
    return {level,known:known.length,count:field.length,strong,damage:loss,streak,low,danger,tempo,losing,
      peers,behind,seen:recent.length,boards:boards.length,summary};
  }
  function reasoningLabel(id,fallback){
    const labels={default:'接口默认',enabled:'请求开启思考',none:'请求关闭思考',
      minimal:'请求极低档',low:'请求低档',medium:'请求中档',high:'请求高档',xhigh:'请求极高档',max:'请求最高档'};
    if(!Object.hasOwn(labels,id))return '';
    return labels[id]+(fallback?' → 接口默认':'');
  }
  // A zero in the sidebar reports a visible icon with an unreadable count.
  // It can affect the local ranking. If the ordering and actionable facts
  // stay the same, this flicker alone must not abort an in-flight reply.
  function decisionKey(context,checking=false){
    const {traits={},candidates=[],...rest}=context;
    const counts=Object.entries(traits).filter(([,n])=>n>0).sort(([a],[b])=>a<b?-1:a>b?1:0);
    return JSON.stringify([checking,rest,counts,candidates.map(c=>[c.id,c.rivals,c.needs])]);
  }
  // Snapshot the initial checkpoint and the final approved action per round.
  // Never feed free-form advice back as facts or mark an action as executed.
  function memory(){
    let key='',round='',now=null,prior=[];
    return {
      start(k,r){
        if(k!==key){key=k;prior=[];now=null;round='';}
        if(turn(r)==null)return;
        if(r!==round){
          if(now)prior.push(now);
          prior=prior.filter(t=>t.round!==r&&age(r,t.round)<=7).slice(-3);
          now=null;round=r;
        }
      },
      observe(plan){
        const {b,play}=plan;
        if(!b.round||b.round!==round||!b.economy.level||b.draft||b.choices.some(Boolean)||b.combat||b.rolling)return;
        const {tempo,transfer}=play;
        const action=transfer?'deploy':tempo.purchase?'buy':play.timing.level?'level':play.timing.max?'roll':'hold';
        const {level,hp,gold}=b.economy;
        const point=tempo.checkpoint;
        now={round,level,hp,gold,streak:b.streak||null,action,ai:now?.ai,
          at:point?.round||now?.at,mode:point?.mode||now?.mode,goal:point?.level||now?.goal,
          fill:point?tempo.fill?.id:now?.fill,protect:b.funds?.protect||0};
      },
      approved(action){
        if(now&&['buy','hold','roll','level','deploy','augment','pivot'].includes(action))now.ai=action;
      },
      previous(){return prior.map(t=>({...t}));}
    };
  }
  const api={funds,levelCost,reward,streakLabel,scene,turn,age,damage,checkpoint,tracker,situation,scouts,reasoningLabel,decisionKey,memory};
  if(typeof module==='object'&&module.exports)module.exports=api;else root.Tempo=api;
})(globalThis);
