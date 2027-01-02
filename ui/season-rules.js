'use strict';
// Pure lookups. The desktop injects exactly the file used by native checks,
// before the first board. Offline tests load it directly without a WebView.
(function(root){
  const node=typeof module==='object'&&module.exports;
  const catalog=node?require('../src-tauri/season-rules.json'):root.__BUDDY_RULES__;
  function freeze(value){
    if(!value||typeof value!=='object'||Object.isFrozen(value))return;
    Object.freeze(value);
    for(const child of Object.values(value))freeze(child);
  }
  freeze(catalog);
  const rules=db=>Number.isSafeInteger(db?.set)?catalog?.[db.set]:undefined;
  const supportsPlans=db=>rules(db)?.plans===true;
  const economy=db=>rules(db)?.economy;
  // Only the bundled season rules can declare a pair mutually exclusive.
  function opposite(db,id){
    const pair=rules(db)?.exclusiveForms?.find(pair=>pair.some(h=>h.id===id));
    if(!pair||!pair.every(h=>db.heroes?.some(card=>card.id===h.id&&card.name===h.name)))return '';
    return pair.find(h=>h.id!==id)?.id||'';
  }
  // Detachable copies have the same looks and items as the original.
  function fieldCopy(db,p){
    return p.slot==null&&!!p.name&&!!rules(db)?.fieldCopies?.some(rule=>
      rule.id===p.name&&db.heroes?.some(h=>h.id===rule.id&&h.name===rule.name));
  }
  function formConflict(db,ids){
    for(const id of ids){
      const other=opposite(db,id);
      if(!other||!ids.includes(other))continue;
      const name=k=>db.heroes.find(h=>h.id===k).name;
      return name(id)+'与'+name(other)+'不能同时上场，请只保留一种形态';
    }
    return '';
  }
  function tiers(numList){
    if(typeof numList!=='string'||!/^[1-9]\d{0,2}(?:\|[1-9]\d{0,2})*$/.test(numList))return [];
    const steps=numList.split('|').map(Number);
    return steps.every((n,i)=>n<=255&&(!i||n>steps[i-1]))?steps:[];
  }
  function traitUnit(db,name){
    const traits=rules(db)?.traits;
    if(traits?.extraEvidence.includes(name))return '';
    return traits?.stars.includes(name)?'星':'人';
  }
  function traitWeight(db,name,star=1){
    const unit=traitUnit(db,name);
    return unit==='星'?star:unit?1:0;
  }
  function shop(db){
    const table=rules(db)?.shop;
    const patch=typeof db?.version==='string'&&/^(\d+\.\d+)[a-z]?$/i.exec(db.version);
    return table&&patch&&patch[1]===table.patch?table:undefined;
  }
  const shopRates=(db,level)=>Number.isInteger(level)?shop(db)?.rates[level]:undefined;
  // A maybe-protected ID can veto a discretionary interest loss. Awarding
  // the actual effect always requires the name and the confirmed selection.
  function pairRisk(db,ids){
    const e=economy(db);
    return !!e&&!!ids?.some(id=>e.reserve.some(r=>r.id===id)||e.cap.some(r=>r.value===0&&r.id===id));
  }
  const api={supportsPlans,economy,opposite,fieldCopy,formConflict,tiers,traitUnit,traitWeight,shop,shopRates,pairRisk};
  if(node)module.exports=api;else root.SeasonRules=api;
})(globalThis);
