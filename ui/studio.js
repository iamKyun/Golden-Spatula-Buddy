'use strict';
// The builder owns an explicit, cancellable request, independent of live coaching.
const Studio=(()=>{
  let serial=0,pending=null,preview=null;
  const status=s=>{$('#studioStatus').textContent=s;};
  const fingerprint=()=>JSON.stringify([db.set,db.version,Coach.profile(),Roster.snapshot(),
    $('#studioIdea').value,$('#studioQuery').value,$('#studioMode').value,$('#studioWeb').checked,
    $$('#rosterFields textarea').map(el=>el.value)]);
  function busy(flag){
    $('#studioRun').disabled=flag;$('#studioSearch').disabled=flag;$('#studioCancel').hidden=!flag;
    $('#studio').setAttribute('aria-busy',String(flag));
  }
  function cancel(){
    if(pending)send('cancelBuilder',{request:pending.id});
    pending=null;preview=null;busy(false);
  }
  function explain(){
    const profile=Coach.profile();
    $('#studioModel').textContent=profile.model||'未配置模型';
    $('#studioQueryBox').hidden=!$('#studioWeb').checked;
    status(($('#studioMode').value==='keep'?'保留三张棋盘，只更新运营。':'生成三阶段站位、主 C、出装和运营。')+
      ($('#studioWeb').checked?'搜索只用赛季和关键词。':'不联网搜索。')+'模型参考你的想法和棋盘，不发送私人笔记。');
  }
  function reset(){
    cancel();$('#studioIdea').value='';$('#studioQuery').value='';
    $('#studioMode').value='team';$('#studioResults').replaceChildren();
    $('#saveKnowledgeLabel').hidden=true;$('#saveKnowledge').checked=false;explain();
  }
  function library(){
    if(!$('#rosterForm').matches(':popover-open'))return;
    cancel();$('#studioResults').replaceChildren();explain();status('资料或接口已变化，请重新核对构筑');
  }
  function sources(rows,open){
    return rows?.length?'<details class="webResults" '+(open?'open':'')+'><summary>搜索结果 · '+rows.length+' 篇</summary>'+
      rows.map(row=>'<div><div class="rosterBar"><b>'+esc(row.title)+'</b>'+Notebook.control('link',row.url,'link','查看原文 · '+row.title)+'</div><p>'+esc(row.summary)+'</p></div>').join('')+'</details>':'';
  }
  function previewBoard(b,notes){
    const rows=[1,2,3,4].map(row=>'<div>'+[1,2,3,4,5,6,7].map(col=>{
      const p=Formation.at(b,row,col);
      if(!p)return '<i></i>';
      const label=p.name+' · '+p.stars+' 星'+(p.id===b.carry?' · 主 C':'');
      return '<i title="'+esc(label)+'" style="--price:'+accent[heroes[p.id].price]+'">'+
        image('h',p.id)+(p.id===b.carry?'<b>C</b>':'')+'</i>';
    }).join('')+'</div>').join('');
    const gear=b.slots.filter(p=>p.items.length).sort((a,z)=>Number(z.id===b.carry)-Number(a.id===b.carry)).map(p=>
      '<div class="previewGear"><span title="'+esc(p.name)+'">'+image('h',p.id)+'</span>'+icon('arrow')+
        p.items.map(id=>'<span title="'+esc(items[id].name)+'">'+image('i',id)+'</span>').join('')+'</div>').join('');
    return '<div data-preview-stage="'+b.index+'" '+(b.index?'hidden':'')+'><div class="studioPhaseHeader">'+
      '<b>'+b.level+' 级起 · '+b.population+' 人</b><span>主 C　'+esc(heroes[b.carry].name)+'</span></div>'+
      '<div class="previewGrid">'+rows+'</div><div class="previewGearRows">'+gear+'</div><p>'+esc(notes[Formation.topics[b.index]])+'</p></div>';
  }
  function result(plan){
    const boards=plan.keep?[]:Formation.proposal(plan,heroes,items,db);
    const tabs=boards.length?'<div class="rosterTabs" role="radiogroup" aria-label="预览 AI 棋盘">'+
      Formation.names.map((name,i)=>'<label><input type="radio" name="proposalStage" value="'+i+'" '+(i?'':'checked')+'>'+name+'</label>').join('')+'</div>':'';
    return '<section class="studioPlan"><div class="rosterBar"><strong>'+esc(plan.keep?'运营优化':plan.title||'构筑草案')+'</strong>'+
      Actions.button('type="button" class="primary" id="acceptBuild"','check',plan.keep?'只采纳运营':'采纳三阶段棋盘和运营，保存后生效',
        null,plan.keep?'采纳运营':'采纳草案')+'</div>'+
      '<small>'+(plan.sources.length?'参考 '+plan.sources.length+' 篇 · 细节由模型推演':'模型推演 · 未引用搜索资料')+'</small>'+Notebook.sources(plan.sources)+
      tabs+boards.map(b=>previewBoard(b,plan.notes)).join('')+
      Object.entries(plan.notes).filter(([key])=>plan.keep||!Formation.topics.includes(key)).map(([key,text])=>
        '<div class="studioLine"><b>'+esc(key)+'</b><p>'+esc(text)+'</p></div>').join('')+'</section>';
  }
  function receive(type,data){
    if(!['builderResult','builderProgress'].includes(type))return false;
    if(!pending||pending.id!==data.request)return true;
    if(pending.key!==fingerprint()){
      cancel();status('草稿或模型已变化，已忽略旧结果');return true;
    }
    const html=sources(data.rows,!data.plan);
    if(type==='builderProgress'){
      status(pending.online?(data.rows.length?'已找到 '+data.rows.length+' 篇，正在核对构筑…':'没有匹配攻略，模型将按本季资料推演…'):'正在推演阵容…');
      $('#studioResults').innerHTML=html;return true;
    }
    const current=pending;pending=null;busy(false);
    if(data.error){status(data.error);return true;}
    if(!data.plan){
      status(data.rows?.length?'已检索公开攻略 · 点击链接核对原文':'未找到可核对的攻略，请换个词或稍后重试');
      $('#studioResults').innerHTML=html;return true;
    }
    const plan=data.plan;
    if(plan.keep!==current.keep||!Array.isArray(plan.units)||!plan.units.every(k=>heroes[k])||
      !Object.values(plan.gear).flat().every(k=>items[k])||!plan.keep&&!Formation.proposal(plan,heroes,items,db)){status('赛季资料已变，已忽略旧草稿');return true;}
    preview={plan,key:current.key};
    status(plan.keep?'点「采纳运营」只更新运营，保留全部站位。':'预览三阶段，点「采纳草案」填入棋盘。保存前可以继续调整。');
    $('#studioResults').innerHTML=result(plan)+html;
    $('#studioResults').scrollIntoView({block:'start'});
    return true;
  }
  function run(only){
    if(pending)return;
    const input=Roster.snapshot(),profile=Coach.profile();
    if(!input)return;
    if(!only&&!profile.model){status('请先在「设置 → AI 教练 → 大模型 API 设置」保存接口，或点「查攻略」只搜索公开资料');return;}
    const keep=$('#studioMode').value==='keep',online=only||$('#studioWeb').checked;
    if(!only&&keep&&!input.units.length){status('请先摆好后期，或改用「三阶段自动摆阵」');return;}
    const idea=$('#studioIdea').value.trim();
    const known=[...db.heroes.map(h=>short(h.name)),...db.traits.map(t=>t.name)].filter(k=>k?.length>=2&&idea.includes(k));
    const seed=input.units[0]||input.boards.map(b=>b.carry||b.slots[0]?.[0]).find(Boolean);
    const keywords=$('#studioQuery').value.trim()||short(heroes[seed]?.name||'')||E.unique(known).slice(0,2).join(' ');
    if(!only&&!input.units.length&&!keywords&&!idea){status('写下构筑想法，或先选择想玩的英雄');$('#studioIdea').focus();return;}
    const id=++serial;
    pending={id,key:fingerprint(),online,keep};preview=null;busy(true);$('#studioResults').replaceChildren();
    status(online?'正在搜索 S'+db.set+' '+keywords+' 攻略…':'正在生成构筑…');
    const msg={type:only?'searchRoster':'buildRoster',set:db.set,version:db.version,request:id,profileId:profile.id,
      units:input.units,gear:only?{}:input.gear,boards:only?undefined:input.boards,keep,online,keywords,idea:only?'':idea};
    if(native)native.core.invoke('dispatch',{msg}).catch(e=>receive('builderResult',{request:id,error:String(e)}));
    else window.chrome.webview.postMessage(msg);
  }
  function init(){
    $('#studioRun').onclick=()=>run(false);$('#studioSearch').onclick=()=>run(true);
    $('#studioWeb').onchange=$('#studioMode').onchange=explain;
    $('#studioResults').onchange=e=>{
      if(e.target.name==='proposalStage')for(const el of $$('#studioResults [data-preview-stage]'))
        el.hidden=el.dataset.previewStage!==e.target.value;
    };
    $('#studioCancel').onclick=()=>{cancel();status('已取消，原阵容保留');};
    $('#studioQuery').onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing){e.preventDefault();run(true);}};
    $('#studioResults').onclick=e=>{
      if(!e.target.closest('#acceptBuild'))return;
      if(!preview||preview.key!==fingerprint()){status('草稿已变化，请重新生成方案');return;}
      if(!Roster.applyPlan(preview.plan))return;
      preview=null;$('#studioResults').replaceChildren();explain();
    };
  }
  return {init,receive,cancel,library,reset};
})();
