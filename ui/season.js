// Keep observed requirements separate from actual unlocks. A combat trigger can fire
// after the current preparation frame, and a filled progress bar alone does not prove that it did.
(function(root){
  'use strict';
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
        return {h,min,stars,count,gold,groups,required};
      });
      const tours=new Map((db.augments||[]).filter(a=>a.descText?.includes('棱彩任务')).map(a=>[String(a.id),a]));
      catalog.set(db,{cards,quests,tours});
    }
    return catalog.get(db);
  }
  const opposite=id=>id==='5550'?'5551':id==='5551'?'5550':'';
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
      if(!frame?.match||frame.choices?.some(Boolean)){
        hits.clear();
        for(const t of Object.values(last))if(!t.done)t.stale=true;
        return;
      }
      const cat=index(db),visible=new Set(),available=new Set(),updates=[];
      for(const r of frame.missions||[]){
        const id=r.id,h=cat.cards[id];
        if(!h?.unlock||suppressed.has(id))continue;
        const done=r.done===true;
        const numeric=Number.isInteger(r.current)&&Number.isInteger(r.total)&&r.current>=0&&r.total>0&&
          r.current<=r.total&&h.unlock.split('级起;').at(-1).split(';').some(s=>Number(s.split("件装备配备")[0].match(/\d+/g)?.at(-1))===r.total);
        if(!numeric&&(!done||r.current!=null||r.total!=null))continue;
        if(done&&numeric&&r.current!==r.total)continue;
        const old=last[id];
        if(old?.done||(done&&last[opposite(id)]?.done))continue;
        if(!done&&cumulative.has(id)&&old?.total===r.total&&old.current>r.current)continue;
        visible.add(id);
        if(!old||old.total!==r.total||old.current!==r.current||done)updates.push(id);
        last[id]={id,current:numeric?r.current:null,total:numeric?r.total:null,done,source:'panel',round:frame.round,at:now};
      }
      if(updates.length)latest=updates.length===1?updates[0]:'';
      if(mode==='live'){
        const seen=new Set([...(frame.shop||[]),...(frame.pieces||[]).filter(p=>p.confidence>=90&&frame.units?.includes(p.name)).map(p=>p.name)]);
        for(const id of seen){
          if(!cat.cards[id]?.unlock||suppressed.has(id))continue;
          available.add(id);
          if(hits.has(id)&&!last[id]?.done&&!last[opposite(id)]?.done&&!visible.has(id))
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
    const cat=index(db), field=new Map();
    const owned=new Set(b.units),shop=new Set(b.shop),marked=new Set(b.confirmed);
    const {level,gold}=b.economy||{};
    for(const [id,slot,stars] of b.pieces||[]){
      if(slot!=null||!owned.has(id)||!cat.cards[id])continue;
      const rank=Number.isInteger(stars)&&stars>=1&&stars<=4?stars:0;
      field.set(id,Math.max(field.get(id)||0,rank));
    }
    for(const {h,min,stars,count,gold:goal,groups,required} of cat.quests){
      const id=h.id,other=opposite(id),reading=b.readings?.[id];
      const inShop=Number.isInteger(gold)&&gold>=h.price?'商店可拿':'商店有牌';
      const status=owned.has(id)?'已持有':shop.has(id)?inShop:reading?.done?'已解锁':marked.has(id)?'已确认':
        other&&(owned.has(other)||shop.has(other)||marked.has(other)||b.readings?.[other]?.done)?'形态互斥':'';
      const ready=!!status&&status!=='形态互斥';
      const knownLevel=Number.isInteger(level)&&level>0;
      const low=min&&knownLevel&&level<min;
      let value=null,target=0,unit='',hint='',partial=false,next='';
      if(stars||count){
        target=stars||count;unit=stars?'星':'人';
        for(const [unitId,rank] of field){
          if(!cat.cards[unitId].traits?.some(t=>groups.includes(t)))continue;
          value=(value??0)+(stars?rank||1:1);
          if(stars&&!rank)partial=true;
        }
        hint='上场不同的'+groups.join('或')+'弈子，'+(stars?'合计 ':'凑齐 ')+target+' '+unit;
        const fits=key=>!field.has(key)&&cat.cards[key]?.traits?.some(t=>groups.includes(t));
        const bench=(b.pieces||[]).find(([key,slot])=>slot!=null&&owned.has(key)&&fits(key));
        const offer=[...shop].find(fits);
        if(value==null||value<target){
          if(bench)next='备战席的'+cat.cards[bench[0]].name+'可上场';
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
      const note=fromPanel?(low?'先升到 '+min+' 级，'+(full?'留 '+h.price+' 金等结算':next):next):status==='形态互斥'?'另一形态已出现，本局不能同时解锁':
        deadline?'核对第 2 阶段选秀前的刷新任务':low?'先到 '+min+' 级，'+check:
        value!=null&&value>=target?'核对任务是否已完成 · '+check:check;
      tasks[id]={id,reading,fromPanel,full,ready,blocked:status==='形态互斥',marked:marked.has(id),label,note,next,
        min,low:!!low,level:knownLevel?level:null,value,target,progress,deadline};
    }
    for(const id of b.augments||[]){
      const item=cat.tours.get(String(id));
      if(item)tours.push({name:item.name,goal:[...new Set(item.descText.split(/。 +/).at(-1).trim().split(/  +/))].join(' ')});
    }
    return {tasks,tours};
  }
  function forComp(c,b){
    return c.heroes.filter(h=>!h.heroType&&b.tasks?.[h.heroId])
      .sort((a,z)=>Number(!!z.isCarry)-Number(!!a.isCarry)||Number(!!z.isCore)-Number(!!a.isCore))
      .map(h=>b.tasks[h.heroId]);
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
    if(b.lock||target?.blocked||target?.fromPanel||target?.reading?.fresh)return target;
    const other=Object.values(b.tasks).filter(t=>t.fromPanel&&!t.reading.stale||t.reading?.fresh&&t.next);
    return other.length===1?other[0]:target;
  }
  function progressLabel(n,target,unit,partial){
    return (partial?'至少 ':'')+n+'/'+target+(unit?' '+unit:'');
  }
  const api={tracker,inspect,forComp,priority,focus,describe,opposite};
  if(typeof module!=='undefined'&&module.exports)module.exports=api;
  else root.Season=api;
})(globalThis);
