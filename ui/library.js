'use strict';
// Library rows are a display projection. Local boards never enter the ranked
// pool, contribute sample statistics, or change the coach's selection.
const TeamLibrary=(()=>{
  function matches(team,query,heroes,short,extra=''){
    if(!query)return true;
    return [team.name,...team.traits.map(t=>t.name),...team.heroes.flatMap(h=>
      [h.heroName,short(h.heroName),...(heroes[h.heroId]?.formLabels||[]),...(heroes[h.heroId]?.aliases||[])]),
      ...Object.values(team.archive?.notes||{}),extra].join(' ').toLowerCase().includes(query);
  }
  // Both inputs are already in their native order. A shared name does not
  // make a saved draft the same record as a public recommendation.
  function merge(ranked,local,filter,sort){
    const saved=local.map(c=>({c}));
    if(filter==='mine')return saved;
    if(filter==='code')return ranked.filter(r=>r.c.gameCode);
    if(filter==='large')return ranked.filter(r=>r.c.sampleCount>=50);
    if(filter==='recommended')return ranked;
    const rows=filter==='other'?ranked.filter(r=>!r.c.gameCode):ranked;
    if(sort==='fit')return [...saved,...rows];
    // Never invent a rank for a team that has no public match history.
    return [...saved.filter(r=>r.c.archive.pinned),...rows,...saved.filter(r=>!r.c.archive.pinned)];
  }
  return {matches,merge};
})();
if(typeof module!=='undefined')module.exports=TeamLibrary;
