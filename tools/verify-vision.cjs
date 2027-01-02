'use strict';
// The EXE pins the manifest bytes. Check them against the distribution files,
// never against a user's installation, experiment or cached download.
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const {createHash}=require('node:crypto');
const source=path.resolve(__dirname,'../models/builtin');
const read=name=>fs.readFileSync(path.join(source,name));
const runtime=fs.readFileSync(path.join(__dirname,'../src-tauri/src/vision.rs'),'utf8');
// Pack::classifier accepts both endpoints. Read the Rust constants as
// products of integers so a larger model cannot silently fail at launch.
const limits=new Map();
for(const [prefix,stem] of [['IDENTITY','identity'],['AUGMENT','augments']]){
  for(const [kind,ext] of [['SPEC','json'],['MODEL','onnx']]){
    const key=prefix+'_'+kind+'_BYTES';
    const value=runtime.match(new RegExp('\\bconst '+key+': u64 = (\\d+(?: *\\* *\\d+)*);'))?.[1];
    assert.ok(value,'Missing Rust file limit: '+key);
    limits.set(stem+'.'+ext,value.split('*').reduce((n,k)=>n*Number(k),1));
  }
}
function checkSize(name,size){
  const loaded=name.endsWith('.onnx')||name==='names.json'||name==='onnxruntime.dll';
  // Pack::bytes uses a strict upper bound. Keep the inclusive limit for documentation and source.
  const max=limits.get(name)??(32*1024**2-(loaded?1:0));
  assert.ok(Number.isSafeInteger(size)&&size>0&&size<=max,'Invalid built-in file size: '+name+' (1–'+max+' bytes)');
}
const sorted=keys=>keys.every((id,i)=>!i||keys[i-1]<id);
function labels(rows){
  assert.ok(Array.isArray(rows)&&rows.length>0,'Missing vision labels');
  const keys=rows.map(pair=>{
    assert.ok(Array.isArray(pair)&&pair.length===2&&typeof pair[0]==='string'&&/^\d{1,12}$/.test(pair[0])&&
      typeof pair[1]==='string'&&pair[1].trim(),'Invalid vision label');
    return pair[0];
  });
  assert.ok(sorted(keys),'Unordered or repeated vision labels');
  return keys;
}
function checkSpecs(manifest,names,identity,augments){
  assert.deepEqual(Object.keys(names).sort(),['labels','set'],'Unexpected shop label fields');
  assert.ok(Number.isSafeInteger(names.set)&&names.set>0,'Invalid vision season');
  const roster=new Set(labels(names.labels));
  assert.ok(roster.size>30,'Incomplete vision roster');
  for(const [kind,spec,min] of [['identity',identity,.95],['augments',augments,.99]]){
    const fields=kind==='identity'?['ids','roster']:['groups'];
    assert.deepEqual(Object.keys(spec).sort(),['format','set','sha256','threshold',...fields].sort(),'Unexpected '+kind+' fields');
    assert.ok(spec.format===1&&spec.set===names.set&&Number.isFinite(spec.threshold)&&
      spec.threshold>=min&&spec.threshold<1,'Invalid '+kind+' specification');
    assert.equal(spec.sha256,manifest[kind+'.onnx'],'Mismatched '+kind+' model');
  }
  assert.deepEqual(identity.roster,names.labels,'Shop and identity rosters disagree');
  assert.ok(Array.isArray(identity.ids)&&identity.ids.length>=2&&sorted(identity.ids)&&
    identity.ids.every(id=>roster.has(id)),'Unknown or repeated identity classes');
  const groups=augments.groups;
  assert.ok(Array.isArray(groups)&&groups.length>=2&&groups.length<=1024,'Invalid augment group count');
  const ids=groups.map(labels);
  assert.ok(sorted(ids.map(group=>group[0])),'Unordered augment groups');
  const flat=ids.flat();
  assert.equal(new Set(flat).size,flat.length,'Repeated augment class');
}
function verify(binary){
  assert.ok(fs.lstatSync(source).isDirectory(),'Expected a local built-in model directory');
  const raw=read('manifest.json');
  assert.ok(binary.includes(raw),'Missing or outdated embedded vision manifest');
  const manifest=JSON.parse(raw);
  // Share the installer's literal allowlist. A manifest entry alone cannot
  // authorize an extra file, a subdirectory or a training artifact.
  const fixtures=fs.readFileSync(path.join(__dirname,'fixtures.ps1'),'utf8');
  const body=fixtures.match(/^function Get-BuddyBuiltinNames\s*\{([^}]+)\}/m)?.[1];
  assert.ok(body,'Missing built-in file allowlist');
  const allowed=Array.from(body.matchAll(/'([^']+)'/g),m=>m[1]).sort();
  // 215 characters for the install directory plus NSIS temporary path and model folder.
  assert.ok(allowed.every(name=>name.length<=16),'Built-in model path is too long for an in-app upgrade');
  assert.deepEqual([...Object.keys(manifest),'manifest.json'].sort(),allowed,'Unexpected vision manifest entries');
  assert.deepEqual(fs.readdirSync(source).sort(),allowed,'Unexpected built-in files');
  const models=allowed.filter(name=>name.endsWith('.onnx'));
  assert.equal(models.length,5,'Missing vision model');
  for(const name of allowed){
    const stat=fs.lstatSync(path.join(source,name));
    assert.ok(stat.isFile(),'Invalid built-in file: '+name);
    checkSize(name,stat.size);
    if(name==='manifest.json')continue;
    assert.equal(createHash('sha256').update(read(name)).digest('hex'),manifest[name],'Vision digest mismatch: '+name);
  }
  assert.equal(manifest['onnxruntime.dll'],runtime.match(/const RUNTIME: &str = "([0-9a-f]{64})"/)?.[1],
    'ONNX Runtime differs from the reader');
  const names=JSON.parse(read('names.json'));
  checkSpecs(manifest,names,JSON.parse(read('identity.json')),JSON.parse(read('augments.json')));
  return {set:names.set,models:models.length,files:allowed.length};
}
if(require.main===module){
  const {set,models,files}=verify(fs.readFileSync(process.argv[2]));
  console.log('PASS • Embedded S'+set+' vision manifest matches '+models+' models and all '+files+' built-in files');
}
module.exports={verify,checkSpecs,checkSize};
