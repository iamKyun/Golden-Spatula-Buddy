// Keep observed requirements separate from actual unlocks. A combat trigger can fire
// after the current preparation frame, and cumulative counters are not visible here.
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
      const id=h.id,other=opposite(id);
      const status=owned.has(id)?'已持有':shop.has(id)?'商店可拿':marked.has(id)?'已确认':
        other&&(owned.has(other)||shop.has(other)||marked.has(other))?'形态互斥':'';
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
      const check=hint||describe(h).replace(/^\d+ 级起 · /,'');
      const progress=value==null?'':progressLabel(value,target,unit,partial);
      const label=status||(deadline?'选秀已过':low?'还差 '+(min-level)+' 级':
        min&&!knownLevel?min+' 级起':progress||'待确认');
      const note=status==='形态互斥'?'另一形态已出现，本局不能同时解锁':
        deadline?'核对第 2 阶段选秀前的刷新任务':low?'先到 '+min+' 级，'+check:
        value!=null&&value>=target?'核对任务是否已完成 · '+check:check;
      tasks[id]={id,ready,blocked:status==='形态互斥',marked:marked.has(id),label,note,next,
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
    const need=rows.filter(t=>!t.ready);
    return need.find(t=>t.blocked)||need.find(t=>t.id==='2567'&&!t.deadline&&b.round?.startsWith('2-'))||
      need.find(t=>c.heroes.some(h=>h.isCarry&&h.heroId===t.id))||need.find(t=>!t.low&&!t.deadline)||need[0]||rows[0];
  }
  function progressLabel(n,target,unit,partial){
    return (partial?'至少 ':'')+n+'/'+target+' '+unit;
  }
  const api={inspect,forComp,priority,describe,opposite};
  if(typeof module!=='undefined'&&module.exports)module.exports=api;
  else root.Season=api;
})(globalThis);
