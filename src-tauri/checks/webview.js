(async()=>{
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const check={};
  const submit=fields=>window.__TAURI__.core.invoke('dispatch',{msg:{type:'smoke',...fields}});
  async function snap(step){
    await pause(330);
    // A restored WebView can take a moment to resume producing WGC frames.
    for(let attempt=0;attempt<2;attempt++){
      const captured=new Promise((ok,fail)=>{
        window.__buddySnapshot=ok;
        setTimeout(()=>fail(new Error('Timeout '+step)),6000);
      });
      await submit({step});
      check[step]=await captured;
      if(!check[step].error)return;
      await pause(350);
    }
    throw Error(step+' · '+check[step].error);
  }
  try{
    await pause(700);
    const q=s=>document.querySelector(s), all=s=>Array.from(document.querySelectorAll(s));
    const name=el=>el.getAttribute('aria-label');
    const audit=()=>{
      for(const b of all('button')){
        const glyph=b.querySelector('svg,img,canvas');
        const invalidText=b.matches('.settingsSide button[data-pane]')?b.textContent.trim()!==name(b):/[a-zA-Z\u4e00-\u9fff]/.test(b.textContent);
        if(!name(b)||!glyph||glyph.querySelector('path[d="undefined"]')||invalidText)
          throw Error('unexpected button label or glyph '+b.outerHTML.slice(0,115));
      }
      check.buttonChecks=(check.buttonChecks||0)+1;
    };
    const hover=async b=>{
      b.dispatchEvent(new PointerEvent('pointerover',{bubbles:true}));
      await pause(300);
      const t=q('#buttonTip'),box=t.getBoundingClientRect();
      return !t.hidden&&t.textContent===(b.dataset.tip||name(b))&&box.top>=0&&box.left>=0&&box.right<=innerWidth&&box.bottom<=innerHeight;
    };
    const leave=b=>b.dispatchEvent(new PointerEvent('pointerout',{bubbles:true}));
    check.noHints=!q('#shortcut')&&!q('kbd')&&!/Ctrl\s*\+|快捷键/i.test(document.body.innerHTML);
    check.pasteButton=name(q('#importShot'))==='从剪贴板导入截图' && !q('[data-do=picture]') && all('button[data-do=paste]').length===1;
    const fromClipboard=async()=>{
      const btn=q('#importShot');
      btn.click();
      for(let i=0;i<70&&btn.disabled;i++)await pause(60);
      if(btn.disabled)throw Error('Clipboard button stuck');
      return q('#toast').textContent;
    };
    check.loaded=all('article').length;
    const version=q('footer #appVersion');
    check.appVersion=version.textContent;
    const versionFits=()=>{
      const box=version.getBoundingClientRect();
      return box.width>0&&box.left>=0&&box.left<30&&innerHeight-box.bottom<16&&
        box.right<q('#source').getBoundingClientRect().left&&version.scrollWidth<=version.clientWidth+1;
    };
    check.versionFits=versionFits();
    check.brand=[document.title,q('.brand b').textContent,q('.miniTop b').textContent];
    check.logo=q('.brand img').naturalWidth;
    check.portraits=all('.face img').filter(i=>i.naturalWidth>0).length;
    check.screen=[screen.width,screen.height,devicePixelRatio];
    check.initial=[innerWidth,innerHeight];
    check.first=q('article h2').textContent;
    const win=window.__TAURI__.window.getCurrentWindow();
    check.caption=all('.windowButtons button').length;
    check.visibleRows=all('article').filter(el=>el.getBoundingClientRect().bottom<=q('#list').getBoundingClientRect().bottom+1).length;
    check.draggable=q('header').getAttribute('data-tauri-drag-region');
    check.captionVisible=q('#closeWindow').getBoundingClientRect().width>30;
    const toggleSettings=()=>q('#settingsButton').click();
    const pane=name=>q('.settingsSide [data-pane="'+name+'"]').click();
    const setPreferences=(delay,auto,goal)=>{
      toggleSettings();
      q('#interval').value=String(delay);
      q('#interval').dispatchEvent(new Event('change',{bubbles:true}));
      if(q('#autoMini').checked!==auto)q('#autoMini').click();
      q('#goals input[value="'+goal+'"]').click();
      toggleSettings();
    };
    const selectTheme=async name=>{
      toggleSettings();
      if(q('#settingsPage').hidden||q('#generalPane').hidden||!q('main').hidden)throw Error('settings did not open');
      q('#themeChoices input[value="'+name+'"]').closest('label').click();
      toggleSettings();
      await pause(180);
      if(!q('#settingsPage').hidden||document.documentElement.dataset.theme!==name||
        localStorage.getItem('yikeTheme')!==name||!q('#themeChoices input[value="'+name+'"]').checked)
        throw Error('theme selection failed: '+name);
      return getComputedStyle(q('#start')).backgroundImage;
    };
    const hudMain=q('header [data-do=hud]'),hudMini=q('#mini [data-do=hud]'),hudDock=q('.railFoot [data-do=hud]');
    const hudSynced=on=>q('#hudEnabled').checked===on&&localStorage.getItem('hudEnabled')===(on?'yes':'no')&&
      [hudMain,hudMini,hudDock].every(b=>b.getAttribute('aria-pressed')===String(on)&&b.dataset.glyph===(on?'eye':'eyeOff')&&
        b.dataset.tip===(on?'隐藏局内浮层':'显示局内浮层'));
    if(!sessionStorage.getItem('buddyThemeReload')){
      await selectTheme('jade');
      setPreferences(3000,true,'safe');
      if(!q('#hudEnabled').checked)hudMain.click();
      hudMain.click();
      sessionStorage.setItem('buddyThemeReload','yes');
      location.reload();
      return;
    }
    sessionStorage.removeItem('buddyThemeReload');
    check.themeRestored=document.documentElement.dataset.theme==='jade'&&q('#themeChoices input:checked').value==='jade';
    check.hudRestored=hudSynced(false)&&q('#rapidShop').disabled&&q('#fieldMarks').disabled;
    check.prefRestored=interval===3&&q('#autoMini').checked&&boardNow().goal==='safe'&&q('#goals input:checked').value==='safe';
    setPreferences(2000,false,'balance');
    check.palettes=[];
    for(const id of ['jade','violet','ocean','amber'])check.palettes.push(await selectTheme(id));
    toggleSettings();
    const overlaySwitch=q('#hudEnabled'),rapid=q('#rapidShop');
    if(!overlaySwitch.checked)overlaySwitch.click();
    if(!rapid.checked)rapid.click();
    overlaySwitch.click();
    check.overlayOff=hudSynced(false)&&rapid.disabled&&q('#fieldMarks').disabled&&localStorage.getItem('hudEnabled')==='no';
    overlaySwitch.click();rapid.click();rapid.click();
    check.overlayOn=hudSynced(true)&&!rapid.disabled&&!q('#fieldMarks').disabled&&rapid.checked&&localStorage.getItem('rapidShop')==='yes';
    check.settingsLabels=all('.settingsSide [data-pane]').map(b=>b.textContent.trim());
    check.versionFits=check.versionFits&&versionFits();
    await snap('palette');
    toggleSettings();
    check.hudMain=!!hudMain.clientWidth&&await hover(hudMain);
    hudMain.click();
    check.hudMain=check.hudMain&&hudSynced(false)&&await hover(hudMain);
    hudMain.click();
    check.hudMain=check.hudMain&&hudSynced(true)&&rapid.checked;
    check.unified=!!q('#settingsPage #sync')&&!!q('#settingsPage #forgetSamples')&&!!q('#settingsPage #interval')&&
      !q('.railSettings,#moreRead,#themeSwitch,[data-coach=knowledge],[data-coach=settings],[data-do=help]')&&
      !q('#coachRail').textContent.includes('知识库')&&q('.railFoot').clientHeight===0&&!!q('main [data-do=once]');
    q('#maxWindow').click();
    await pause(530);
    check.maximized=[await win.isMaximized(),name(q('#maxWindow')),innerWidth,innerHeight,getComputedStyle(q('.cards')).gridTemplateColumns];
    q('#maxWindow').click();
    await pause(530);
    check.restoredSize=[innerWidth,innerHeight,name(q('#maxWindow'))];
    q('#minWindow').click();
    await submit({type:'smokeRestore'});
    await pause(600);
    check.demoRemoved=!q('[data-do="demo"]')&&!/示例棋盘/.test(document.body.textContent);
    audit();await snap('main');
    const sources=all('footer .dataCredits a');
    const opened=[];
    const stopLinks=await window.__TAURI__.event.listen('buddy-message',ev=>{
      if(ev.payload.type==='smokeLink')opened.push(ev.payload.data);
    });
    check.creditsTip=await hover(sources[0]);leave(sources[0]);
    for(const link of sources)link.click();
    for(let i=0;i<20&&opened.length<sources.length;i++)await pause(25);
    stopLinks();
    check.sourceLinks=opened.sort();
    check.creditPlacement=innerWidth-sources.at(-1).getBoundingClientRect().right<30&&
      innerHeight-sources[0].getBoundingClientRect().bottom<12;
    check.tooltip=await hover(q('#settingsButton'));await snap('buttons');leave(q('#settingsButton'));
    check.tooltip=check.tooltip&&q('#buttonTip').hidden;
    document.dispatchEvent(new KeyboardEvent('keydown',{key:'Tab',bubbles:true}));
    q('#start').focus();
    check.focusTip=!q('#buttonTip').hidden&&q('#buttonTip').textContent===name(q('#start'));
    q('#start').blur();document.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}));
    toggleSettings();q('#forgetSamples').click();
    check.confirmReset=name(q('#forgetSamples')).includes('再次点击')&&!q('#buttonTip').hidden;
    pane('help');check.confirmReset=check.confirmReset&&!q('#forgetSamples').dataset.yes;
    await snap('help');toggleSettings();
    const coach=k=>q('[data-coach="'+k+'"]').click();
    const switchPage=k=>q('.coachTabs [data-coach="'+k+'"]').click();
    coach('overview');await snap('coach');
    check.local=q('#coachHome').textContent;
    check.idle=!q('#railEmpty').hidden&&q('#railLog').childElementCount===0&&!q('#coachHome .decision')&&!q('#coachHome .sources')&&!q('#coachHome').textContent.includes(check.first);
    switchPage('gear');audit();await snap('gear');
    check.gear=all('[data-coach=dropGear]').length;
    q('[data-coach="addGear"]').click();
    check.gearPlus=all('[data-coach=dropGear]').length;
    all('[data-coach=dropGear]').at(-1).click();
    switchPage('hex');
    Object.values(db.hex).slice(0,3).forEach((name,i)=>q('#hex'+i).value=name);
    coach('rate');audit();await snap('hex');check.hex=all('[data-coach=take]').length;
    coach('autoHex');
    switchPage('rivals');coach('saveRival');audit();await snap('rivals');check.rivalCount=all('[data-coach=dropRival]').length;
    coach('dropRival');
    switchPage('board');q('#number-gold').value='37';coach('applyNumbers');check.gold=boardNow().economy.gold;coach('restore');
    q('[data-do=close]').click();
    check.toolPages=all('.coachTabs button').map(b=>b.dataset.coach);
    toggleSettings();pane('data');
    q('#lookup').value='凯尔';q('#lookup').dispatchEvent(new Event('input',{bubbles:true}));await pause(370);
    const model=(phase,detail,percent,set=db.set)=>receive({type:'visionUpdate',data:{set,phase,detail,percent}});
    model('downloading','下载增强包',42);
    model('ready','过期赛季',null,db.set+1);
    check.visionDownload=q('#syncVision').disabled&&!q('#visionProgress').hidden&&q('#visionProgress').value===42&&q('#visionStatus').textContent.includes('42%');
    model('deferred','对局结束后自动更新');
    check.visionDeferred=q('#visionProgress').hidden&&q('#syncVision').disabled;
    model('error','更新未完成 · 保留本地识别，稍后重试');
    check.visionRetry=!q('#syncVision').disabled&&name(q('#syncVision')).includes('重试');
    model('ready','第 1 版 · 已安装');
    check.visionReady=q('#visionProgress').hidden&&!q('#syncVision').disabled&&q('#visionStatus').textContent.includes('已安装')&&q('#lookup').value==='凯尔';
    audit();check.lookups=all('#lookupHits .sourceRow').length;await snap('knowledge');
    receive({type:'progress',data:'更新中'});
    check.syncPending=q('#sync').disabled&&!q('#dataPane').hidden;
    receive({type:'progress',data:''});
    pane('ai');audit();await snap('settings');check.configVisible=!!q('#aiKey')&&!q('#aiEnabled').checked;
    q('#aiModel').value='unsaved';q('#aiKey').value='placeholder';
    pane('data');pane('ai');check.draft=q('#aiModel').value==='unsaved';
    toggleSettings();check.discarded=!q('#aiKey')&&!q('#lookup').value&&!q('main').hidden;
    const guideOpen=()=>!q('#guide').hidden&&q('#list').hidden&&!q('main').inert&&!dialog.open;
    const guideName=()=>q('#guideName')?.textContent;
    const guideBack=()=>q('#guideBar [data-do=guideBack]').click();
    const closeHero=()=>q('#dialog .heroProfile [data-do=close]').click();
    const initialCode=db.comps.find(c=>c.gameCode);
    q('#importCode').click();
    for(let i=0;i<30&&!boardNow().lock;i++)await pause(35);
    check.codeBeforeMatch=guideOpen()&&boardNow().lock===initialCode.compId&&guideName()===initialCode.name&&
      !q('#matchPanel')&&!q('#railEmpty').hidden&&!q('#railLog').childElementCount;
    q('#guideBar [data-coach=lock]').click();guideBack();
    const kayle=db.comps.find(c=>c.name==='五杀摇滚');
    const kayleCard=q('article[data-id="'+kayle.compId+'"]');
    kayleCard.querySelector('button[data-do=hero][data-id="4558"]').click();
    check.fromList=dialog.open&&!Guide.active()&&q('.heroProfile h2').textContent.includes('凯尔');
    const watch=q('.heroProfile [data-do=watch]');
    watch.click();
    check.watch=Coach.watching('4558')&&watch.classList.contains('watching')&&name(watch).includes('取消');
    watch.click();check.watch=check.watch&&!Coach.watching('4558');
    check.heroGate=!!q('.heroProfile [data-task="4558"]')&&!q('.heroProfile .missionToggle');
    check.kayleItems=all('.heroItem').map(el=>el.dataset.item);
    check.kayleStats=all('.heroStats b').map(el=>el.textContent);
    check.recipes=all('.heroItem .recipe img').length;
    check.popular=all('.heroPopular img').length;
    closeHero();
    q('article button[data-id="3554"][data-do=hero]').click();
    check.versionGear=dialog.open&&q('.heroTitle h3').textContent==='版本推荐出装'&&all('.heroItem').length===3;
    closeHero();
    q('article').click();
    check.guideOpen=guideOpen()&&guideName()===check.first&&!!q('#coachRail').clientHeight&&!!q('aside').clientHeight;
    if(db.set===19){
      q('.guideSummary .ruleIcon').click();
      check.guideRules=!!q('#guide .traitRules details[open] p');
      q('#guide .traitRules details[open] summary').click();
      q('#guideScroll').scrollTop=0;
    }
    audit();check.origins=all('.origin').map(el=>el.textContent);
    q('.reason summary').click();
    check.reason=q('.reason').open && q('.reason p').textContent.includes('DataJ 过渡样本');
    q('.reason summary').click();
    check.steps=all('[data-do=stage]').length;
    q('[data-do=stage][data-id="2"]').click();
    check.six=all('#stage .face').length;
    check.slots=all('.hex').length;
    await snap('detail');
    q('#stage button[data-do=hero]').click();
    check.stageHero=dialog.open&&!!q('.heroProfile');
    closeHero();
    q('#guideScroll').scrollTop=320;
    const before=q('#guideScroll').scrollTop;
    q('#guide .guideBuild .hex button').click();
    check.hexHero=dialog.open&&!!q('.heroProfile');
    closeHero();
    check.keepGuide=guideOpen()&&q('#guideScroll').scrollTop===before&&q('#stage .active').dataset.id==='2';
    q('#guideScroll').scrollTop=0;
    q('#guideBar [data-do=guideJump]').click();
    check.jumpBuild=q('#guideScroll').scrollTop>0;
    await snap('buildGuide');
    q('#guide .equipline button').click();check.equipHero=dialog.open&&!!q('.heroProfile');closeHero();
    q('#guideBar [data-coach=lock]').click();
    check.lockGuide=guideOpen()&&boardNow().lock===q('#guide').dataset.comp&&q('#guideBar [data-coach=lock]').getAttribute('aria-pressed')==='true';
    q('#guideBar [data-coach=lock]').click();
    guideBack();
    q('#list').scrollTop=345;
    const top=q('#list').scrollTop;
    q('article [data-do=detail]').click();guideBack();
    check.listTop=top>0&&q('#list').scrollTop===top;
    q('#list').scrollTop=0;
    await selectTheme('jade');
    q('article').click();await snap('jade');
    guideBack();
    await selectTheme('violet');
    await snap('violet');
    await pause(75);
    q('[data-do=mini]').click();
    await pause(500);
    check.compact=[innerWidth,innerHeight,document.body.className,all('.miniRow').length];
    const loadedFont=async (selector,family)=>{
      const style=getComputedStyle(q(selector));
      const loaded=await document.fonts.load(style.fontWeight+' '+style.fontSize+' "'+family+'"','史密奇 9/9');
      return style.fontFamily.includes(family)&&loaded.length===1&&loaded[0].status==='loaded';
    };
    check.miniFonts=await loadedFont('#mini .miniRow b','Buddy Action')&&await loadedFont('#mini .miniRow small','Buddy Text');
    check.targetMini=!!q('#mini [data-do=scanTarget]').clientWidth&&q('.miniTop').scrollWidth<=q('.miniTop').clientWidth+1;
    check.creditsMiniHidden=!q('footer').clientHeight;
    check.miniCopy=name(q('#miniCopy'));
    check.miniTooltip=await hover(q('#miniCopy'));leave(q('#miniCopy'));
    check.miniTheme=getComputedStyle(q('#miniCopy')).backgroundImage;
    check.hudMini=!!hudMini.clientWidth&&q('.miniTop').scrollWidth<=q('.miniTop').clientWidth+1&&await hover(hudMini);
    hudMini.click();
    check.hudMini=check.hudMini&&hudSynced(false)&&compact&&rapid.checked;
    await snap('mini');
    hudMini.click();check.hudMini=check.hudMini&&hudSynced(true);
    check.minimized=document.body.dataset.minimized;
    document.body.dataset.minimized='';
    q('#mini [data-do=toggle]').click();
    await submit({type:'smokeRestore'});
    await pause(600);
    check.miniMinimized=document.body.dataset.minimized;
    check.miniRestored=innerWidth===310&&innerHeight===244&&!document.hidden;
    q('#mini .miniRow b').click();
    await pause(500);
    check.miniGuide=guideOpen()&&guideName()===check.first;
    guideBack();
    check.expanded=[innerWidth,innerHeight,document.body.className];
    check.retainedTheme=document.documentElement.dataset.theme;
    await selectTheme('ocean');
    toggleSettings();await snap('settingsDark');toggleSettings();
    coach('overview');await snap('ocean');q('[data-do=close]').click();
    await selectTheme('amber');
    check.captionAfterMini=q('#closeWindow').getBoundingClientRect().width>30;
    check.decoration=await submit({type:'smokeDecorations'}).then(()=>document.body.dataset.decorated);
    toggleSettings();pane('help');
    check.noHelpHints=!q('#helpPane').hidden&&!/Ctrl\s*\+|快捷键/i.test(q('#helpPane').textContent);
    document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
    check.escape=!dialog.open&&!q('main').inert&&!q('main').hidden&&q('#settingsPage').hidden;
    q('[data-do=clear]').click();
    q('[data-do=tab][data-id=library]').click();
    audit();check.library=all('article').length;
    q('#search').value='烈娜塔'; q('#search').dispatchEvent(new Event('input'));
    check.search=all('article').length;
    q('article').click();
    check.libraryGuide=guideOpen()&&guideName().includes('护卫');
    document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
    toggleSettings();toggleSettings();
    check.restoreLibrary=tab==='library'&&q('#search').value==='烈娜塔'&&all('article').length===check.search;
    q('#search').value=''; q('#search').dispatchEvent(new Event('input'));
    q('[data-do=filter][data-id=other]').click();check.noCode=all('article').length;
    q('article').click();check.noCodeGuide=guideOpen()&&!!q('#guideBar button[disabled]');guideBack();
    q('[data-do=tab][data-id=live]').click();
    q('[data-do=pick][data-id=trait]').click();audit();q('[data-do=close]').click();
    q('[data-do=pick][data-id=hero]').click();audit();check.choices=all('#choices .hero').length;await snap('pick');
    q('#pickerInput').value='凯尔';q('#pickerInput').dispatchEvent(new Event('input'));
    q('#choices button[data-do=hero]').click();
    check.pickHero=dialog.open&&q('.heroProfile h2').textContent.includes('凯尔');
    closeHero();
    check.pickHero=check.pickHero&&dialog.open&&q('#pickerInput').value==='凯尔'&&all('#choices .hero').length===1;
    q('[data-do=unit][data-id="4558"]').click();
    q('[data-do=close]').click();await pause(200);
    check.manual=guideName();
    check.manualGuide=guideOpen();
    q('#board .boardPiece .heroHit').click();
    check.sideHero=dialog.open&&!!q('.heroProfile')&&boardNow().units.includes('4558');closeHero();
    q('#board .pieceChange').click();check.sideRemove=!boardNow().units.includes('4558');
    q('[data-do=clear]').click();
    await snap('restored');
    q('[data-do=live]').click();
    await pause(550);
    check.started=live;
    check.liveIcon=q('#start').dataset.glyph==='pause'&&name(q('#start'))==='暂停识别';
    check.notRunning=signal;
    toggleUnit('4558',true);
    check.emptyMessage=await fromClipboard();
    check.keptLive=live && boardNow().units.includes('4558');
    check.badImageMessage=await fromClipboard();
    check.keptLive=check.keptLive && live && boardNow().units.includes('4558');
    q('[data-do=clear]').click();
    check.goodMessage=await fromClipboard();
    check.imported={resolution:res,title:guideName(),units:auto.units,shop:auto.shop,source};
    check.stopped=!live;
    check.liveIcon=check.liveIcon&&q('#start').dataset.glyph==='play'&&name(q('#start'))==='开始实时识别';
    const held=JSON.stringify(boardNow());
    check.previewLocal=q('#railState').textContent==='本地预览'&&!!q('.roundGroup .local')&&!q('.roundGroup .ai');
    await snap('preview');
    coach('overview');switchPage('rivals');coach('scoutPaste');
    for(let n=0;n<30&&!q('[data-coach="dropRival"]');n++)await pause(80);
    check.scoutSeparated=all('[data-coach="dropRival"]').length===1&&JSON.stringify(boardNow().units)===JSON.stringify(JSON.parse(held).units);
    q('[data-do=close]').click();
    q('[data-do=clear]').click();
    const fixture=await new Promise((ok,fail)=>{
      const img=new Image();img.onload=()=>ok(img);img.onerror=()=>fail(Error('fixture'));
      img.src='http://portrait.localhost/fixture.png';
    });
    await submit({type:'smokeBoard'});
    await pause(450);
    fixture.style.cssText='position:fixed;inset:0;width:100vw;height:100vh;z-index:1200;object-fit:fill;';
    document.body.append(fixture);await pause(280);
    await snap('board');
    check.slimHud=check.board.hud?.caption[1]===114&&check.board.hud?.shopHeight<=29;
    check.pcPlate=check.board.hud?.wings&&check.board.hud?.robot>=12&&check.board.hud?.emblem>=110;
    fixture.remove();await pause(320);
    check.recommendation=guideName();
    await submit({type:'smokeResize',width:check.initial[0]});await pause(360);
    q('[data-do=clear]').click();
    const unidentified=check.board.frame.pieces.map(p=>({...p,name:null}));
    receive({type:'frame',data:{source:'clipboard',frame:{...check.board.frame,units:[],pieces:unidentified}}});
    const thumbs=all('.clipPositions .cropCheck');
    check.clipThumbs=thumbs.length===3&&thumbs.every(t=>t.firstChild.getContext('2d').getImageData(0,0,1,1).data[3]===255)
        &&!boardNow().units.length&&!q('.roundGroup .ai');
    thumbs[1]?.click();
    check.clipEdit=dialog.open&&!!q('#bodyName')&&q('.unitCrop.selected button')?.dataset.id==='1';
    if(dialog.open)q('[data-do=close]').click();
    receive({type:'frame',data:{source:'clipboard',frame:{...check.board.frame,shop:['4558'],units:[],
      economy:{...check.board.frame.economy,gold:0}}}});
    const lowCash=q('.isCurrent .local').textContent;
    check.noFunds=lowCash.includes('金币不足')&&lowCash.includes('还差 4 金')&&!lowCash.includes('商店可拿')&&
      !boardNow().units.includes('4558')&&!q('.isCurrent .ai');
    clearBoard();render(true);
    if(db.set===19){
      const taskFrame=missions=>receive({type:'frame',data:{source:'live',frame:{
        ...check.board.frame,round:'3-5',shop:[],units:[],pieces:[],choices:[],missions
      }}});
      const task=()=>boardNow().tasks['4558'];
      receive({type:'live',data:true});miniOnMatch=false;
      Guide.open(kayle.compId);q('#guide [data-coach=lock]').click();
      taskFrame([{id:'4558',current:3,total:4}]);
      check.panelRead=task().fromPanel&&task().progress==='3/4'&&
        q('.isCurrent .railTask progress')?.value===3&&!q('#guide [data-task="4558"] .missionToggle');
      audit();
      taskFrame([]);
      check.panelHidden=!!task().reading?.stale&&!task().ready;
      taskFrame([{id:'4558',current:4,total:4}]);
      check.panelFull=!!task().full&&!task().ready;
      taskFrame([{id:'4558',done:true}]);
      check.panelDone=task().ready&&!boardNow().units.includes('4558')&&q('.isCurrent .railTask')?.textContent.includes('留 4 金');
      taskFrame([]);
      q('#guide [data-coach=dismissTask]').click();
      check.panelUndo=!task().ready;
      receive({type:'live',data:false});clearBoard();render(true);
    }
    await submit({type:'smokeApi'});await pause(100);
    toggleSettings();pane('ai');
    q('#aiBase').value='http://127.0.0.1:'+window.__port+'/v1/chat/completions';
    q('#aiModel').value='test';q('#aiSeconds').value='5';check.unlimited=!q('#aiBudget')&&!q('#aiForm').textContent.includes('每局调用上限');
    if(!q('#aiEnabled').checked)q('#aiEnabled').click();
    coach('saveConfig');await pause(180);
    check.saveUI=!!q('#aiForm [data-coach=disable]')&&!q('#aiKey').value;
    toggleSettings();
    const replies=[],progressSteps=[];
    await window.__TAURI__.event.listen('buddy-message',ev=>{
      if(ev.payload.type==='coachReply')replies.push(ev.payload.data);
      if(ev.payload.type==='coachProgress')progressSteps.push(ev.payload.data.stage);
    });
    const sendMock=f=>receive({type:'frame',data:{source:'live',frame:f}});
    const real=check.board.frame;
    await snap('waiting');
    toggleSettings();pane('ai');
    check.directSettings=!!q('#aiEnabled')?.checked;
    toggleSettings();
    receive({type:'live',data:true});
    miniOnMatch=false;
    sendMock({...real,match:false});
    await pause(200);
    check.noPrematch=!q('#matchPanel')&&!window.__calls&&!q('#railEmpty').hidden&&!q('#railLog').childElementCount&&!q('#railProgress:not([hidden])');
    const replay={...real,replay:true,round:'1-2',units:[],traits:{'花式射手':1,'五杀乐队':1},
      shop:[],economy:{},pieces:[{x:374,y:455,star:1,confidence:0}],choices:[],events:[]};
    sendMock(replay);sendMock(replay);await pause(200);
    check.replayPreview=source==='replay'&&!Coach.inGame()&&!Journal.active()&&!window.__calls&&
      q('#railState').textContent==='回放预览'&&q('#railRound').textContent==='1-2'&&
      q('.isCurrent .local')?.textContent.includes('1 处位置待核对')&&
      !q('.isCurrent .railTask,.railMessage.ai')&&all('.roundGroup').length===1;
    sendMock({...real,match:false,seasonMismatch:16});
    sendMock({...real,match:false,seasonMismatch:16});
    check.seasonGuard=!Coach.inGame()&&!Coach.current()&&!Journal.active()&&!window.__calls&&
      !q('.miniRow')&&!q('#list .card')&&q('#list').textContent.includes('S16')&&q('#emptyTitle').textContent==='已暂停分析';
    sendMock(real);
    check.readFirst=!!q('.isCurrent .local')&&!q('.isCurrent .ai')&&all('#railProgress li.done').length===1;
    for(let n=0;n<25&&!q('.isCurrent .compare');n++)await pause(30);
    check.comparing=!!q('.isCurrent .compare')&&all('#railProgress li.done').length===2;
    await snap('loading');
    for(let n=0;n<45&&!replies.length;n++)await pause(60);
    await pause(90);
    check.automatic=window.__calls===3&&window.__clean&&q('.isCurrent .ai strong')?.textContent.includes('先留钱');
    check.budget=q('.isCurrent .purchase')?.textContent;
    check.done=all('#railProgress li.done').length===3;
    const count=all('.railMessage').length;
    miniOnMatch=true;toggleSettings();
    sendMock({...real,economy:{...real.economy,timer:9}});await pause(90);
    check.seenOnce=boardNow().readings['4558']?.source==='seen'&&!boardNow().units.includes('4558')&&
      all('.roundGroup').length===1&&!!q('.isCurrent .ai')&&all('.railMessage').length===count;
    check.staySettings=Settings.visible()&&!compact&&live;
    toggleSettings();
    sendMock({...real,economy:{...real.economy,timer:8}});await pause(350);
    check.autoMini=compact&&innerWidth===310;
    check.deduped=window.__calls===3&&q('.miniRow small')?.textContent.includes('AI · 先留钱')&&count===all('.railMessage').length;
    sendMock({...real,round:'4-3'});
    receive({type:'coachProgress',data:{request:replies[0].request,stage:'purchase',details:{name:'过时来牌',left:10}}});
    receive({type:'coachReply',data:{...replies[0],text:'过时回复'}});
    check.noStale=!q('.miniRow small')?.textContent.includes('AI ·')&&!q('.isCurrent .ai')&&!q('#railLog').textContent.includes('过时');
    q('#mini [data-do=expand]').click();await pause(430);
    q('#railVitals [data-coach=board]').click();await pause(140);
    check.previewCount=all('canvas[data-crop]').length;
    audit();await snap('vision');
    q('[data-do=close]').click();
    for(let n=0;n<58&&replies.length<2;n++)await pause(105);
    await pause(160);
    check.second=window.__calls===5&&window.__clean&&q('.isCurrent .ai strong')?.textContent.includes('拿下凯尔');
    check.rig={replies,steps:window.__steps,calls:window.__calls,progressSteps};
    check.rig.meter=q('#callCount').textContent;
    check.meterHint=!!q('.railHead #callCount')&&await hover(q('#callCount'));
    // The initial focus change in a hidden WebView can dismiss the first hint.
    if(!check.meterHint&&q('.railHead #callCount')){
      leave(q('#callCount'));
      check.meterHint=await hover(q('#callCount'));
    }
    leave(q('#callCount'));
    const coachLayout=()=>{
      const fits=['.railHead','#railVitals','#railProgress ol','#railLog','.isCurrent .ai',
        '.isCurrent .spendSummary','.isCurrent .shopTargets'].every(sel=>{
        const el=q(sel);return el&&el.clientWidth>0&&el.scrollWidth<=el.clientWidth+1;
      });
      const cost=all('.isCurrent .spendSummary span');
      return {fits,width:q('#coachRail').offsetWidth,viewport:innerWidth,
        costRow:cost.length===2&&cost[0].offsetTop===cost[1].offsetTop,
        center:q('#content').clientWidth};
    };
    check.coachNormal=coachLayout();
    check.rig.detail=q('.isCurrent .ai')?.textContent;
    check.rounds=all('.roundStamp b').map(h=>h.textContent);
    const past=q('.roundGroup:not(.isCurrent)');
    check.recap=!past.open&&past.querySelector('summary').textContent.includes('先留钱');
    past.querySelector('summary').click();
    check.recap=check.recap&&past.open&&!!past.querySelector('.ai').clientHeight;
    past.querySelector('summary').click();
    check.vitals=[q('#railRound').textContent,q('#railGold').textContent,q('#railHp').textContent];
    check.shopThumbs=all('.isCurrent .shopTarget img').filter(img=>img.naturalWidth).length;
    check.actionLast=q('.isCurrent').lastElementChild.classList.contains('ai');
    const horizon=q('.isCurrent .turnPlan');
    check.horizon=!!horizon&&horizon.textContent.includes('再下一轮');
    check.spend=q('.isCurrent .spendSummary')?.textContent;
    check.preferred=q('.isCurrent .recommended')?.dataset.unit;
    sendMock({...real,round:'4-3',economy:{...real.economy,timer:12}});
    check.liveGuide=guideOpen()&&guideName()===kayle.name;
    await snap('timeline');
    q('.isCurrent .shopTarget .heroHit').click();
    check.coachHero=dialog.open&&!!q('.heroProfile');closeHero();
    await selectTheme('ocean');await snap('night');
    q('#maxWindow').click();await pause(450);
    check.wideGuideFits=guideOpen()&&q('#guideScroll').scrollWidth<=q('#guideScroll').clientWidth+1;
    check.coachWide=coachLayout();
    await snap('wideGuide');
    q('#maxWindow').click();await pause(450);
    q('#guide .guideSummary button[data-id="4558"]').click();audit();await snap('champion');closeHero();
    guideBack();
    sendMock({...real,round:'4-3',economy:{...real.economy,timer:11}});
    check.stayList=!Guide.active()&&!q('#list').hidden;
    q('.isCurrent .compare strong').click();
    check.coachGuide=guideOpen()&&guideName()===kayle.name;
    await selectTheme('amber');
    q('#guide .guideSummary button[data-id="4558"]').click();await snap('championLight');closeHero();
    q('.railPin').click();await pause(360);
    check.foldSize=[innerWidth,innerHeight,document.body.classList.contains('dockFold'),
      q('#peekAction').textContent===q('.isCurrent .ai strong').textContent];
    await snap('dockFold');
    const beforeFold=window.__calls;
    await submit({type:'smokeAnchor',show:true});await pause(310);
    const badgeVisible=()=>document.body.classList.contains('dockBadge')&&innerWidth<=40&&innerWidth===innerHeight&&
      q('.dockAvatar').offsetWidth===innerWidth&&!q('.railHead').offsetWidth&&!!q('.dockAvatar img').naturalWidth;
    check.dockBadge=badgeVisible();
    q('.dockAvatar').click();await pause(310);
    check.dockOpen=innerWidth===344&&!document.body.classList.contains('dockFold')&&!!q('.isCurrent .ai')?.clientWidth;
    q('.railHead [data-do=fold]').click();await pause(310);
    check.dockBadge=check.dockBadge&&badgeVisible();
    await submit({type:'smokeAnchor',show:false});await pause(310);
    check.dockDetach=innerWidth===294&&!!q('#peekAction').clientWidth;
    q('#dockPeek [data-glyph=openLog]').click();await pause(320);
    check.foldNoRequest=beforeFold===window.__calls;
    check.dockSize=[innerWidth,innerHeight,document.body.classList.contains('docked'),!!q('#coachRail').clientHeight];
    const beforeHud=window.__calls,priorPlan=Coach.current(),priorState=state;
    check.hudDock=!!hudDock.clientWidth&&q('.railFoot').scrollWidth<=q('.railFoot').clientWidth+1&&await hover(hudDock);
    hudDock.click();
    check.hudDock=check.hudDock&&live&&hudSynced(false)&&!!q('.isCurrent .ai');
    hudDock.click();
    check.hudDock=check.hudDock&&live&&hudSynced(true)&&state===priorState&&Coach.current()===priorPlan&&window.__calls===beforeHud;
    check.targetDock=!!q('.railFoot [data-do=scanTarget]').clientWidth&&q('.railFoot').scrollWidth<=q('.railFoot').clientWidth+1;
    check.dockFonts=await loadedFont('.isCurrent>.ai strong','Buddy Action')&&await loadedFont('.isCurrent>.ai p','Buddy Text');
    check.coachDock=coachLayout();
    audit();await snap('dock');
    check.dockFits=q('.isCurrent .ai').getBoundingClientRect().bottom<=q('#railLog').getBoundingClientRect().bottom;
    q('.railFoot [data-do=mini]').click();await pause(320);
    check.miniFromDock=innerWidth===310&&!q('#mini').hidden;
    q('#mini [data-do=dock]').click();await pause(320);
    q('#coachRail [data-do=expand]').click();await pause(420);
    check.dockRestored=innerWidth===check.initial[0]&&!!q('.isCurrent .ai')&&all('.roundGroup').length===2;
    check.dockDetails=[innerWidth,innerHeight,all('.roundGroup').length,q('#railState').textContent];
    sendMock({...real,round:'4-3',economy:{...real.economy,timer:10}});
    await submit({type:'smokeResize',width:800});await pause(400);
    receive({type:'progress',data:'更新攻略与对局知识库…'});
    check.versionFits=check.versionFits&&versionFits();
    check.creditsFit=['footer','#source','#progress','.dataCredits'].every(sel=>q(sel).scrollWidth<=q(sel).clientWidth+1)
      &&q('#progress').getBoundingClientRect().right<q('.dataCredits').getBoundingClientRect().left;
    receive({type:'progress',data:''});
    check.guideFits=[q('#guide'),q('#guideBar'),q('#guideScroll'),q('.guideSummary'),q('.guidePlay'),q('.guideBuild')].every(n=>n.scrollWidth<=n.clientWidth+2);
    check.targetSmall=!!q('#scanTarget').clientWidth&&q('.capture-row').scrollWidth<=q('.capture-row').clientWidth+1;
    await snap('guideSmall');
    q('#guide .guideSummary .heroHit').click();
    check.heroFits=q('#dialog').scrollWidth<=q('#dialog').clientWidth+2;closeHero();
    guideBack();
    check.fits=[q('#coachRail'),q('#content'),q('#list'),q('.card'),q('header')].map(n=>n.scrollWidth<=n.clientWidth+2);
    check.coachNarrow=coachLayout();
    await snap('narrow');
    check.actionFits=q('.isCurrent .ai').getBoundingClientRect().bottom<=q('#railLog').getBoundingClientRect().bottom;
    toggleSettings();
    check.settingsFit=['general','ai','data','help'].map(name=>{
      pane(name);
      const current=q('.settingsSide [aria-current="page"]');
      return current?.dataset.pane===name&&!q('#'+current.getAttribute('aria-controls')).hidden&&
        ['.settingsSide','.settingsBody','.settingsSide [aria-current="page"]'].every(s=>q(s).scrollWidth<=q(s).clientWidth+1)&&
        current.querySelector('svg').getBoundingClientRect().width>0&&versionFits();
    });
    pane('general');await snap('preferencesSmall');
    check.smallTooltip=await hover(q('#forgetSamples'));leave(q('#forgetSamples'));
    toggleSettings();
    await submit({type:'smokeResize',width:check.initial[0]});await pause(320);
    receive({type:'shopDirty',data:''});
    check.shopStale=!q('.isCurrent .ai')&&q('#railState').textContent==='商店刷新';
    sendMock({...real,round:'4-3'});
    sendMock({...real,round:'4-3',combat:true});
    check.combatIdle=!q('.isCurrent .ai')&&q('#railState').textContent==='战斗中';
    sendMock({...real,round:'4-3'});
    sendMock({...real,match:false});
    check.heldHistory=q('#railState').textContent==='画面中断'&&all('.roundGroup').length===2&&!q('.isCurrent');
    sendMock({...real,round:'4-3'});
    check.resumed=!!q('.isCurrent .ai')&&all('.roundGroup').length===2;
    receive({type:'live',data:false});
    check.paused=q('#railState').textContent==='已暂停'&&all('.roundGroup').length===2&&!q('.isCurrent');
    await submit({type:'disableCoach'});await pause(150);
    receive({type:'live',data:true});
    sendMock({...real,round:'1-2'});
    check.newGame=all('.roundGroup').length===1&&q('.roundStamp b').textContent==='1-2'&&!q('.railMessage.ai');
    for(let i=0;i<26;i++)sendMock({...real,round:'2-1',economy:{...real.economy,gold:10+i}});
    check.historyBounded=all('.roundGroup').length===20&&!q('.railMessage.ai')&&
      q('#railLog').lastElementChild.classList.contains('isCurrent')&&q('.roundStamp').title.includes('16 金');
    const historyLog=q('#railLog'),reading=historyLog.children[6];
    reading.open=true;
    await pause(90);
    historyLog.scrollTop+=reading.getBoundingClientRect().top-historyLog.getBoundingClientRect().top-25;
    await pause(130);
    const readingTop=reading.getBoundingClientRect().top;
    sendMock({...real,round:'2-2',shop:[],economy:{...real.economy,gold:47}});
    await pause(130);
    check.historyHeld=reading.open&&reading.isConnected&&!q('#railLatest').hidden&&
      Math.abs(reading.getBoundingClientRect().top-readingTop)<=2;
    q('#railLatest').click();
    check.jumpBack=historyLog.scrollHeight-historyLog.clientHeight-historyLog.scrollTop<2&&q('#railLatest').hidden;
    receive({type:'error',data:'等待金铲铲 PC 版启动'});
    check.gameExit=!q('#railEmpty').hidden&&!q('#railLog').childElementCount&&q('#railVitals').hidden;
    sendMock(real);
    receive({type:'live',data:false});
    q('[data-do=clear]').click();
    check.cleared=!q('#railEmpty').hidden&&!q('#railLog').childElementCount&&q('#railProgress').hidden;
    receive({type:'live',data:true});
    sendMock({...real,round:'3-2'});
    check.targetUnpinned=!boardNow().lock&&q('#guideBar small')?.textContent==='推荐';
    const candidates=all('#matchPanel [data-do=playComp]');
    check.matchEnter=candidates.length===3&&!q('#dialog').open;
    audit();await snap('matchPick');
    const target=candidates[1].dataset.id;
    candidates[1].click();
    const team=Coach.current().r.c,card=Coach.current().recruits.find(h=>!real.units.includes(h.heroId)&&h.role!=='过渡');
    const shopFrame={...real,round:'3-2',shop:[card.heroId],economy:{...real.economy,gold:42}};
    sendMock(shopFrame);
    check.matchLock=boardNow().lock===target&&team.compId===target&&guideName()===team.name&&
      q('#matchPanel .matchUnit').dataset.unit===card.heroId&&!boardNow().units.includes(card.heroId)&&
      q('.isCurrent').dataset.comp===target&&!q('#matchPanel .matchDirections');
    audit();await snap('match');
    receive({type:'shopDirty',data:''});
    check.matchRefresh=getComputedStyle(q('#matchPanel .matchShop')).display==='none';
    sendMock({...shopFrame,choices:['2021','3093','20834']});
    check.matchChoices=all('#matchPanel .matchHex section').length===3&&!!q('.matchHex .preferred')&&
      q('.matchHex section:nth-child(2) b').textContent===db.hex['3093']&&!boardNow().shop.length&&!q('#matchPanel .matchUnit');
    audit();await snap('matchHex');
    q('.matchHex section:nth-child(2) button').click();
    check.matchTaken=boardNow().augments.includes('3093')&&boardNow().lock===target;
    sendMock({...shopFrame,round:'3-3'});
    guideBack();
    sendMock({...shopFrame,round:'3-4'});
    check.matchBrowse=!q('#matchPanel')&&boardNow().lock===target&&!Guide.active();
    q('#list [data-do=playComp]').click();
    check.matchReturn=!!q('#matchPanel')&&Coach.current().r.c.compId===boardNow().lock;
    const byCode=db.comps.find(c=>c.gameCode&&c.compId!==boardNow().lock);
    await Lineup.open('试试 '+byCode.gameCode);
    check.codeLock=guideName()===byCode.name&&boardNow().lock===byCode.compId&&
      Coach.current().context.lock===byCode.compId&&miniRows[0].c===byCode&&!!q('#matchPanel');
    await Lineup.open('【阵容码】##bad');
    check.codeInvalid=q('#lineupApply').disabled&&boardNow().lock===byCode.compId;
    q('#lineupClose').click();
    const outside='【阵容码】#外部#MTIzNDU2Nzg5MDEyMzQ1Njc4OTAxMjM0NTY3ODkw';
    const otherCode='【阵容码】 #外部#'+btoa('9'.repeat(30));
    localStorage.removeItem('buddySharedRosters1');
    await Lineup.open(otherCode+'\n'+outside.replace('】#','】 #').replace('ODkw','ODk\nw'));
    const picker=q('#lineupChoices');
    check.codeBatch=!picker.hidden&&picker.options.length===3&&q('#lineupApply').disabled&&boardNow().lock===byCode.compId;
    picker.selectedIndex=1;picker.dispatchEvent(new Event('change'));
    q('#lineupScan').click();
    picker.selectedIndex=2;picker.dispatchEvent(new Event('change'));
    await pause(300);
    check.codeSwap=q('#lineupCode').value===outside&&!q('#lineupNames').value&&q('#lineupApply').disabled;
    q('#lineupPaste').click();
    for(let i=0;i<80&&q('#lineupPaste').disabled;i++)await pause(50);
    check.codeRejectBoard=!q('#lineupNames').value&&q('#lineupApply').disabled&&boardNow().lock===byCode.compId&&!!q('#lineupInfo').textContent;
    q('#lineupScan').click();
    for(let i=0;i<80&&q('#lineupScan').disabled;i++)await pause(50);
    check.codeScan=q('#lineupNames').value==='凯尔 凯南 纳尔'&&boardNow().lock===byCode.compId&&q('#lineupTitle').textContent==='外部';
    q('#lineupFaces [data-carry="1"]')?.click();
    check.codeCarry=q('#lineupNames').value==='凯南 凯尔 纳尔';
    q('#lineupNames').value='凯尔 凯南 纳尔';
    q('#lineupNames').dispatchEvent(new Event('input'));
    q('#lineupRemember').checked=true;
    audit();await snap('sharedLineup');
    check.codeFits=q('#lineupForm').matches(':popover-open')&&
      q('#lineupForm').scrollWidth<=q('#lineupForm').clientWidth&&q('#lineupFaces img')?.getBoundingClientRect().width>0;
    q('#lineupApply').click();
    for(let i=0;i<30&&boardNow().lock!=='imported';i++)await pause(25);
    check.codeCustom=boardNow().lock==='imported'&&miniRows[0].c.imported&&!!q('#matchPanel')&&
      Coach.current().context.lineup.join(',')==='4558,1554,1551'&&!JSON.stringify(Coach.current().context).includes('MTIzND')&&
      !db.comps.some(c=>c.imported)&&!q('#guideBar [data-do=source]');
    sendMock({...real,round:'1-2'});
    check.matchReset=!Lineup.custom&&!boardNow().lock&&!boardNow().augments.length&&!!q('#matchPanel .matchDirections');
    await Lineup.open(otherCode);
    check.codeSeparate=!boardNow().lock&&!q('#lineupNames').value;
    q('#lineupClose').click();
    await Lineup.open(outside.replace('外部','重命名'));
    check.codeRemember=boardNow().lock==='imported'&&Lineup.remembered&&Coach.current().context.lineup.join(',')==='4558,1554,1551'&&
      !/MTIzND|外部|重命名/.test(localStorage.getItem('buddySharedRosters1'));
    q('#guideBar [data-do=forgetCode]')?.click();
    check.codeForget=!Lineup.remembered&&localStorage.getItem('buddySharedRosters1')==='[]'&&boardNow().lock==='imported';
    q('#guideBar [data-coach=lock]')?.click();
    // Synthetic observations only. Never read the desktop, clipboard or live game here.
    const rosterKey='buddyGameRosters1:'+db.set;
    const rosterBackup=localStorage.getItem(rosterKey);
    localStorage.setItem(rosterKey,'[]');Roster.load();
    const observePage=data=>receive({type:'lineupSaved',data});
    const makePage=(index,ids)=>({set:db.set,version:db.version,title:'星光阵容',ids,portraits:true,
      carry:index===2?ids[0]:null,notes:{'前期过渡':'前期保留两星前排。','装备分析':'优先留攻速装。'},
      stage:{index,population:ids.length,priority:['2010','2013'],slots:ids.map((id,j)=>({id,row:1+Math.floor(j/7),col:1+j%7,stars:j?1:3,items:j?[]:['2010','2013']}))}});
    const earlyPage=makePage(0,['1558','2552','3563','1561']);
    const finalPage=makePage(2,['4564','1558','2552','3563','4560','4569','5560','1561','5564']);
    finalPage.stage.slots.push({id:null,row:3,col:1,stars:4,items:[]});
    const middlePage=makePage(1,['1558','2552','3563','1561','4560','4569','4564']);
    if(!q('#autoArchive').checked)q('#autoArchive').click();
    q('#autoArchive').click();observePage(finalPage);q('#autoArchive').click();
    observePage({...finalPage,set:16});observePage({...finalPage,version:'0'});observePage({...earlyPage,ids:['1','2','3','4']});
    check.rosterReject=Roster.count===0;
    const priorTarget=boardNow().lock;
    observePage(earlyPage);observePage(finalPage);observePage(middlePage);
    const withTasks={...finalPage,notes:{'搜牌节奏':'保留经济升八级。'},tasks:{'5560':'七级后留足金币。'}};
    observePage(withTasks);
    const beforeRepeat=localStorage.getItem(rosterKey);
    observePage(withTasks);Roster.load();
    check.rosterSave=beforeRepeat===localStorage.getItem(rosterKey)&&Roster.count===1&&boardNow().lock===priorTarget&&
      Roster.search('升八级').length===1&&Roster.search('星光')[0]?.heroes.length===9&&Roster.search('薇恩')[0]?.equips.length===2;
    showTab('library');q('.filter[data-id=mine]').click();
    audit();await snap('myRosters');
    check.rosterList=q('#title').textContent==='自定义阵容'&&all('.rosterRow').length===1&&all('.rosterRow .hero').length===9&&
      q('.rosterRow').scrollWidth<=q('.rosterRow').clientWidth;
    q('.rosterRow').click();
    q('#rosterStages [data-phase="2"] [data-id="0"]').click();
    check.rosterGuide=guideOpen()&&q('#guideName').textContent==='星光阵容'&&all('.rosterNote').length===4&&
      all('#rosterStages [data-phase="0"]:not([hidden]) .hex').length===28&&!!q('.rosterTasks')&&!q('#guideBar [data-do=copy]');
    q('#rosterStages [data-phase="0"] [data-id="2"]').click();
    audit();await snap('rosterPanel');
    await selectTheme('ocean');
    q('#guideBar [data-do=guideJump]').click();
    await snap('rosterBoard');
    const stageBox=q('#rosterStages [data-phase="2"] .battle').getBoundingClientRect();
    check.rosterBoardFits=all('#rosterStages [data-phase="2"] .hex').every(el=>{
      const b=el.getBoundingClientRect();return b.left>=stageBox.left&&b.right<=stageBox.right;
    })&&q('#rosterStages').scrollWidth<=q('#rosterStages').clientWidth&&
      q('#rosterStages [data-phase="2"] .battle').getBoundingClientRect().top<q('#guideScroll').getBoundingClientRect().bottom;
    q('#guideBar [data-do=guideJump]').click();
    await selectTheme('amber');
    q('#guideBar [data-do=editRoster]').click();
    q('#rosterTitle').value='自用目标';
    q('#rosterFields [data-note="前期过渡"]').value='个人笔记 <b> 原样显示';
    q('#rosterFaces [data-unit="5560"]').click();
    audit();await snap('rosterEdit');
    q('#rosterSave').click();
    observePage(earlyPage);Roster.load();
    check.rosterEditSaved=q('#guideName').textContent==='自用目标'&&Roster.count===1&&Roster.search('个人笔记').length===1&&
      q('.rosterNote p').textContent.includes('<b>')&&!q('.rosterNote p b')&&!q('#rosterForm').matches(':popover-open');
    q('#guideBar [data-do=useRoster]').click();
    check.rosterTarget=boardNow().lock==='imported'&&Coach.current().context.lineup[0]==='5560'&&
      !/个人笔记|自用目标|星光阵容|原样显示/.test(JSON.stringify(Coach.current().context))&&q('#miniCopy').disabled&&!!q('#matchPanel');
    showTab('library');q('.filter[data-id=mine]').click();
    q('[data-do=deleteRoster]').click();q('[data-do=deleteRoster]').click();
    observePage(finalPage);
    check.rosterRemove=Roster.count===0&&boardNow().lock==='imported'&&Lineup.custom.heroes.length===9;
    const rosterPinKey=rosterKey+':import:mine-regression';
    localStorage.removeItem(rosterPinKey);
    const customIds=['5564','4569','3566','3558','2556','4554','1551','5565','5567'];
    const localPlan={schema:1,set:db.set,version:db.version,id:'mine-regression',title:'置顶阵容',carry:'5564',
      units:customIds.map(id=>[id,heroes[id].name]),notes:{'九羁绊':'测试笔记'},pinned:true,favorite:true};
    Roster.prepare({...localPlan,set:16});Roster.load();
    const rejected=Roster.count===0;
    Roster.prepare(localPlan);Roster.load();Roster.load();render(true);
    check.rosterPin=rejected&&Roster.count===1&&q('.rosterRow.pinned h3')?.textContent==='置顶阵容'&&
      all('.rosterRow .rosterFlag[aria-pressed=true]').length===2&&Coach.current().context.lineup[0]==='5560';
    q('#newRoster').click();
    q('#rosterTitle').value='临时自选';q('#rosterUnits').value=heroes['4558'].name+' '+heroes['5560'].name;
    q('#rosterUnits').dispatchEvent(new Event('input',{bubbles:true}));
    q('#rosterFaces [data-unit="4558"]').click();q('#rosterSave').click();
    check.rosterCreate=Roster.count===2&&q('.rosterRow h3')?.textContent==='置顶阵容'&&Roster.search('临时自选')[0].archive.carry==='4558';
    q('.rosterRow [data-do=pinRoster]').click();q('.rosterRow [data-do=starRoster]').click();
    Roster.load();render(true);
    check.rosterUnpin=!q('.rosterRow.pinned')&&!q('.rosterFlag[aria-pressed=true]')&&Roster.count===2;
    const removePlan=()=>q('.rosterRow[data-id=mine-regression] [data-do=deleteRoster]').click();
    removePlan();removePlan();Roster.load();
    check.rosterNoRestore=Roster.count===1&&!Roster.find('mine-regression');
    Roster.prepare(null);localStorage.removeItem(rosterPinKey);
    if(rosterBackup===null)localStorage.removeItem(rosterKey);else localStorage.setItem(rosterKey,rosterBackup);
    Roster.load();mode='all';showTab('live');Guide.open('imported');
    q('#guideBar [data-coach=lock]')?.click();
    // Arm explicitly, keep the old target until the requested roster is complete.
    const targetBtn=q('#scanTarget');
    const targetPage=(request,record)=>receive({type:'frame',data:{source:'live',
      frame:{match:false,lineupPage:'read',width:2560,height:1440},target:{request,record}}});
    q('#autoArchive').click();
    sendMock({...real,round:'3-2'});
    Coach.select(byCode.compId);
    const baseline=boardNow().units.join(),beforeTarget=localStorage.getItem(rosterKey);
    targetBtn.click();
    const oldToken=TargetScan.request;
    check.targetArmed=oldToken>0&&all('[data-do=scanTarget]').every(b=>b.getAttribute('aria-pressed')==='true')&&
      q('#explain').textContent.includes('收藏阵容')&&q('#railState').textContent==='识别阵容';
    targetBtn.click();
    targetPage(oldToken,finalPage);
    targetBtn.click();
    const token=TargetScan.request;
    targetPage(oldToken,finalPage);
    targetPage(token,{...finalPage,set:16});
    targetPage(token,{...finalPage,version:'bad'});
    targetPage(token,earlyPage);
    check.targetWait=token!==oldToken&&boardNow().lock===byCode.compId&&TargetScan.pending&&
      q('#explain').textContent.includes('后期')&&boardNow().units.join()===baseline&&state.held;
    const split=makePage(2,['4569','3566','3558','2556','4554','1551','5565','5567','5564']);
    split.carry=null;
    const aux=['1550','2550','2555','3552','4561','1562','2558','3554'];
    split.stage={index:2,population:17,temporary:aux,slots:[
      ...split.ids.map((id,i)=>({id,row:1+Math.floor(i/3),col:5+i%3,stars:2,items:i>6?['2004','2001']:[]})),
      ...aux.map((id,i)=>({id,row:1+Math.floor(i/3),col:1+i%3,stars:1,items:[]}))]};
    const folded={...split,stage:null,ids:['5564','5567','1551','4554','5565','1550','1562','2550','2555','2556'],folded:true};
    targetPage(token,folded);
    targetPage(token,finalPage);
    targetPage(token,{...split,stage:{...split.stage,population:16}});
    check.targetFold=boardNow().lock===byCode.compId&&TargetScan.pending;
    targetPage(token,split);
    const captured=Lineup.custom;
    check.targetApplied=!TargetScan.pending&&state.held&&boardNow().lock==='imported'&&
      captured?.heroes.length===9&&captured.archive.estimated&&captured.heroes[0].heroId==='5564'&&
      boardNow().units.join()===baseline&&localStorage.getItem(rosterKey)===beforeTarget;
    sendMock({...real,round:'3-2',shop:['5564']});
    Timeline.update({stage:'compared',details:{name:byCode.name,count:1}});
    check.targetFollows=miniRows[0].c===captured&&Coach.current().r.c===captured&&
      q('.isCurrent').dataset.comp==='imported'&&q('#guideName')?.textContent===split.title&&
      q('#guideBar small')?.textContent==='已锁定'&&Coach.current().context.lineup.length===9&&
      !Coach.current().context.lineup.some(id=>aux.includes(id))&&!JSON.stringify(Coach.current().context).includes(split.title);
    const ninth='3558',group95=[...aux,ninth],pieces95=group95.map((id,i)=>({name:id,confidence:98,star:1,slot:i===8?0:null}));
    const frame95={...real,round:'3-2',economy:{level:9,gold:30,hp:58},pieces:pieces95,units:group95,shop:[],traits:{},choices:[],missions:[]};
    sendMock(frame95);
    const plan95=Coach.current();
    check.targetQuest=plan95.quest?.value===8&&plan95.quest.step.includes('奎桑提')&&plan95.quest.step.includes('心之钢')&&
      plan95.context.smeech.join()===group95.join()&&q('.quest95')?.textContent.includes('8/9')&&
      all('.questUnits [data-state="在场"]').length===8&&!plan95.play.move.sale&&!plan95.play.move.best;
    audit();await snap('scanTarget');
    const full95={id:'7552',current:9,total:9,done:false};
    sendMock({...frame95,missions:[full95]});
    check.targetPending=Coach.current().quest?.met&&!Coach.current().quest.ready&&
      Coach.current().quest.line.includes('等结算')&&!Coach.current().recruits.some(x=>x.heroId==='7552');
    sendMock({...frame95,missions:[{...full95,done:true}]});
    check.targetCompleted=Coach.current().quest?.ready&&q('.quest95')?.textContent.includes('已解锁')&&
      !q('.questUnits')&&!Coach.current().recruits.some(x=>aux.includes(x.heroId))&&Coach.current().recruits.some(x=>x.heroId==='7552');
    targetBtn.click();targetPage(TargetScan.request,withTasks);
    check.targetAgain=Lineup.custom!==captured&&Coach.current().context.lineup[0]==='4564'&&
      !Lineup.custom.archive.estimated&&!TargetScan.pending;
    targetBtn.click();
    const superseded=TargetScan.request;
    Coach.select(byCode.compId);targetPage(superseded,split);
    check.targetOverride=boardNow().lock===byCode.compId&&!TargetScan.pending&&!Lineup.custom;
    targetBtn.click();
    const now=Date.now;
    try{
      Date.now=()=>now()+31000;
      targetPage(TargetScan.request,split);
    }finally{Date.now=now;}
    check.targetTimeout=boardNow().lock===byCode.compId&&!Lineup.custom;
    targetBtn.click();
    targetBtn.click();
    const direct={...folded,folded:false,ids:['5564','5567','1551','4554','5565','2556']};
    targetPage(TargetScan.request,direct);
    check.targetDirect=boardNow().lock==='imported'&&Lineup.custom?.heroes.length===6&&!TargetScan.pending;
    sendMock({...real,round:'3-2'});
    targetBtn.click();
    const interrupted=TargetScan.request;
    receive({type:'live',data:false});receive({type:'live',data:true});
    targetPage(interrupted,split);
    check.targetPaused=!TargetScan.pending&&Lineup.custom?.heroes.length===6;
    sendMock({...real,round:'3-2'});
    q('#guideBar [data-coach=lock]')?.click();
    q('#autoArchive').click();
    const pressure={...real,round:'3-3',units:['2563','2551','2567'],pieces:[],shop:[]};
    sendMock(pressure);
    Guide.open(kayle.compId);q('#guide [data-coach=lock]').click();
    coach('overview');switchPage('rivals');coach('saveRival');
    check.oneRival=!q('#matchPanel .matchPivot');
    q('[data-coach="rivalSlot"][data-id="1"]').click();coach('saveRival');
    q('[data-do=close]').click();
    const change=q('#matchPanel [data-do=switchComp]'),alt=change?.dataset.id;
    check.matchPivotOffer=!!alt&&boardNow().lock===kayle.compId&&!!q('.isCurrent .swapNote')&&alt!==kayle.compId;
    audit();await snap('matchPivot');
    change.click();
    check.matchSwitch=boardNow().lock===alt&&q('#guide').dataset.comp===alt&&q('.isCurrent').dataset.comp===alt;
    q('#guide [data-coach=lock]').click();
    check.matchUnlock=!boardNow().lock&&!!q('#matchPanel .matchDirections');
    receive({type:'live',data:false});
    check.matchPaused=!q('#matchPanel');
    Journal.clear();
    clearBoard();receive({type:'live',data:true});
    const deployed=E.playable(kayle).slice(0,4).map(u=>u.heroId);
    const localGame={...real,round:'4-1',economy:{...real.economy,gold:62,level:7},units:deployed,items:kayle.equips.slice(0,2).map(v=>v.equipId),
      pieces:deployed.map((name,i)=>({name,star:i?1:2,confidence:98,x:340+80*i,y:i===3?650:385,slot:i===3?1:null}))};
    sendMock(localGame);
    Coach.select(kayle.compId);
    check.readOnlyHints=!!q('.liveGrid')&&!!q('.chaseLine')&&!!q('.benchLine')&&!!q('.gearStep')&&!!q('[data-play=odds]');
    const oddsPanel=q('[data-play=odds]');
    oddsPanel.open=true;
    check.budgetSimulation=oddsPanel.textContent.includes('预算内搜齐约')&&oddsPanel.textContent.includes('2,048');
    audit();await snap('decisions');
    sendMock({...localGame,round:'4-2',choices:['2021','3093','20834']});
    sendMock({...localGame,round:'4-2',picked:['3093']});
    check.autoPick=boardNow().augments.includes('3093')&&boardNow().augments.length===1;
    sendMock({...pressure,round:'4-2',scout:true});
    check.autoScout=boardNow().rivals.filter(Boolean).length===1&&boardNow().units.join()===deployed.join()&&state.held;
    sendMock({...localGame,round:'4-3',economy:{...real.economy,hp:55}});
    sendMock({width:2560,height:1440,match:false,draft:true,round:'4-4'});
    check.draftMode=!!q('.draftView')&&!q('.matchShop')&&boardNow().units.join()===deployed.join();
    await snap('carousel');
    sendMock({...localGame,round:'4-5'});
    sendMock({finished:true,place:3,match:false});
    q('nav [data-id="review"]').click();
    check.summaries=!q('#review').hidden&&all('.reviewRow').length===4&&q('#reviewSelect').textContent.includes('第 3 名')&&!!q('.recordStats');
    audit();await snap('review');
    q('.reviewRow button').click();
    q('[data-do=clearReview]').click();q('[data-do=clearReview]').click();
    check.purge=!q('.reviewRow')&&!q('.recordStats');
    receive({type:'live',data:false});
    await submit({type:'resetCoach'});await pause(140);
    check.board.frame.pieces=real.pieces.map(({x,y,name,star,slot})=>({x,y,name,star,slot}));
  }catch(e){check.error=String(e)+' '+e.stack;}
  await submit({finish:check});
})();
