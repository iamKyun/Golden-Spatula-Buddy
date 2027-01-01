'use strict';
// An advisory only. Automatic ranking can use shop offers, personal preferences
// and patch statistics. None of those constitute a piece, item or chosen augment.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;

  function observed(values,read){
    return new Set(Array.isArray(values)&&Array.isArray(read)?
      values.filter(id=>typeof id==='string'&&read.includes(id)):[]);
  }
  function evidence(db,b){
    const stars=new Map(),field=new Set();
    if(!Array.isArray(b.units)||!Array.isArray(b.pieces)||b.pieces.some(p=>!Array.isArray(p)))return;
    for(const p of b.pieces){
      const [id,slot,,x,y,confidence]=p;
      if(!Number.isInteger(confidence)||confidence>100||!E.verifiedStar(p,b))continue;
      if(slot==null){
        if(slot!==null||![x,y].every(n=>Number.isInteger(n)&&n>=0))continue;
        field.add(id);
      }
      stars.set(id,Math.max(stars.get(id)||0,p[2]));
    }
    const items=observed(b.items,b.observedItems),augments=observed(b.augments,b.observedAugments);
    for(const id of augments){
      const name=db.hex?.[id],entries=db.augments?.filter(a=>a.id===id);
      if(!name||entries?.length!==1||entries[0].name!==name||b.uncertainHex?.some(g=>g.includes(id)))augments.delete(id);
    }
    return {stars,field,items,augments};
  }

  function members(db,c,cards){
    if(typeof c?.compId!=='string'||!c.compId||!c.name||!Array.isArray(c.heroes))return;
    const team=E.playable(c);
    if(!team.length||new Set(team.map(h=>h.heroId)).size!==team.length)return;
    if(team.some(h=>!h.heroName||cards.get(h.heroId)?.name!==h.heroName))return;
    if(c.imported){
      const a=c.archive;
      if(!a||a.set!==db.set||a.id!==c.compId||!a.id.startsWith('mine-')||a.id==='mine-current'||a.estimated||
        a.units?.length!==team.length||!team.every(h=>a.units.some(([id,name])=>id===h.heroId&&name===h.heroName)))return;
    }else if(!db.comps.includes(c))return;
    return team;
  }

  function propose(db,b,rows){
    if(!b||b.lock||b.manual||b.previewOnly||b.combat||b.rolling||b.draft||b.choices?.some(Boolean)||
      !Array.isArray(rows)||rows.length<2||!Array.isArray(db?.heroes)||!Array.isArray(db.comps))return null;
    const cards=new Map();
    for(const h of db.heroes)cards.set(h.id,cards.has(h.id)?null:h);
    const top=rows[0],c=top?.c,team=members(db,c,cards),seen=evidence(db,b);
    if(!team||!seen||!Number.isFinite(top.score)||top.required?.length||top.pressure>=1.5)return null;
    const leads=team.filter(h=>h.isCarry),lead=leads[0]?.heroId;
    if(leads.length!==1||!seen.stars.has(lead)||c.imported&&c.archive.carry!==lead)return null;
    const rivals=E.competition(c,b.rivals,b.round);
    if(rivals.filter(r=>r.shared&&E.rivalAge(b.round,r)<4).length>=2||
      rivals.reduce((n,r)=>n+r.pressure,0)>=1.5)return null;
    const held=h=>seen.stars.has(h.heroId);
    const owned=team.filter(held),count=owned.length;
    if(count<4||2*count<team.length||owned.filter(h=>seen.field.has(h.heroId)).length<2||
      seen.stars.get(lead)<2&&!owned.some(h=>h.heroId!==lead&&E.core(h)))return null;
    for(const h of team){
      const id=h.heroId,task=b.tasks?.[id];
      if(task&&(task.blocked||!task.ready))return null;
      if(!held(h)&&(task||cards.get(id).unlock)){
        const proof=task?.reading;
        if(!proof?.done||proof.stale||proof.source!=='panel'||proof.id!==id)return null;
      }
    }

    // Only explicit requirements are meaningful. A popular augment in the
    // composition's sample list is not proof of a specific synergy.
    const required=c.conditions||[];
    if(required.some(t=>t.type!=='hex'||!seen.augments.has(String(t.value))))return null;
    const hex=required.map(t=>String(t.value)).sort();
    const item=db.items?.find(i=>i.type==='成型装备'&&i.name&&seen.items.has(i.id)&&
      c.equips?.some(e=>e.heroId===lead&&e.equipId===i.id));
    if(item&&db.items.filter(i=>i.id===item.id).length!==1||!item&&!hex.length)return null;

    // Clear Mains' automatic-selection hysteresis, then independently require
    // one more *distinct* member both absolutely and at equal team size.
    let runner=0;
    for(const row of rows.slice(1)){
      const other=members(db,row?.c,cards);
      if(!other||row.c.compId===c.compId||!Number.isFinite(row.score)||top.score-row.score<.065)return null;
      const n=other.filter(held).length;
      if(count<=n||(count-1)*other.length<n*team.length)return null;
      runner=Math.max(runner,n);
    }
    const missing=team.filter(h=>!held(h)).sort((a,z)=>Number(!!E.core(z))-Number(!!E.core(a)));
    const need=missing.slice(0,2).map(h=>h.heroName).join('、');
    const gap=need?'还有'+need+(missing.length>2?'等 '+missing.length+' 人':'')+'未确认。':'成型名单已齐。';
    const name=leads[0].heroName,stars=seen.stars.get(lead);
    const countLabel='已有 '+count+'/'+team.length+' 人';
    const reason=name+' '+stars+' 星，'+countLabel;
    const proof=item?'「'+item.name+'」适合'+name:'已选专属强化「'+db.hex[hex[0]]+'」';
    const comparison=runner?'其他备选最多凑齐 '+runner+' 人':'其他备选还没凑到人';
    const detail=proof+'，'+comparison+'。'+gap;
    const signature=JSON.stringify([db.set,db.version,c.compId,lead,stars,
      team.map(h=>h.heroId).sort(),owned.map(h=>h.heroId).sort(),item?.id,hex]);
    return {id:c.compId,name:c.name,reason:reason.length<=24?reason:countLabel,detail,signature};
  }
  const api={propose};
  if(typeof module==='object')module.exports=api;
  else root.LockOffer=api;
})(globalThis);
