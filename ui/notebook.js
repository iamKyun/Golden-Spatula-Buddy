'use strict';
const Notebook=(()=>{
  let key='',notes=[],since=0,enabled=true,editing=null,stats=null;
  const editor=()=>$('#memoryEditor');
  const scope=c=>c?.archive?.sourceId||c?.archive?.id||c?.compId;
  const views={guides:'guideBook',mine:'personalBook',memory:'matchBook',source:'sourceBook'};
  const view=()=>$('#knowledgePane input[name=bookView]:checked').value;
  const when=(v,b)=>{
    const stage=Number(b.round?.split('-')[0]),e=b.economy||{};
    return !v||v==='early'&&stage>0&&stage<=2||v==='mid'&&stage>=3&&stage<=4||v==='late'&&stage>=5||
      v==='low'&&e.hp!=null&&e.hp<=35||v==='rich'&&e.gold!=null&&e.gold>=50;
  };
  function load(){
    stats=null;
    const next='buddyKnowledge1:'+db.set;
    if(next===key)return;
    if(editor().matches(':popover-open'))editor().hidePopover();
    key=next;
    let data;
    try{data=JSON.parse(localStorage.getItem(key));}catch{}
    notes=Array.isArray(data?.notes)?data.notes.filter(n=>typeof n?.id==='string'&&typeof n.text==='string'&&typeof n.title==='string').slice(0,150):[];
    since=Number(data?.since)||0;enabled=data?.enabled!==false;
  }
  function write(rows,cut=since,use=enabled){
    if(!key||rows.length>150){toast('请先载入数据或整理策略，最多保存 150 条');return false;}
    try{localStorage.setItem(key,JSON.stringify({notes:rows,since:cut,enabled:use}));}
    catch{toast('保存失败，请检查本机存储空间');return false;}
    notes=rows;since=cut;enabled=use;stats=null;
    return true;
  }
  const learned=()=>stats??=new Map(Journal.memories(since).map(v=>[v.id,v]));
  const sample=c=>enabled&&$('#recordGames').checked?learned().get(scope(c)):null;
  const repeated=v=>Object.entries(v.often).filter(([,n])=>n>=2).sort((a,b)=>b[1]-a[1])[0]?.[0];
  function recall(c){
    const v=sample(c);
    if(!v||v.games<2)return '';
    const tip=repeated(v);
    return '本季 '+v.games+' 局'+(tip?' · 多次出现「'+tip+'」':'');
  }
  function match(c,b){
    return notes.filter(n=>n.active&&(!n.team||n.team===scope(c)&&(!n.list||n.list===Mains.stamp(c)))&&when(n.when,b))
      .sort((a,z)=>Number(!!z.team)-Number(!!a.team));
  }
  function reminder(n,b){
    if(n.origin!=='AI 构筑')return n.title+' · '+n.text;
    const stage=Number(b.round?.split('-')[0]);
    const label=stage<3?'前期过渡':stage<5?'中期运营':'后期运营';
    const part=n.text.split('\n').find(s=>s.startsWith(label+' · '));
    return part||n.title+' · '+n.text;
  }
  function bias(c,b){
    const rules=match(c,b),row=rules.find(n=>n.team&&['prefer','avoid'].includes(n.effect));
    if(row)return row.effect==='prefer'?.11:-.11;
    const goal=rules.find(n=>['safe','win'].includes(n.effect))?.effect;
    const lean=goal==='safe'&&c.top4Rate?(c.top4Rate-50)*.004:goal==='win'&&c.topRate?(c.topRate-12)*.004:0;
    const v=sample(c);
    if(!v||v.games<2)return lean;
    const results=v.places;
    const form=results.length<3?0:(results.filter(p=>p<=4).length/results.length-.5)*.06;
    return lean+Math.min(.035,.006*v.games)+form;
  }
  function describe(select,val){
    return [...$(select).options].find(o=>o.value===val)?.textContent||'';
  }
  const captions={copy:'编辑策略',learn:'写策略',edit:'编辑',delete:'删除'};
  const control=(type,id,glyph,label,caption=captions[type])=>Actions.button(
    'type="button" class="text" data-memory="'+type+'" data-id="'+esc(id)+'"',glyph,label,null,caption);
  function sources(rows){
    return (rows||[]).filter(r=>typeof r?.url==='string'&&r.url.startsWith('https://')).slice(0,5)
      .map(r=>control('link',r.url,'link','查看来源 · '+r.title)).join('');
  }
  // A published note can apply to multiple verified rosters. Show it once,
  // and do not silently bind a personal copy to the first of several matches.
  function guides(){
    const rows=new Map();
    for(const g of Coach.guides()){
      if(!g.url||!g.title)continue;
      if(!rows.has(g.url))rows.set(g.url,{...g,teams:new Set()});
      if(g.id)rows.get(g.url).teams.add(g.id);
    }
    return [...rows.values()];
  }
  const topics=['win_streak','loss_streak','roll','stop','augment','position','gear','nine'];
  function priority(g){
    const rank=topics.indexOf(g.signals?.[0]);
    return g.teams.size?topics.length+1:rank<0?topics.length:rank;
  }
  function paintGuides(){
    const query=$('#guideSearch').value.trim().toLowerCase(),scope=$('#guideScope').value;
    const all=guides(),filtered=all.filter(g=>{
      if(scope&&(scope==='season')!==!!g.teams.size)return false;
      return !query||[g.title,g.body,...Array.from(g.teams,id=>Lineup.find(id)?.name)]
        .join(' ').toLowerCase().includes(query);
    }).sort((a,b)=>priority(a)-priority(b));
    $('#guideStatus').textContent=!all.length?'同步赛季资料后显示运营策略':
      query||scope?'找到 '+filtered.length+' 条策略':'内置 '+all.length+' 条 · 教练按局势自动参考，每轮最多选用一条';
    $('#guideCards').innerHTML=filtered.map(g=>{
      const [author,tag,...title]=g.title.split(' · ');
      const team=g.teams.size===1?[...g.teams][0]:'';
      const label=g.teams.size?'S'+db.set+' · '+db.version:tag||'通用';
      return '<section class="sourceRow guideCard"><div><strong>'+esc(title.join(' · ')||g.title)+'</strong>'+
        '<small class="guideTag'+(g.teams.size?' seasonal':'')+'">'+esc(label)+'</small></div>'+
        '<p>'+esc(g.body)+'</p><small class="guideAuthor">'+esc(author)+' · '+esc(g.date)+'</small>'+
        '<div class="guideActions">'+Coach.sourceLink(g.url,author+' · '+g.date)+
        control('copy',team,'edit','编辑策略')+'</div></section>';
    }).join('')||(all.length?'<div class="noteEmpty">'+icon('search')+'<b>没有匹配的策略</b><small>换个关键词或选择「全部策略」试试。</small></div>':'');
  }
  function paint(){
    const current=view();
    for(const [name,id] of Object.entries(views))$('#'+id).hidden=current!==name;
    $('#addMemory').disabled=!db;
    $('#memoryCount').textContent=db?'S'+db.set+' · 我的策略已启用 '+notes.filter(n=>n.active).length+' 条':'等待赛季资料';
    if(current==='guides'){paintGuides();return;}
    if(current==='source'){Coach.showKnowledge();return;}
    if(!db)return;
    if(current==='mine'){paintNotes();return;}
    $('#useMemory').checked=enabled;
    const values=[...learned().values()];
    $('#learnedCards').innerHTML=values.map(v=>{
      const c=Lineup.find(v.id),places=v.places;
      return '<section class="noteCard"><div class="rosterBar"><strong>'+esc(v.name)+'</strong>'+
        control('learn',v.id,'edit','为这套阵容写策略')+'</div><small>'+v.games+' 局 · '+
        (places.length?'有名次 '+places.length+' 局 · 前四 '+places.filter(p=>p<=4).length+' 次':'暂无确认名次')+
        '</small><div class="memoryFaces">'+E.playable(c).map(h=>image('h',h.heroId)).join('')+'</div>'+
        (repeated(v)?'<p>多次出现 · '+esc(repeated(v))+'</p>':'')+'</section>';
    }).join('')||'<div class="noteEmpty">'+icon('spark')+'<b>等待实战记忆</b><small>开启本机复盘后，记录已锁定或实际持有大半阵容的对局。</small></div>';
    $('#clearMemory').disabled=!values.length;
  }
  function paintNotes(){
    const q=$('#noteSearch').value.trim().toLowerCase();
    $('#noteCards').innerHTML=notes.map(n=>{
      const c=n.team&&Lineup.find(n.team),valid=!n.team||c&&(!n.list||Mains.stamp(c)===n.list);
      const name=!n.team?'通用':valid?c.name:'阵容有变 · 待核对';
      if(![name,n.title,n.text].join(' ').toLowerCase().includes(q))return '';
      return '<section class="noteCard'+(n.active&&valid?'':' muted')+'"><div class="rosterBar"><strong>'+esc(n.title)+'</strong>'+
        control('toggle',n.id,n.active?'pause':'play',n.active?'停用策略':'启用策略',n.active?'停用':'启用')+
        control('edit',n.id,'edit','编辑策略')+control('delete',n.id,'trash','删除策略')+'</div><small>'+
        esc([name,describe('#memoryWhen',n.when),describe('#memoryEffect',n.effect),n.origin,n.version].filter(Boolean).join(' · '))+
        '</small><p>'+esc(n.text)+'</p>'+sources(n.sources)+
        (n.reference?Coach.sourceLink(n.reference,n.origin):'')+'</section>';
    }).join('')||'<div class="noteEmpty">'+icon('book')+'<b>'+(q?'没有匹配的策略':'写下你的第一条运营思路')+'</b><small>也可以从运营策略、赛季资料或 AI 构筑保存。</small></div>';
  }
  function open(n={}){
    if(!db)return;
    editing=n;
    $('#memoryHeading').textContent=n.id||n.sourceKey?'编辑策略':'新建策略';
    const candidates=[...new Set([...Mains.entries(),...Roster.all(),...db.comps])];
    $('#memoryTeam').replaceChildren(new Option('全部阵容',''),...candidates.map(c=>new Option((c.archive?'自定义 · ':'')+c.name,c.compId)));
    $('#memoryTeam').insertAdjacentHTML('afterbegin',Actions.selectLabel);
    $('#memoryTeam').value=n.team||'';
    $('#memoryName').value=(n.title||'').slice(0,50);$('#memoryBody').value=(n.text||'').slice(0,1400);
    $('#memoryWhen').value=n.when||'';$('#memoryEffect').value=n.effect||'';
    $('#memoryStatus').textContent=n.sourceKey?'保存到「我的策略」，原文不变':'仅保存在本机';
    editor().showPopover();$('#memoryName').focus();
  }
  function save(e){
    e.preventDefault();
    const team=$('#memoryTeam').value,title=$('#memoryName').value.trim(),text=$('#memoryBody').value.trim();
    const effect=$('#memoryEffect').value;
    if(!title||!text||$('#memoryTeam').selectedIndex<0||(!team&&['prefer','avoid'].includes(effect))){
      $('#memoryStatus').textContent='请填写标题、内容，并为选阵偏好指定阵容';return;
    }
    const row={...editing,id:editing.id||crypto.randomUUID(),title,text,active:editing.active!==false,team,
      list:team?Mains.stamp(Lineup.find(team)):'',when:$('#memoryWhen').value,effect,version:db.version};
    if(!write([row,...notes.filter(n=>n.id!==row.id)]))return;
    editor().hidePopover();$('#noteSearch').value='';$('#knowledgePane input[value=mine]').checked=true;
    paint();render();toast('已保存策略');
  }
  function remember(c,plan){
    const text=Object.entries(plan.notes).map(([k,v])=>k+' · '+v).join('\n').slice(0,1400);
    const row={id:crypto.randomUUID(),team:c.compId,list:Mains.stamp(c),title:c.name+' · 运营方案',text,
      when:'',effect:'',active:true,origin:'AI 构筑',version:db.version,sources:plan.sources};
    return write([row,...notes]);
  }
  function init(){
    for(const el of $$('#knowledgePane [name=bookView]'))el.onchange=paint;
    $('#addMemory').onclick=()=>open();
    $('#cancelMemory').onclick=()=>editor().hidePopover();
    $('#noteSearch').oninput=paint;
    $('#guideSearch').oninput=paintGuides;
    $('#guideScope').onchange=paintGuides;
    editor().onsubmit=save;
    $('#useMemory').onchange=e=>{write(notes,since,e.target.checked);paint();render();};
    $('#clearMemory').onclick=e=>{
      const btn=e.currentTarget;
      if(!btn.dataset.yes){
        btn.dataset.yes=1;Actions.set(btn,'check','再次点击清除对局记忆，保留复盘','确认清除');
        setTimeout(()=>{delete btn.dataset.yes;Actions.set(btn,'trash','清除本赛季对局记忆','清除记忆');},3500);return;
      }
      if(write(notes,Date.now())){paint();render();}
    };
    document.addEventListener('click',e=>{
      const btn=e.target.closest('[data-memory]');if(!btn)return;
      const {memory:kind,id}=btn.dataset;
      if(kind==='link'){send('strategySource',{url:id});return;}
      if(kind==='copy'){
        const source=btn.closest('.sourceRow');
        const url=source.querySelector('[data-coach=ref]')?.dataset.id;
        const guide=url&&Coach.guides().find(g=>g.url===url);
        const kind=source.dataset.kind||(guide?'运营参考':'');
        const title=source.querySelector('strong').textContent;
        const sourceKey=SeasonBook.key(kind,id,title,url,db.version);
        if(!sourceKey)return;
        const saved=notes.find(n=>n.sourceKey===sourceKey);
        if(saved)return open(saved);
        const team=kind==='教练策略'?'':Lineup.find(id)?.compId||'';
        return open({sourceKey,title,text:source.querySelector('p').textContent,
          origin:guide?'运营策略 · '+guide.title.split(' · ')[0]:kind,reference:guide?.url,team});
      }
      if(kind==='learn')return open({team:id,title:Lineup.find(id).name+' · 复盘',text:repeated(learned().get(id))||''});
      const row=notes.find(n=>n.id===id);if(!row)return;
      if(kind==='edit')return open(row);
      if(kind==='delete'&&!btn.dataset.yes){
        btn.dataset.yes=1;Actions.set(btn,'check','再次点击删除这条策略','确认删除');
        setTimeout(()=>{if(btn.isConnected){delete btn.dataset.yes;Actions.set(btn,'trash','删除策略','删除');}},3500);return;
      }
      if(kind==='toggle')write(notes.map(n=>n===row?{...n,active:!n.active}:n));
      if(kind==='delete')write(notes.filter(n=>n!==row));
      paint();render();
    });
  }
  return {init,load,paint,match,recall,bias,reminder,remember,sources,control,invalidate(){stats=null;}};
})();
