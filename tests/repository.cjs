'use strict';
// Cheap offline checks for files which are embedded or linked, not imported by
// Node, and for desktop snapshot names that cannot run on a headless checkout.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
require('./appearance.cjs');
require('./library-sync.cjs');
require('./vision-status.cjs');
require('./release-issues.cjs');
require('./release-index.cjs');
require('./sounds.cjs');
const root=path.resolve(__dirname,'..');
const read=file=>fs.readFileSync(path.join(root,file),'utf8').replace(/\r\n/g,'\n');
const list=dir=>fs.readdirSync(path.join(root,dir));
const captures=(s,re)=>Array.from(s.matchAll(re),m=>m[1]);

const conf=JSON.parse(read('src-tauri/tauri.conf.json'));
const {version}=conf;
assert.match(version,/^\d+\.\d+\.\d+$/);
const versions=[
  ['Cargo.toml',read('src-tauri/Cargo.toml').match(/^\[package\]\n[^\[]*?\nversion\s*=\s*"([^"]+)"/m)?.[1]],
  ['Cargo.lock',read('src-tauri/Cargo.lock').match(/^name = "golden-spatula-buddy"\nversion = "([^"]+)"/m)?.[1]],
  ['CHANGELOG.md',read('CHANGELOG.md').match(/^## (\d+\.\d+\.\d+)\b/m)?.[1]]
];
for(const [file,value] of versions)assert.equal(value,version,file+' and tauri.conf.json disagree');

const html=read('ui/index.html');
assert.deepEqual(captures(html,/<button data-pane="(\w+)"/g),['general','ai','data','help','about']);
assert.match(html,/<section id="aiPane"[^>]*>[^]*?<details id="apiSettings">[^]*?大模型 API 设置[^]*?id="aiForm"[^]*?<\/details>\s*<\/div>\s*<section id="knowledgePane"/);
assert.match(html,/name="bookView" type="radio" value="guides" checked/);
const files=list('ui');
const binary=file=>fs.readFileSync(path.join(root,file));
const icon=binary('src-tauri/icons/icon.ico');
assert.ok(icon.equals(binary('ui/mark.ico')),'WebView and Windows icons disagree');
assert.ok(icon.includes(binary('src-tauri/icons/icon.png')),'The README icon differs from the Windows 256px icon');
const actions=require('node:vm').runInNewContext(read('ui/actions.js')+'\nActions',{MutationObserver:class{},esc:s=>s});
const artwork=list('ui/icons');
for(const name of ['sword','library','chart','back'])assert.ok(artwork.includes(name+'.png'),name);
for(const name of artwork){
  const image=binary('ui/icons/'+name);
  assert.ok(actions.icon(path.parse(name).name).includes('href="icons/'+name+'"'),'Missing icon mapping for '+name);
  assert.equal(image.toString('ascii',1,4),'PNG',name);
  assert.deepEqual([image.readUInt32BE(16),image.readUInt32BE(20),image[25]],[96,96,6],name+' must be RGBA');
}
for(const glyph of captures(html,/data-(?:glyph|icon)="([a-zA-Z]+)"/g)){
  assert.match(actions.button('',glyph,'测试'),/<svg |<img /,'Missing control '+glyph);
}
const buttons=captures(html,/<button\b([^>]*)>/g);
assert.ok(buttons.some(b=>b.includes('data-do="showLibrary"')&&b.includes('data-glyph="mainAdd"')&&b.includes('data-caption="添加主玩"')));
for(const button of buttons){
  assert.doesNotMatch(button,/data-glyph="plus"/,'A standalone add action needs an illustrated subject');
}
for(const [glyph,subject] of Object.entries({strategyAdd:'book',rosterAdd:'board',unitAdd:'person',profileAdd:'plug',hexAdd:'hex',gearAdd:'gear'})){
  const svg=actions.icon(glyph,true);
  assert.ok(svg.includes('icons/'+subject+'.png')&&svg.includes('<circle')&&svg.includes('<path'),glyph+' needs artwork and its add badge');
}
for(const [id,caption] of [['openPoster','一图流导入'],['newRoster','新建阵容'],['addMemory','新建策略'],['rosterPick','加弈子']]){
  const found=buttons.filter(b=>b.includes(' id="'+id+'"'));
  assert.equal(found.length,1,caption+' needs its own button');
  const [button]=found;
  assert.ok(button.includes('data-caption="'+caption+'"'),caption+' needs a visible label');
  const glyph=button.match(/data-glyph="(\w+)"/)?.[1];
  assert.match(actions.icon(glyph,true),/<image\b[^>]*href="icons\/\w+\.png"/,caption+' needs a full-color icon');
}
assert.equal(captures(html,/<img\b[^>]*?src="(mark\.png)"/g).length,2,'Use the same mark for the header and About');
const readme=read('README.md');
const license=read('LICENSE');
assert.match(license,/^MIT \+ NO CLAUDE License \(MITNC-1\.0\)\nSPDX-License-Identifier: LicenseRef-MITNC-1\.0\n/);
assert.match(read('src-tauri/Cargo.toml'),/^license-file = "\.\.\/LICENSE"$/m);
assert.match(read('models/builtin/MIT.txt'),/^MIT License\n/);
assert.match(readme,/href="LICENSE"><img [^>]*MITNC--1\.0/);
assert.match(readme,/github\/v\/release\/iamKyun\/Golden-Spatula-Buddy\?/);
assert.ok(readme.includes('/Golden-Spatula-Buddy/windows.yml?branch=main')&&
  fs.existsSync(path.join(root,'.github/workflows/windows.yml')),'README build badge must track the main Windows workflow');
const sections=new Set(captures(readme,/^## (.+)$/gm).map(title=>title.trim().toLowerCase().replaceAll(' ','-')));
for(const id of captures(readme,/<a href="#([^"]+)"/g)){
  assert.ok(sections.has(id),'README navigation points to a missing heading: '+id);
}
const guide=readme.match(/!\[.*?\]\((docs\/assets\/coach-guide[^)]+\.svg)\)/)?.[1];
assert.ok(guide,'Missing README guide');
const diagram=read(guide);
const actionHash=require('node:crypto').createHash('sha256').update(binary('src-tauri/assets/overlay/actions.png')).digest('hex');
assert.ok(diagram.includes('data:image/png;base64,'+binary('src-tauri/assets/overlay/corgi.png').toString('base64'))&&
  diagram.includes('data-sheet-sha256="'+actionHash+'"'),'Refresh the pinned coach in the README with node tools/coach-guide.cjs');
for(const id of ['corgi','up','down','back','buy']){
  assert.ok(diagram.includes('<image id="'+id+'"')&&diagram.includes('<use href="#'+id+'"'),'Missing illustrated guide action '+id);
}
const refs=captures(html,/<(?:script|link|img)\b[^>]*?\b(?:href|src)=["']([^"']+)["']/gi);
for(const ref of refs)assert.ok(fs.statSync(path.join(root,'ui',ref)).isFile(),'Missing UI file '+ref);
// The coach loads these transparent sheets on demand, outside the HTML.
for(const name of ['march','study','hop','cheer','nap','salute','study-small','hop-small','nap-small','salute-small']){
  const file=fs.readFileSync(path.join(root,'ui','corgi',name+'.webp'));
  const edge=name.endsWith('-small')?96:336;
  assert.equal(file.toString('ascii',8,16),'WEBPVP8X',name);
  assert.equal(file.readUInt32LE(4)+8,file.length,name+' truncated');
  assert.equal(file[20]&0x12,0x10,name+' must be a static transparent sheet');
  assert.deepEqual([file.readUIntLE(24,3)+1,file.readUIntLE(27,3)+1],[10*edge,6*edge],name+' must have 60 cells');
}
const modules=refs.filter(f=>/\.(js|css)$/.test(f));
assert.deepEqual(modules.slice().sort(),files.filter(f=>/\.(js|css)$/.test(f)).sort(),'Load each UI module once');
// Tauri embeds the entire UI folder, including decorations left behind by a redesign.
const uiSource=[html,...modules.map(file=>read('ui/'+file))].join('\n');
const images=names=>names.filter(name=>/\.(png|svg|ico|webp|jpe?g|gif)$/i.test(name));
for(const name of images(files)){
  assert.ok(uiSource.includes('"'+name+'"')||uiSource.includes("'"+name+"'"),'Unused UI image: '+name);
}
const overlays=list('src-tauri/src/overlay').filter(f=>f.endsWith('.rs')).map(f=>read('src-tauri/src/overlay/'+f));
const used=captures([read('src-tauri/src/overlay.rs'),...overlays].join('\n'),/include_bytes!\(\s*"[^"]*assets\/overlay\/([^"]+)"/g);
assert.deepEqual(images(list('src-tauri/assets/overlay')).sort(),[...new Set(used)].sort(),
  'Missing or unused native overlay artwork');
const sounds=captures(read('src-tauri/src/sound.rs'),/include_bytes!\(\s*"\.\.\/sounds\/([^"]+\.wav)"/g);
assert.deepEqual(list('src-tauri/sounds').filter(f=>/\.wav$/i.test(f)).sort(),sounds.sort(),
  'Missing, repeated or unused sound effect');
const {verify:verifyVision,checkSpecs,checkSize}=require('../tools/verify-vision.cjs');
for(const [file,max] of [
  ['identity.json',64*1024],['identity.onnx',2*1024**2],
  ['augments.json',256*1024],['augments.onnx',4*1024**2],
  ['board.onnx',32*1024**2-1],['source.zip',32*1024**2]
]){
  checkSize(file,1);
  checkSize(file,max);
  for(const size of [0,max+1])assert.throws(()=>checkSize(file,size),/Invalid built-in file size/);
}
const manifest=binary('models/builtin/manifest.json');
const vision=verifyVision(Buffer.concat([Buffer.from('executable'),manifest]));
assert.equal(vision.files,18);
assert.throws(()=>verifyVision(manifest.subarray(0,-1)),/outdated embedded vision manifest/);
const [names,identity,augments]=['names','identity','augments'].map(name=>JSON.parse(read('models/builtin/'+name+'.json')));
const specs=(piece,icons=augments)=>checkSpecs(JSON.parse(manifest),names,piece,icons);
assert.throws(()=>specs({...identity,privatePath:'extra'}),/Unexpected identity fields/);
assert.throws(()=>specs({...identity,set:names.set+1}),/Invalid identity specification/);
assert.throws(()=>specs({...identity,sha256:augments.sha256}),/Mismatched identity model/);
assert.throws(()=>specs({...identity,ids:identity.ids.toReversed()}),/identity classes/);
assert.throws(()=>specs(identity,{...augments,groups:augments.groups.toReversed()}),/Unordered augment groups/);
const verifySounds=require('../tools/verify-sounds.cjs');
const recordingDir='src-tauri/sounds/voice';
const recordings=fs.existsSync(path.join(root,recordingDir))?list(recordingDir).filter(f=>/\.wav$/i.test(f)):[];
const audio=Buffer.concat([...sounds.map(f=>binary('src-tauri/sounds/'+f)),...recordings.map(f=>binary(recordingDir+'/'+f))]);
assert.deepEqual(verifySounds(audio),{effects:sounds.length,voices:recordings.length});
assert.throws(()=>verifySounds(audio.subarray(0,audio.length-1)),/Missing or outdated embedded audio/);
assert.equal(modules.filter(f=>f.endsWith('.js')).at(-1),'app.js','Initialize after the UI modules');
const nodeIds=captures(html,/\sid=["']([^"']+)["']/g);
assert.equal(new Set(nodeIds).size,nodeIds.length,'Duplicate HTML IDs');

const css=modules.filter(f=>f.endsWith('.css')).map(file=>read('ui/'+file)).join('\n');
// A numeric badge or a Latin label must follow the same preference as the surrounding Chinese.
for(const [,value] of css.matchAll(/(?:^|[;{\s])font(?:-family)?\s*:\s*([^;}]+)/gm)){
  assert.ok(/var\(--(?:font|heading)\)|^inherit$|^"Buddy (?:Text|Action|Sans)"$/.test(value.trim()),
    'Use the shared desktop typeface for mixed scripts: '+value);
}
const webFonts=captures(css,/url\(["']?(fonts\/[^"')]+\.(?:ttf|otf|woff2))(?=["')])/gi);
const nativeFonts=captures(read('src-tauri/src/overlay/canvas.rs'),/"(fonts\/[^"]+\.(?:ttf|otf))"/gi);
assert.ok(webFonts.length);
const shared=webFonts.filter(file=>!file.endsWith('.woff2'));
assert.deepEqual([...new Set(shared)].sort(),[...new Set(nativeFonts)].sort(),'Original and pinned coach fonts disagree');
assert.ok(webFonts.includes('fonts/SourceHanSansCN-VF.ttf.woff2'),'Missing local desktop face');
for(const file of webFonts)assert.ok(fs.statSync(path.join(root,'ui',file)).size>0,'Missing '+file);
const notices=read('tools/notices.cjs');
for(const license of list('ui/fonts').filter(f=>f.endsWith('-LICENSE.txt'))){
  assert.ok(notices.includes(license),'Missing font notice for '+license);
}

const steps=captures(read('src-tauri/checks/webview.js'),/\bsnap\(['"]([^'"]+)['"]\)/g);
const registry=read('src-tauri/src/smoke.rs').match(/matches!\(\s*stage\.as_str\(\),([\s\S]*?)\)\s*\{/)?.[1];
assert.ok(steps.length&&registry,'Missing desktop snapshot registrations');
const allowed=new Set(captures(registry,/"([^"]+)"/g));
for(const step of steps)assert.ok(allowed.has(step),'Unregistered desktop snapshot '+step);

const docs=['AGENTS.md','README.md','CHANGELOG.md','CONTRIBUTING.md',
  ...list('docs').filter(f=>f.endsWith('.md')).map(f=>'docs/'+f)];
for(const file of docs){
  const links=captures(read(file),/(?:\]\(|<(?:img|a)\b[^>]*?\b(?:src|href)=")([^)"\s]+)/gi);
  for(const link of links){
    if(/^(?:[a-z]+:|#|\/\/)/i.test(link))continue;
    const target=decodeURIComponent(link.split('#')[0]);
    assert.ok(fs.existsSync(path.resolve(root,path.dirname(file),target)),file+' links to missing '+target);
  }
}
console.log('PASS • v'+version+', '+modules.length+' UI modules, shared fonts, '+allowed.size+' snapshot names and '+docs.length+' documents');
