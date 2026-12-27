'use strict';
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const engine=require('../ui/engine');
const root=path.resolve(__dirname,'..');
const read=f=>JSON.parse(fs.readFileSync(path.join(root,f),'utf8'));
const db=fs.existsSync(path.join(root,'app/library.json'))?read('app/library.json'):null;
const live=read('.work/sync-test/library.json');
const smoke=read('.work/smoke/smoke.json');
assert.deepEqual(smoke.brand,['金铲铲搭子 - Golden Spatula Buddy','金铲铲搭子','金铲铲搭子']);
assert.equal(smoke.appVersion,'v'+read('src-tauri/tauri.conf.json').version);
assert.equal(smoke.versionFits,true);
assert.deepEqual(smoke.settingsLabels,['通用','AI 教练','数据与知识库','使用说明']);
assert.equal(smoke.error,undefined,smoke.error);
assert.deepEqual(smoke.sourceLinks,['https://www.dataj.cc/comp']);
for(const key of ['creditsTip','creditPlacement','creditsMiniHidden','creditsFit'])assert.equal(smoke[key],true,key);
for(const field of ['fromList','guideOpen','stageHero','hexHero','keepGuide','equipHero','lockGuide','listTop','miniGuide','libraryGuide','noCodeGuide','manualGuide','sideHero','sideRemove','liveGuide','coachHero','stayList','coachGuide','guideFits','heroFits']){
  assert.equal(smoke[field],true,field);
}
const kayle=live.comps.find(c=>c.name==='五杀摇滚');
assert.deepEqual(smoke.kayleItems,kayle.equips.filter(e=>e.heroId==='4558').map(e=>e.equipId));
assert.equal(smoke.recipes,6);
assert.equal(smoke.popular,5);
assert.equal(smoke.kayleStats[0],live.heroStats['4558'].top4Rate.toFixed(2)+'%');
for(const name of ['versionGear','pickHero','jumpBuild','wideGuideFits'])assert.equal(smoke[name],true,name);
assert.ok(live.heroes.every(h=>live.heroStats[h.id]?.recommendedEquips.some(e=>live.items.some(i=>i.id===e.equipId))));
assert.equal(smoke.themeRestored,true);
for(const field of ['unified','prefRestored','draft','discarded','syncPending','visionDownload','visionDeferred','visionRetry','visionReady','restoreLibrary','tooltip','miniTooltip','smallTooltip','staySettings','saveUI','focusTip','confirmReset','liveIcon']){
  assert.equal(smoke[field],true,field);
}
assert.ok(smoke.buttonChecks>=12);
assert.deepEqual(smoke.toolPages,['overview','board','gear','hex','rivals']);
assert.deepEqual(smoke.settingsFit,[true,true,true,true]);
assert.equal(new Set(smoke.palettes).size,4);
assert.equal(smoke.miniTheme,smoke.palettes[1]);
assert.equal(smoke.retainedTheme,'violet');
assert.deepEqual(smoke.rig.steps,[true,true,true,true,true]);
assert.equal(smoke.rig.calls,5);
assert.deepEqual(smoke.rig.replies.map(m=>m.calls),[3,2]);
for(const r of smoke.rig.replies){
  assert.equal(r.managed,false);
  for(const t of ['read_state','rank_comps','economy_plan','plan_rounds','lookup_guide','validate_action'])assert.ok(r.tools.includes(t));
}
assert.equal(smoke.unlimited,true);
assert.equal(smoke.rig.meter,'5 次');
assert.match(smoke.rig.detail,/买完剩 48 金/);
assert.deepEqual(smoke.rig.progressSteps,['compared','purchase','compared']);
assert.deepEqual(smoke.rounds,['4-2','4-3']);
assert.ok(smoke.shopThumbs>=1);
assert.match(smoke.spend,/52 → 48 金.*利息 5 → 4 金/);
assert.equal(smoke.preferred,'4558');
assert.deepEqual(smoke.vitals,['4-3','52 金','73 血']);
for (const key of ['actionFits','dockFits','actionLast','recap','dockBadge','dockDetach','dockOpen','foldNoRequest'])assert.equal(smoke[key],true,key);
assert.equal(smoke.heldHistory,true);
assert.equal(smoke.resumed,true);
assert.equal(smoke.directSettings,true);
assert.equal(smoke.newGame,true);
assert.equal(smoke.gameExit,true);
assert.equal(smoke.replayPreview,true);
assert.equal(smoke.historyBounded,true);
assert.match(smoke.budget,/凯尔.*48/);
assert.deepEqual(smoke.foldSize,[294,62,true,true]);
assert.deepEqual(smoke.dockSize,[344,330,true,true]);
for(const field of ['coachNormal','coachWide','coachDock','coachNarrow']){
  const layout=smoke[field];
  assert.ok(layout.fits&&layout.costRow,field+' '+JSON.stringify(layout));
}
assert.ok(smoke.coachNormal.width>=Math.min(400,smoke.coachNormal.viewport*.30));
assert.ok(smoke.coachNormal.center>=smoke.coachNormal.viewport*.47);
assert.ok(smoke.coachWide.width>=smoke.coachNormal.width&&smoke.coachWide.width<=490);
assert.equal(smoke.coachDock.width,344);
assert.equal(smoke.coachNarrow.width,304);
for(const field of ['meterHint','historyHeld','jumpBack'])assert.equal(smoke[field],true,field);
assert.deepEqual(smoke.fits,[true,true,true,true,true]);
for(const key of ['readOnlyHints','budgetSimulation','autoPick','autoScout','draftMode','summaries','purge','matchRefresh','oneRival','matchPivotOffer','matchSwitch','matchUnlock','matchEnter','matchLock','matchChoices','matchTaken','matchBrowse','matchReturn','codeBeforeMatch','codeFits','codeLock','codeInvalid','codeBatch','codeSwap','codeRejectBoard','codeScan','codeCarry','codeCustom','codeSeparate','codeRemember','codeForget','matchReset','matchPaused','idle','noPrematch','previewLocal','clipThumbs','clipEdit','readFirst','comparing','done','miniFromDock','dockRestored','paused','cleared'])assert.equal(smoke[key],true,key);
assert.equal(smoke.demoRemoved,true);
assert.equal(smoke.gearPlus,smoke.gear+1);assert.equal(smoke.rivalCount,1);
assert.equal(smoke.hex,3);assert.equal(smoke.gold,37);
assert.ok(smoke.lookups>=4);assert.ok(smoke.configVisible);
for(const key of ['scoutSeparated','autoMini','automatic','noFunds','seenOnce','deduped','noStale','second'])assert.equal(smoke[key],true,key);
assert.equal(smoke.previewCount,3);
assert.equal(smoke.board.frame.pc,true);
for(const key of ['watch','overlayOff','overlayOn','hudMain','hudMini','hudDock','hudRestored','seasonGuard','horizon','shopStale','combatIdle'])assert.equal(smoke[key],true,key);
assert.deepEqual(smoke.board.quick,{ids:['4569','4558','2557','2550','3552'],pc:true,gold:52});
const hud=smoke.board.hud;
assert.ok(hud.mousePass&&hud.noActivate&&hud.hidden&&hud.aligned&&hud.blended,JSON.stringify(hud));
assert.deepEqual(hud.centers,[449,555]);
assert.equal(smoke.slimHud,true);
assert.deepEqual(hud.fonts,[true,true]);
assert.equal(smoke.dockFonts,true);
assert.equal(smoke.miniFonts,true);
assert.equal(smoke.pcPlate,true,JSON.stringify(hud));
assert.deepEqual(hud.caption,[480,114]);
assert.ok(hud.wings&&hud.robot>=12&&hud.shopHeight>=25,JSON.stringify(hud));
if(hud.foreground)assert.equal(hud.hitTest,3);
assert.deepEqual(smoke.board.frame.economy,{gold:52,hp:73,level:7,xp:[24,48],timer:19});
assert.equal(smoke.board.frame.round,'4-2');
assert.equal(smoke.started,true);assert.equal(smoke.stopped,true);
assert.equal(smoke.noHints,true);
assert.equal(smoke.noHelpHints,true);
assert.equal(smoke.pasteButton,true);
assert.match(smoke.emptyMessage,/剪贴板里没有图片/);
assert.match(smoke.badImageMessage,/未识别到棋盘/);
assert.match(smoke.goodMessage,/已从剪贴板导入/);
assert.equal(smoke.keptLive,true);
assert.equal(smoke.imported.source,'clipboard');
assert.equal(smoke.miniCopy,'复制首选阵容码');
assert.equal(smoke.miniMinimized,'true');
assert.equal(smoke.miniRestored,true);
assert.doesNotMatch(fs.readFileSync(path.join(root,'src-tauri/Cargo.lock'),'utf8'),/name = "(tauri-plugin-global-shortcut|global-hotkey)"/);
assert.equal(smoke.caption,3);
assert.equal(smoke.draggable,'deep');
assert.equal(smoke.captionVisible,true);
assert.equal(smoke.captionAfterMini,true);
assert.equal(smoke.decoration,'false');
assert.equal(smoke.minimized,'true');
assert.deepEqual(smoke.maximized.slice(0,2),[true,'还原']);
assert.deepEqual(smoke.restoredSize,[...smoke.initial,'最大化']);
assert.equal(smoke.escape,true);
assert.equal(smoke.reason,true);
for(const label of ['本地推算','DataJ 对局样本'])assert.ok(smoke.origins.includes(label));
if(live.set===19){
  assert.ok(live.heroes.filter(h=>h.unlock).length>=32);
  assert.equal(smoke.heroGate,true);assert.equal(smoke.guideRules,true);
  for(const key of ['panelRead','panelHidden','panelFull','panelDone','panelUndo'])assert.equal(smoke[key],true,key);
}
if(smoke.initial[0]>=1032&&smoke.initial[1]===815)assert.ok(smoke.visibleRows>=2);
assert.deepEqual(smoke.initial,smoke.expanded.slice(0,2));
assert.deepEqual(smoke.compact,[310,244,'compact',3]);
assert.ok(smoke.sharedLineup.width>=800);
for(const k of ['myRosters','rosterPanel','rosterEdit','rosterBoard','scanTarget'])assert.ok(smoke[k].width>=800,k);
for(const k of ['rosterReject','rosterSave','rosterList','rosterGuide','rosterBoardFits','rosterEditSaved','rosterTarget','rosterRemove','rosterPin','rosterCreate','rosterUnpin','rosterNoRestore'])assert.equal(smoke[k],true,k);
for(const k of ['targetMini','targetDock','targetSmall','targetUnpinned','targetArmed','targetWait','targetFold',
  'targetApplied','targetFollows','targetQuest','targetPending','targetCompleted','targetAgain','targetOverride','targetTimeout','targetDirect','targetPaused'])assert.equal(smoke[k],true,k);
