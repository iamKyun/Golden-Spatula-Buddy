// Keep observed requirements separate from actual unlocks. A combat trigger can fire
// after the current preparation frame, and a filled progress bar alone does not prove that it did.
(function(root){
  'use strict';
  const remix=typeof module==='object'?require('./smeech'):root.Smeech;
  const S=typeof module==='object'?require('./synergy'):root.Synergy;
  const {activeTraits}=S;
  const Rules=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const T=typeof module==='object'?require('./tempo'):root.Tempo;
  const catalog=new WeakMap();
  function index(db){
    if(!catalog.has(db)){
      const cards=Object.fromEntries(db.heroes.map(h=>[h.id,h]));
      const quests=db.heroes.filter(h=>h.unlock).map(h=>{
        const text=h.unlock, min=Number(text.match(/^(\d+)级起|^在(\d+)级及以上/)?.slice(1).find(Boolean)||0);
        const stars=Number(text.match(/(\d+)独特星级总数/)?.[1]||0);
        const count=Number(text.match(/(\d+)个不同的/)?.[1]||0);
        const gold=Number(text.match(/拥有(\d+)或更多金币/)?.[1]||0);
        const groups=[...text.matchAll(/【([^】]+)】/g)].map(m=>m[1]).filter(n=>db.traits.some(t=>t.name===n));
        const required=[...text.matchAll(/【([^】]+)】/g)].map(m=>m[1]).filter(n=>db.heroes.some(x=>x.name===n));
        const helpers=text.includes('2星')?db.heroes.filter(x=>required.includes(x.name)).map(x=>x.id):[];
        return {h,min,stars,count,gold,groups,required,helpers};
      });
      const tours=new Map((db.augments||[]).filter(a=>a.descText?.includes('棱彩任务')).map(a=>[String(a.id),a]));
      catalog.set(db,{cards,quests,tours});
    }
    return catalog.get(db);
  }
  const {opposite}=Rules;
  function describe(h){
    if(!h?.unlock)return '';
    return h.unlock.replace(/^(\d+)级起;/,'$1 级起 · ').replace(/。?;/g,'。')
      .replace(/(\d+)独特星级总数的([^。]+?)(弈子)?(?=。|，)/,'$2不同弈子合计 $1 星')
      .replace(/【|】/g,'').replace(/。$/,'');
  }
  // Per-match memory, never persisted. Only in-game completion text or repeated
  // observations of an available card can upgrade a counter to an unlock.
  const cumulative=new Set(['2559','2566','2567','4563','4565','5551','5554','5555','7550','7551','7553','7554']);
  function tracker(){
    let last={},latest='',hits=new Set(),suppressed=new Set();
    function clear(){last={};latest='';hits.clear();suppressed.clear();}
    function dismiss(id){delete last[id];suppressed.add(id);}
    function observe(db,frame,mode,now=Date.now()){
      if(mode!=='live')clear();
      if(db?.set!==19){clear();return;}
      if(!frame?.match||frame.choices?.some(Boolean)||frame.replay||frame.scout||frame.draft||frame.finished||frame.lineupPage||frame.seasonMismatch){
        hits.clear();
        for(const t of Object.values(last))if(!t.done)t.stale=true;
        return;
      }
      const cat=index(db),visible=new Set(),available=new Set(),updates=[];
      const seen=new Set([...(frame.shop||[]),...(frame.pieces||[]).filter(p=>p.confidence>=90&&frame.units?.includes(p.name)).map(p=>p.name)]);
      const claims=new Set([...seen,...(frame.missions||[]).filter(r=>r.done===true).map(r=>r.id)]);
      for(const r of frame.missions||[]){
        const id=r.id,h=cat.cards[id];
        if(!h?.unlock||suppressed.has(id))continue;
        const done=r.done===true;
        const numeric=Number.isInteger(r.current)&&Number.isInteger(r.total)&&r.current>=0&&r.total>0&&
          r.current<=r.total&&h.unlock.split('级起;').at(-1).split(';').some(s=>Number(s.split("件装备配备")[0].match(/\d+/g)?.at(-1))===r.total);
        if(!numeric&&(!done||r.current!=null||r.total!=null))continue;
        if(done&&numeric&&r.current!==r.total)continue;
        const old=last[id],other=opposite(db,id);
        if(old?.done||done&&other&&(last[other]?.done||claims.has(other)))continue;
        if(!done&&cumulative.has(id)&&old?.total===r.total&&old.current>r.current)continue;
        visible.add(id);
        if(!old||old.total!==r.total||old.current!==r.current||done)updates.push(id);
        last[id]={id,current:numeric?r.current:null,total:numeric?r.total:null,done,source:'panel',round:frame.round,at:now};
      }
      if(updates.length)latest=updates.length===1?updates[0]:'';
      if(mode==='live'){
        // A real purchase or a recent probe and full read agreeing on the
        // same shop slot are sufficient even when the player buys immediately.
        const corroborated=new Set(frame.combat?[]:(frame.verifiedShop||[]).filter(id=>frame.shop?.includes(id)));
        for(const event of frame.events||[]){
          if(event.kind==='buy'&&hits.has(event.id)&&!frame.combat){
            seen.add(event.id);corroborated.add(event.id);
          }
        }
        for(const id of seen){
          if(!cat.cards[id]?.unlock||suppressed.has(id))continue;
          const other=opposite(db,id);
          if(other&&(claims.has(other)||seen.has(other)))continue;
          available.add(id);
          if((hits.has(id)||corroborated.has(id))&&!last[id]?.done&&!last[other]?.done&&!visible.has(id))
            last[id]={id,done:true,source:'seen',round:frame.round,at:now};
        }
        hits=available;
      }
      for(const id of Object.keys(last)){
        const t=last[id];
        t.latest=id===latest;
        if(t.done){
          if(t.fresh!==false)t.fresh=t.source==='panel'&&(t.round&&frame.round?t.round===frame.round:now-t.at<20000);
          continue;
        }
        const stale=!visible.has(id);
        const different=t.round&&frame.round&&t.round!==frame.round;
        if(stale&&!cumulative.has(id)&&(different||now-t.at>6500)){delete last[id];continue;}
        t.stale=stale;
      }
    }
    function get(){
      return Object.fromEntries(Object.entries(last).map(([id,{at,round,...reading}])=>[id,reading]));
    }
    return {observe,get,clear,dismiss};
  }
  function actionFor(h,r){
    const n=r.total-r.current;
    if(!n)return h.id==='7550'?(r.total===5?'成员已齐，关注玛尔扎哈的伤害进度':'伤害已够，核对男爵乐团成员'):'等战斗结算，留 '+h.price+' 金买牌';
    switch(h.id){
      case '2559':return '保持高能流行激活，再施法 '+n+' 次';
      case '2566':return '保持高能流行激活，再拿 '+n+' 次击杀';
      case '2567':return '二阶段选秀前还差 '+n+' 次刷新，先看预算';
      case '4563':return '保留古典乐，还差 '+n+' 秒沉醉';
      case '4565':return '让霞继续上场，队伍还差 '+n+' 伤害';
      case '5551':return '继续积累珠光贵气，还差 '+n+' 点';
      case '5554':return '保留离子火花，再应援 '+n+' 次';
      case '5555':return '让霞继续上场，还差 '+n+' 玩家伤害';
      case '5560':return '结算前还差 '+n+' 金，先保利息';
      case '7550':return r.total===5?'再找 '+n+' 名男爵乐团成员':'让最强玛尔扎哈再打 '+n+' 伤害';
      case '7551':return '让霞继续上场，再赚 '+n+' 金利息';
      case '7552':return '再激活 '+n+' 个非单人羁绊';
      case '7553':return '保留合奏，对战中再触发 '+n+' 次灵光一闪';
      case '7554':return '保持高能流行，还差 '+n+' 热度';
      case '7560':return (r.total===4?'连胜':'连败')+'还差 '+n+' 场，先保血量';
    }
    if(h.unlock.includes('独特星级'))return '还差 '+n+' 星，优先合成目标羁绊的两星弈子';
    if(h.unlock.includes('个不同'))return '再上场 '+n+' 名不同的'+[...h.unlock.matchAll(/【([^】]+)】/g)].map(m=>m[1]).join('或')+'弈子';
    if(h.id==='4551')return '给术师或射手弈子装备锁子甲';
    if(h.id==='5552')return '让拉露恩或永恩升到两星';
    if(h.id==='5566')return '开战时前两排只放 1 名弈子';
    if(h.unlock.includes('装备')){
      const who=[...h.unlock.matchAll(/【([^】]+)】/g)].map(m=>m[1]).join('或');
      return '给'+(h.unlock.startsWith('2星')?'两星':'同一名')+who+'再穿 '+n+' 件装备';
    }
    return describe(h);
  }
  function inspect(db,b){
    const tasks={},tours=[];
    if(db?.set!==19)return {tasks,tours};
    const cat=index(db), roster=S.roster(db,b);
    const field=new Map(roster.field.map(id=>[id,roster.stars[id]]));
    const owned=new Set(b.units),shop=new Set(b.shop),marked=new Set(b.confirmed);
    const {level,gold}=b.economy||{};
    for(const {h,min,stars,count,gold:goal,groups,required,helpers} of cat.quests){
      const id=h.id,other=opposite(db,id),reading=b.readings?.[id];
      const inShop=Number.isInteger(gold)&&gold>=h.price+(b.funds?.protect||0)?'商店可拿':'商店有牌';
      const evidence=owned.has(id)?'已持有':shop.has(id)?inShop:reading?.done&&!reading.stale?'已解锁':marked.has(id)?'已确认':'';
      const opposed=other&&(owned.has(other)||shop.has(other)||marked.has(other)||b.readings?.[other]?.done&&!b.readings[other].stale);
      const conflict=!!opposed&&!!evidence;
      const status=conflict?'形态待核对':opposed?'形态互斥':evidence;
      const ready=!!evidence&&!opposed;
      const knownLevel=Number.isInteger(level)&&level>0;
      const low=min&&knownLevel&&level<min;
      let value=null,target=0,unit='',hint='',partial=false,next='';
      const special=id==='7552'&&h.name==='史密奇'&&h.unlock.startsWith('9级起;激活9个及以上的非单人羁绊');
      if(special){
        target=9;
        const field95=deployed(db,b,roster);
        value=field95.count;
        hint='同场激活 9 个非单人羁绊';
        if(value!=null)next=value>=9?'核对任务栏，等战斗结算':'估计还差 '+(9-value)+' 个羁绊';
      }else if(stars||count){
        target=stars||count;unit=stars?'星':'人';
        for(const [unitId,rank] of field){
          if(!cat.cards[unitId].traits?.some(t=>groups.includes(t)))continue;
          value=(value??0)+(stars?rank||1:1);
          if(stars&&!rank)partial=true;
        }
        hint='上场不同的'+groups.join('或')+'弈子，'+(stars?'合计 ':'凑齐 ')+target+' '+unit;
        const fits=key=>!field.has(key)&&cat.cards[key]?.traits?.some(t=>groups.includes(t));
        const bench=roster.bench.filter(fits).sort((a,z)=>roster.stars[z]-roster.stars[a])[0];
        const offer=[...shop].find(fits);
        if(value==null||value<target){
          if(bench)next='备战席的'+cat.cards[bench].name+'可补任务';
          else if(offer)next='商店有'+cat.cards[offer].name+'，可补任务';
          else if(value!=null)next='场上已识别 '+progressLabel(value,target,unit,partial);
        }
      }else if(goal){
        target=goal;unit='金';value=Number.isInteger(gold)?gold:null;
        hint='战斗结束时保留 '+goal+' 金';
        if(value!=null&&value<goal)next='目前还差 '+(goal-value)+' 金，先保利息';
      }else if(required.length&&h.unlock.includes('2星')){
        const hit=[...field].filter(([key])=>required.includes(cat.cards[key].name));
        if(hit.length)value=Math.max(...hit.map(([,rank])=>rank))||null;
        target=2;unit='星';
        if(value>=2&&h.unlock.includes('装备'))next='再核对该弈子身上的装备';
      }
      const deadline=h.name==='萨勒芬妮'&&Number((b.round||'').split('-')[0])>=3;
      const fromPanel=reading?.source==='panel'&&!status;
      const full=fromPanel&&reading.current===reading.total;
      if(fromPanel){
        value=reading.current;target=reading.total;unit='';partial=false;
        if(full||!next||!(stars||count)||next.startsWith('场上已识别')||reading.stale)next=actionFor(h,reading);
        if(reading.stale)next='按上次读数，'+next;
        else if(deadline&&!full)next='选秀已过，优先用现有牌过渡';
      }else if(status){
        next='';
        if(status==='已解锁'&&reading?.fresh)next='留 '+h.price+' 金，下次刷新留意'+h.name;
      }
      const check=hint||describe(h).replace(/^\d+ 级起 · /,'');
      const progress=status||value==null?'':progressLabel(value,target,unit,partial);
      const label=status||(fromPanel&&reading.stale?'上次读数':full&&!low?(h.id==='7550'?'核对另一项':'等结算'):deadline?'选秀已过':low?'还差 '+(min-level)+' 级':
        min&&!knownLevel?min+' 级起':progress||'待解锁');
      const note=fromPanel?(low?'先升到 '+min+' 级，'+(full?'留 '+h.price+' 金等结算':next):next):conflict?'两种形态的读数冲突，先核对商店和解锁记录':
        opposed?'已看到'+cat.cards[other].name+'，本局不能同时解锁':
        deadline?'核对第 2 阶段选秀前的刷新任务':low?'先到 '+min+' 级，'+check:
        value!=null&&value>=target?'核对任务是否已完成 · '+check:check;
      tasks[id]={id,reading,fromPanel,full,ready,blocked:!!opposed,conflict,marked:marked.has(id),label,note,next,
        min,low:!!low,level:knownLevel?level:null,value,target,progress,deadline,special,
        groups:stars||count?groups:undefined,byStars:!!stars,goldTarget:goal,helpers:status||full||value>=2?[]:helpers};
    }
    for(const id of b.augments||[]){
      const item=cat.tours.get(String(id));
      if(item)tours.push({name:item.name,goal:[...new Set(item.descText.split(/。 +/).at(-1).trim().split(/  +/))].join(' ')});
    }
    return {tasks,tours};
  }
  // The PC guide splits its unlock board and finished core across the same
  // grid. Bind the plan to a player-selected roster, never an OCR title.
  const core95=['4569','3566','3558','2556','4554','1551','5565','5567','5564'];
  const setup95=['1550','2550','2555','3552','4561','1562','2558','3554','3558'];
  const signature95=['伊莉丝','安妮','俄洛伊','布隆','梅尔','芸阿娜','卢锡安','巴德','奎桑提'];
  const ninth95=['3558','2553','1553','1559','1557','1561','3561'];
  function is95(c,b){
    const selected=c?.compId==='imported'?b.lock==='imported':!b.lock&&!!c?.archive?.carry&&b.main===c.compId;
    return c?.imported&&selected&&b.tasks?.['7552']?.special&&
      (remix.core(c)||c.heroes.length===core95.length&&core95.every(id=>c.heroes.some(u=>u.heroId===id)));
  }
  function enabled(t,count){
    // A positive live counter can prove a trait that a roster alone cannot.
    const tiers=Rules.tiers(t.numList),min=tiers[0];
    return min>0&&(min>1||tiers.length>1)&&count>=min;
  }
  function deployed(db,b,r=S.roster(db,b)){
    const placed=r.field,traits=r.traits(placed);
    const field=new Map(placed.map(id=>[id,r.stars[id]])),bench=new Set(r.bench);
    const bar=db.traits.filter(t=>enabled(t,b.traits?.[t.name]));
    // These observations can cover the same units. Never add their counts.
    const count=bar.length||placed.length?Math.max(bar.length,traits.length):null;
    return {count,placed,field,bench,safe:r.safe};
  }
  function split95(db,ids,temporary){
    return remix.valid(db,index(db).cards,ids,temporary,activeTraits);
  }
  function blueprint95(db,c){
    if(remix.core(c))return split95(db,c.heroes.map(u=>u.heroId),remix.setup);
    return db?.set===19&&c?.imported&&c.heroes.length===core95.length&&
      core95.every(id=>c.heroes.some(u=>u.heroId===id))&&index(db).cards['7552']?.name==='史密奇'&&
      index(db).cards['7552']?.unlock?.startsWith('9级起;激活9个及以上的非单人羁绊')&&
      setup95.every((id,i)=>index(db).cards[id]?.name===signature95[i])&&activeTraits(db,setup95).length>=9;
  }
  // Only propose a swap between two confirmed locations. The roster diagram
  // is not an observation and a shop card cannot be the incoming unit.
  function transfer95(db,b,observed,ready){
    const {field,bench,placed}=observed,{cards}=index(db),level=b.economy?.level;
    if(!observed.safe)return;
    const trusted=new Map();
    for(const [id,slot,star,,,confidence] of b.pieces||[]){
      if(!cards[id]||!b.units.includes(id)||!(confidence>=82)||!Number.isInteger(star)||star<1||star>4)continue;
      trusted.set(id,trusted.has(id)?null:{slot,star});
    }
    const on=id=>bench.has(id)&&!field.has(id)&&trusted.get(id)?.slot!=null;
    const off=id=>field.has(id)&&!bench.has(id)&&trusted.get(id)?.star<=2;
    const move=(add,remove,reason)=>({add,remove,step:(remove?'下'+cards[remove].name+'，上':'有空位上')+cards[add].name,
      detail:reason+'。先核对装备和星级，换下的牌留在备战席。'});
    if(ready){
      // Transfer in pairs where possible, keeping a working frontline and carry.
      const swaps=[['3558','2550','保留心之钢'],['2556','2555','配奎桑提开护卫'],['4554','3552','盖伦接前排'],
        ['4569','1550','补五杀乐队前排'],['3566','2550','与盖伦凑编舞师'],['5565','4561','与贾克斯凑电子舞曲'],
        ['5567','1562','泽丽接物理装'],['5564','2558','崔斯特接鬼索和法强装'],['1551','3554','纳尔配崔斯特开花式射手']];
      if(on('7552')&&!field.has('4554')&&(field.has('2558')||field.has('3554')||field.has('3566'))){
        const tmp=['1550','2550','2555'].find(id=>off(id)&&trusted.get(id).star===1);
        if(tmp)return move('7552',tmp,'史密奇先和'+(field.has('3566')?'佛耶戈开舞者':'爵士乐弈子过渡')+'，成型牌没齐先稳住');
      }
      if(level>=10&&on('7552')&&placed.length===9)return move('7552',null,'保留原九人，史密奇配佛耶戈开舞者');
      for(const [add,remove,why] of swaps){
        if(!on(add)||!off(remove)||trusted.get(add).star<trusted.get(remove).star&&cards[add].price<5)continue;
        if(add==='1551'&&!field.has('5564'))continue;
        return move(add,remove,why);
      }
      return;
    }
    if(level<9){
      if(level>=7&&on('3554')&&placed.length<level&&field.has('1562'))return move('3554',null,'巴德配芸阿娜，保留迅击鼓手');
      if(level>=8&&on('4561')&&off('1563')&&field.has('3554')&&field.has('1562')&&field.has('2550'))
        return move('4561','1563','梅尔与安妮保法师，巴德与芸阿娜保迅击鼓手');
      if(level>=8&&on('2558')&&field.has('3554')&&placed.length<level)return move('2558',null,'卢锡安配巴德开爵士乐');
      return;
    }
  }
  function nineGoal(db,c,b){
    return b.tasks?.['7552']?.special&&
      (b.traitFocus==='7552'||c.heroes.some(h=>!h.heroType&&h.heroId==='7552')||is95(c,b)&&blueprint95(db,c));
  }
  // A visible unrelated mission is only a preview. It cannot change the
  // player's lock, authorize a purchase or enter the executable nine route.
  function synergies(db,b,c,review,watch){
    if(db?.set!==19||b.combat||b.rolling||b.draft||b.choices?.some(Boolean))return;
    const task=b.tasks?.['7552'];
    const special=task&&!task.ready&&nineGoal(db,c,b);
    const goals=forComp(c,b).filter(t=>S.rule(t)&&(!t.special||special));
    if(review?.personal)for(const id of [...review.ids,review.waitingCarry]){
      const t=b.tasks[id];
      if(S.rule(t)&&!t.special&&!goals.includes(t))goals.push(t);
    }
    const candidate=focus(c,b),tracked=b.tasks?.[b.traitFocus];
    // A secondary objective can change the trial order, never the lock or
    // the authorized shop list. A required nine-trait route takes precedence.
    if(!special&&S.rule(tracked)&&!tracked.special&&!goals.includes(tracked))goals.unshift(tracked);
    if(special&&!goals.includes(task))goals.unshift(task);
    if(!goals.length&&S.rule(candidate)&&(!candidate.special||candidate.fromPanel))goals.push(candidate);
    if(!goals.length)return S.analyze(db,b,c,review,watch);
    const plans=goals.map(t=>S.analyze(db,b,c,review,watch,t)).filter(Boolean);
    // Compare tasks by what can actually be reached, rather than raw stars
    // versus headcount. Keep a fresh panel reading or an explicit focus first.
    const priority=p=>{
      if(p.goal===b.traitFocus&&(!special||p.nine))return -5;
      if(p.nine&&special&&(p.level>=9||is95(c,b)))return -4;
      if(candidate?.id===p.goal&&candidate.fromPanel&&!candidate.reading.stale)return -3;
      if(p.hold)return -2;
      const option=p.best;
      if(!option)return 100;
      const steps=option.adds.length+option.missing.length;
      return (p.needLevel?20+p.needLevel-p.level:0)+(option.complete?0:10+(p.target-option.value)/p.target)+
        option.source*2+steps*.1+option.cost*.01;
    };
    plans.sort((a,z)=>priority(a)-priority(z));
    const first=plans.shift();
    if(first)first.others=plans;
    return first;
  }
  function smeech(db,b,c,review,projection){
    if(db.set!==19||!nineGoal(db,c,b))return;
    const named=is95(c,b)&&blueprint95(db,c);
    const {cards}=index(db),task=b.tasks['7552'],hero=cards['7552'];
    const {level,gold,xp,hp}=b.economy||{},owned=new Set(b.units),shop=new Set(b.shop);
    const observed=deployed(db,b),{field,bench,placed,count:estimate}=observed;
    const dynamic=!task.ready&&level>=9;
    if(dynamic&&!projection)projection=synergies(db,b,c,review);
    if(!named)return dynamic?remix.unlock(db,b,c,observed,projection):undefined;
    if(remix.core(c))return dynamic?remix.unlock(db,b,c,observed,projection,remix.setup):
      remix.plan(db,b,observed,cards,review);
    const panel=task.fromPanel&&!task.reading.stale;
    const value=panel?task.value:estimate;
    const count=value==null?'待识别':(panel?'任务 ':'估计 ')+Math.min(9,value)+'/9';
    const ready=task.ready,met=level>=9&&value>=9,need=!ready&&!met;
    // A one-unit breakpoint in a future nine-piece lineup is not an early buy.
    // Count observed substitutes, but only look to the shop once the team is close.
    const nearNine=level>=9||level===8&&setup95.slice(0,8).filter(id=>owned.has(id)).length>=7;
    const available=ninth95.filter(id=>cards[id]&&(owned.has(id)||shop.has(id)&&(id===setup95[8]||nearNine)));
    const sort=id=>field.has(id)?0:owned.has(id)?1:shop.has(id)?2:3;
    const ninth=available.sort((a,b)=>sort(a)-sort(b)).find(id=>activeTraits(db,[...setup95.slice(0,8),id]).length>=9)||'3558';
    const ids=[...setup95.slice(0,8),ninth];
    if(dynamic)return {...remix.unlock(db,b,c,observed,projection,ids),ninth};
    const missing=ids.filter(id=>!owned.has(id));
    const names=list=>list.slice(0,3).map(id=>cards[id].name).join('、');
    const cost=T.levelCost(xp,b.funds);
    const base=activeTraits(db,setup95.slice(0,8));
    const extra=activeTraits(db,ids).filter(n=>!base.includes(n)).join('、');
    const price=hero.price;
    let phase,step,detail,focus={};
    if(ready){
      phase=owned.has(hero.id)?'已持有':'已解锁';
      if(shop.has(hero.id)&&!owned.has(hero.id))focus={portrait:hero.id};
      step=owned.has(hero.id)?'换回成型牌，补崔斯特和泽丽':
        shop.has(hero.id)?(gold>=price+(b.funds?.protect||0)?'商店有史密奇，留 '+price+' 金拿牌':'商店有史密奇，先核对金币'):
        '换回成型牌，留 '+price+' 金看下次商店';
      detail='停止留解锁挂件，按战力分批换回成型阵容。';
    }else{
      phase=level?level+' 级 → 9 级':'先到 9 级';
      step=hp!=null&&hp<=32?'先补两星稳血，暂缓换阵':
        level===8&&cost&&Number.isInteger(gold)?(gold>=cost+price+(b.funds?.protect||0)?'升 9 约 '+cost+' 金，留 '+price+' 金':'升 9 并留牌钱还差 '+(cost+price+(b.funds?.protect||0)-gold)+' 金'):
        level&&level>=7?'攒钱上 9，留解锁牌':'先用两星稳血，保利息上 9';
      detail=missing.length?'解锁组还缺 '+names(missing)+(missing.length>3?' 等 '+missing.length+' 张':'')+'，不专门刷牌。':'解锁组已持有，到 9 级再上场核对。';
    }
    const line='史密奇 · '+phase+(ready?'':' · '+count);
    const early=!ready&&level>=4&&level<=7&&cards['1563']?.name==='吉格斯'&&!owned.has('1563')&&!owned.has('4561');
    const keep=ready?[hero.id]:[...ids,...(early?['1563']:[])];
    const recruit=ready?[hero.id]:need?[...missing,...(early?['1563']:[])]:[];
    const pool=recruit.filter(id=>shop.has(id)&&!owned.has(id)).sort((a,b)=>cards[a].price-cards[b].price);
    const buy=pool.find(id=>Number.isInteger(gold)&&gold>=cards[id].price+(b.funds?.protect||0));
    if(need&&buy&&!b.combat&&!(hp!=null&&hp<=32)){
      const substitute=buy===ninth&&buy!==setup95[8];
      step='留 '+cards[buy].name+' · '+cards[buy].price+' 金，'+(substitute?'替补':'补')+(buy===ninth?extra:'解锁组');
      if(substitute)detail=cards[buy].name+'可临时替代奎桑提，补'+extra+'。已能开满九羁绊就跳过，结算后换回成型牌。';
      focus={portrait:buy};
    }
    const transfer=ready?(!shop.has(hero.id)||owned.has(hero.id))&&transfer95(db,b,observed,true):
      !met&&!(level<9&&hp!=null&&hp<=32)&&transfer95(db,b,observed,false);
    if(transfer){
      step=transfer.step;detail=transfer.detail;focus={portrait:transfer.add};
    }else if(ready&&owned.has(hero.id)&&level===9&&core95.every(id=>field.has(id))){
      step='九人已齐，留史密奇等 10 级';
      detail='想留史密奇可暂换无装备的一星盖伦，少编舞师、补舞者。前排不稳时别换。';
    }
    if(b.combat)step=ready?'下轮补成型牌':met?'等结算，确认后再换回成型牌':level>=9?'下一轮核对解锁组':'下一轮保经济上 9';
    return {ids,keep,recruit,transfer,panel,focus:b.combat?{}:focus,field:placed,bench:[...bench],ready,met,step,detail,line,count,value,ninth,phase};
  }
  function forComp(c,b){
    const rows=c.heroes.filter(h=>!h.heroType&&b.tasks?.[h.heroId])
      .sort((a,z)=>Number(!!z.isCarry)-Number(!!a.isCarry)||Number(!!z.isCore)-Number(!!a.isCore))
      .map(h=>b.tasks[h.heroId]);
    if(is95(c,b))rows.unshift(b.tasks['7552']);
    return rows;
  }
  function priority(c,b){
    const rows=forComp(c,b);
    const fresh=rows.find(t=>t.reading?.fresh&&t.label==='已解锁'&&t.next);
    const need=rows.filter(t=>!t.ready);
    return need.find(t=>t.blocked)||fresh||need.find(t=>t.id==='2567'&&!t.deadline&&b.round?.startsWith('2-'))||
      need.find(t=>t.fromPanel&&t.reading.latest&&!t.reading.stale)||need.find(t=>t.fromPanel&&!t.reading.stale)||
      need.find(t=>c.heroes.some(h=>h.isCarry&&h.heroId===t.id))||need.find(t=>!t.low&&!t.deadline)||need[0]||rows[0];
  }
  // A single visible task can be useful before the first good comp match.
  // Never let a list of unrelated unlocks choose the player's target.
  function focus(c,b){
    const target=priority(c,b);
    if(b.lock||b.main&&b.main===c.compId||target?.blocked||target?.fromPanel||target?.reading?.fresh)return target;
    const other=Object.values(b.tasks).filter(t=>t.fromPanel&&!t.reading.stale||t.reading?.fresh&&t.next);
    return other.length===1?other[0]:target;
  }
  function progressLabel(n,target,unit,partial){
    return (partial?'至少 ':'')+n+'/'+target+(unit?' '+unit:'');
  }
  const api={tracker,inspect,synergies,smeech,blueprint95,split95,isRemix:remix.core,activeTraits,forComp,priority,focus,describe,opposite};
  if(typeof module!=='undefined'&&module.exports)module.exports=api;
  else root.Season=api;
})(globalThis);
