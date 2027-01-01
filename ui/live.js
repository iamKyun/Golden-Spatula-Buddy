// The team shelf is a popover during a game and an ordinary pane in the library.
// Both paths use the same list, actions, ranking, settings and selection rules.
const LiveDesk=(()=>{
  const byId=id=>document.getElementById(id);
  const shelf=byId('teamShelf'),trigger=byId('openMains'),standby=byId('matchStandby');
  const opened=()=>shelf.matches(':popover-open');
  let shelfTop=0,returnAfterDialog=false,wasFocused=false,paintList=null;
  // Retain only the latest render. Showing the list must not request a new
  // analysis or rebuild the timeline, and a closed list needs no card DOM.
  function renderShelf(render,urgent){
    paintList=null;
    if(tab==='live'&&!opened()&&!urgent)paintList=render;
    else render();
  }
  function show(){
    if(tab!=='live'||!db||dialog.open||Settings.visible()||opened())return;
    paintList?.();paintList=null;
    shelf.showPopover();
    trigger.setAttribute('aria-expanded','true');
    byId('list').scrollTop=shelfTop;
    shelf.querySelector('[data-do=closeMains]').focus({preventScroll:true});
    Motion.enter(shelf,0,-8);
  }
  function hide(){
    if(opened())shelf.hidePopover();
  }
  function toggle(){if(opened())hide();else show();}
  function section(){
    hide();
    returnAfterDialog=false;
    const game=tab==='live';
    paintList=null;
    if(game){shelf.setAttribute('popover','auto');shelf.setAttribute('role','dialog');}
    else {shelf.removeAttribute('popover');shelf.removeAttribute('role');}
    shelf.hidden=tab==='review';
    byId('gameBar').hidden=!game;
    byId('mainActions').hidden=byId('shelfTitle').hidden=!game;
    byId('libraryQuery').hidden=byId('filters').hidden=tab!=='library';
    if(game){
      shelf.removeAttribute('aria-label');
      shelf.setAttribute('aria-labelledby','title');
    }else{
      shelf.removeAttribute('aria-labelledby');
      shelf.setAttribute('aria-label','阵容库');
    }
    standby.hidden=!game;
  }
  function guide(selected){
    standby.hidden=tab!=='live'||selected;
    if(tab==='library')shelf.hidden=selected;
    byId('heading').hidden=byId('list').hidden=tab==='review'||(tab==='library'&&selected);
  }
  function sync(){
    for(const input of standby.querySelectorAll('[data-pref]')){
      const setting=byId(input.dataset.pref);
      input.checked=setting.checked;
      input.disabled=setting.disabled;
    }
    byId('gamePrefsHint').hidden=byId('hudEnabled').checked;
    for(const item of byId('gameGoals').querySelectorAll('input'))item.checked=item.value===Settings.goal;
  }
  function update(pool,b){
    if(tab!=='live')return;
    const count=pool?.selected.length||0;
    if(trigger.dataset.count!==String(count)){
      trigger.disabled=false;
      trigger.dataset.count=String(count);
      trigger.setAttribute('aria-label','主玩阵容 · '+count+' 套');
    }
    const card=byId('matchTarget');
    const team=b.lock?Lineup.find(b.lock):pool?.only;
    const clash=mismatch?'当前阵容库 S'+db.set+'，等待匹配的赛季数据':'';
    const title=clash?'本局推荐已暂停':team?team.name:pool?.selected.length&&pool.fallback?'等待专属强化':'教练自动选阵';
    const info=clash||(team?(b.lock?'已锁定 · 仅本局生效':'已固定 · 跨局生效'):
      count?(pool.fallback?'先用热门阵容过渡，确认专属强化后再匹配':'根据来牌、装备和局势，从 '+count+' 套主玩中选择'):
       '还没有主玩，开局后从热门阵容中匹配');
    const badge=clash||team?'<span class="targetIcon">'+icon(clash?'shield':'lock')+'</span>':
      '<img class="targetIcon" src="auto-team.png" alt="" draggable="false">';
    const html='<div class="targetText">'+badge+'<div><h2>'+esc(title)+'</h2><p>'+esc(info)+'</p></div></div>'+
      (team&&!clash?'<div class="targetFaces">'+E.playable(team).map(h=>heroButton(h.heroId,image('h',h.heroId))).join('')+'</div>':'')+
      '<div class="targetActions">'+(clash?action('settings','settings','打开设置','','outline',null,'设置'):
       team?action('detail','book','在阵容库查看详情',team.compId,'outline',null,'阵容详情')+action('openMains','library','管理主玩阵容','','text',null,'管理主玩'):
       action('showLibrary','mainAdd','从阵容库添加主玩','','outline',null,'添加主玩')+action('showMine','book','我的自定义阵容','','text',null,'自定义阵容'))+'</div>';
    if(card._rendered!==html){card.innerHTML=html;card._rendered=html;}
  }
  function openLibrary(id){
    if(!Lineup.find(id)){toast('当前版本暂无这套阵容');return;}
    hide();
    if(tab!=='library'){
      Guide.clearLibraryView();
      showTab('library');
    }
    Guide.open(id);
  }
  // Rendering replaces cards. Anchor a visible row, and restore keyboard
  // focus only when the original control actually owned it.
  function remember(el){
    if(!el)return null;
    const box=el.getBoundingClientRect();
    return {action:el.dataset.do,id:el.dataset.id,dir:el.dataset.dir,top:box.top,
      parent:el.closest('#guideBar,#list'),focus:el===document.activeElement,
      keyboard:el.matches(':focus-visible'),point:Motion.point(el),tab};
  }
  function restore(mark,reordered=false){
    if(!mark||mark.tab!==tab||!mark.parent?.getClientRects().length)return;
    const button=[...mark.parent.querySelectorAll('button[data-do]')].find(el=>
      el.dataset.do===mark.action&&el.dataset.id===mark.id&&el.dataset.dir===mark.dir);
    if(!button)return;
    const list=byId('list');
    if(mark.parent===list){
      if(!reordered)list.scrollTop+=button.getBoundingClientRect().top-mark.top;
      else if(mark.keyboard)button.scrollIntoView({block:'nearest'});
    }
    if(mark.focus&&(document.activeElement===document.body||document.activeElement===trigger)){
      const target=button.disabled?button.closest('article'):button;
      if(target&&(mark.keyboard||Motion.point(target)))target.focus({preventScroll:true});
    }
  }
  function beforeDialog(){
    if(!opened())return;
    returnAfterDialog=true;
    hide();
  }
  function afterDialog(){
    if(!returnAfterDialog)return;
    returnAfterDialog=false;
    if(tab==='live')show();
  }
  function init(){
    // Give native light-dismiss a real invoker. Otherwise a second click
    // closes the popover on pointerdown, then immediately reopens it.
    trigger.addEventListener('click',event=>{event.preventDefault();toggle();});
    shelf.addEventListener('beforetoggle',event=>{
      if(event.newState!=='closed')return;
      Actions.hide();
      if(shelf.contains(byId('toast')))document.body.append(byId('toast'));
      trigger.setAttribute('aria-expanded','false');
      shelfTop=byId('list').scrollTop;
      wasFocused=shelf.contains(document.activeElement);
    });
    shelf.addEventListener('toggle',event=>{
      if(event.newState==='closed'&&wasFocused&&tab==='live'&&document.activeElement===document.body&&
        !dialog.open&&!Settings.visible())trigger.focus({preventScroll:true});
    });
    standby.addEventListener('change',event=>{
      const el=event.target;
      const source=el.dataset.pref?byId(el.dataset.pref):document.querySelector('#goals input[value="'+el.value+'"]');
      if(!source||source.disabled)return;
      if(el.checked!==source.checked)source.click();
      sync();
    });
    byId('generalPane').addEventListener('change',sync);
    sync();
    section();
  }
  return {init,toggle,hide,renderShelf,opened,section,guide,update,openLibrary,beforeDialog,afterDialog,sync,remember,restore};
})();