assert.equal(smoke.board.width,2560);assert.equal(smoke.board.height,1440);
assert.equal(smoke.board.frame.match,true);assert.equal(smoke.recommendation,'五杀摇滚');
assert.equal(smoke.imported.title,smoke.recommendation);assert.equal(smoke.six,6);
assert.equal(smoke.loaded,live.comps.filter(c=>c.gameCode).length);
assert.equal(smoke.library,live.comps.length);assert.equal(smoke.noCode,live.comps.length-smoke.loaded);
assert.ok(smoke.portraits>0 && smoke.choices>0 && smoke.steps>0);
assert.equal(smoke.search,1);assert.equal(smoke.manual,'五杀摇滚');
const ids=new Set(live.heroes.map(h=>h.id));
for(const c of live.comps){
  const old=db?.comps.find(p=>p.compId===c.compId);
  if(old && live.version===db.version) assert.equal(old.gameCode,c.gameCode);
  for(const h of engine.playable(c))assert.ok(ids.has(h.heroId));
  for(const stage of c.steps)for(const plan of stage.builds)
    for(const h of plan.heroes)assert.ok(ids.has(h.heroBaseId));
}
const expected=['6护卫','五杀摇滚','高能流行'];
for(const width of [1280,1920,2560])for(let i=0;i<4;i++){
  const frame=read('.work/rust-'+width+'-'+i+'.json');
  if(i===3){assert.equal(frame.match,false);continue;}
  const picks=engine.rank(live,frame,{codesOnly:true});
  assert.equal(picks[0].c.name,expected[i]);
  assert.ok(picks.every(r=>r.c.gameCode));
  assert.ok(picks[0].matched.every(h=>frame.units.includes(h.heroId)));
  assert.ok(picks[0].buying.every(h=>!frame.units.includes(h.heroId)&&frame.shop.includes(h.heroId)));
  const state=engine.stabilize(null,frame,10000);
  assert.equal(engine.stabilize(state,null,10100).held,true);
  assert.equal(engine.stabilize(state,null,17500),null);
}
console.log('PASS • 4 palettes + reload, 6 Rig tools, 3+2 requests, 9 matches, 3 non-matches, '+(smoke.board.fixture?'2K fixture (no WGC)':'2K capture')+', clipboard, overlay, no global shortcuts');
