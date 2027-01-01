'use strict';
// A coach may propose a team. Only the matching, current player action may
// select one. The offer itself stays local and has no buying or marking rights.
(function(root){
  const T=typeof module==='object'?require('./tempo'):root.Tempo;
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const L=typeof module==='object'?require('./lock-offer'):root.LockOffer;

  function candidate(db,b,rows,opts){
    const r=rows[0];
    const {seconds,live,manual,quest,fixed,priority}=opts;
    if(!live||manual||priority||!r||!T.turn(b.round)||!Number.isInteger(seconds)||seconds<=8||
      b.shopComplete!==true||b.funds?.checking||b.combat||b.draft||b.rolling||b.choices?.some(Boolean)||
      b.economy?.levelHeld||!(b.economy?.level>=1)||!(b.economy.hp>0)||
      !Number.isInteger(b.economy.gold)||b.economy.gold<0||quest&&(!quest.ready||quest.recovery||quest.transfer))return null;
    const change=!!b.lock;
    if(!change&&fixed)return null;
    const result=change?E.reconsider(b,r,rows,db):L.propose(db,b,rows);
    if(!result)return null;
    const target=rows.find(x=>x.c.compId===result.id)?.c;
    if(!target||target.compId==='imported'||target.archive&&!target.archive.carry||
      E.playable(target).some(({heroId:id})=>{
        const t=b.tasks?.[id];
        return t?.marked&&!b.units.includes(id)&&!b.shop.includes(id)&&!(t.reading?.done&&!t.reading.stale&&t.reading.id===id&&t.reading.source==='panel');
      })||
      target.conditions?.some(t=>t.type==='hex'&&!b.observedAugments?.includes(String(t.value))))return null;
    const kind=change?'switch':'lock';
    const facts=JSON.stringify([db.set,db.version,kind,b.lock,r.c.archive?.id,result.signature]);
    // Expire the click on a turn, target or budget change. A routine gold
    // change alone still cannot reopen a declined decision.
    const key=JSON.stringify([facts,b.round,b.goal,b.economy.level,b.economy.gold,
      b.funds?.protect,b.funds?.checking,target.archive?.updated]);
    return {...result,kind,facts,key,round:b.round};
  }

  function tracker(){
    let current=null,next=0,answeredRound=null;
    const shown=new Map();
    function clear(){current=null;}
    function update(offer){
      if(!offer||answeredRound===offer.round){clear();return null;}
      const prior=shown.get(offer.facts);
      if(prior&&(prior.closed||prior.round!==offer.round)){clear();return null;}
      if(current?.key!==offer.key)next++;
      current={...offer,token:next};
      return current;
    }
    function visible(token){
      if(!current||token!==current.token)return;
      shown.set(current.facts,{round:current.round,closed:false});
    }
    function answer(token,fresh){
      if(!current||current.token!==token||fresh?.key!==current.key||fresh.id!==current.id||
        fresh.kind!==current.kind)return null;
      const chosen=current;
      // Changing a low-impact piece must not start another vote this turn.
      answeredRound=chosen.round;
      shown.set(chosen.facts,{round:chosen.round,closed:true});
      clear();
      return chosen;
    }
    function reset(){clear();shown.clear();answeredRound=null;}
    return {clear,update,visible,answer,reset};
  }
  const api={candidate,tracker};
  if(typeof module==='object')module.exports=api;
  else root.TeamChoice=api;
})(globalThis);
