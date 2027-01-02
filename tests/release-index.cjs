'use strict';
const assert=require('node:assert/strict');
const {createHash}=require('node:crypto');
const {buildIndex,checkIndex,preventDowngrade,downloadPage,verifyDownloads}=require('../tools/release-index.cjs');

// All negative tests use memory fixtures. No network, real bundle or output file is needed.
const tag='v1.10.2';
const repo='iamKyun/Golden-Spatula-Buddy';
const releases='https://github.com/'+repo+'/releases';
const sha=b=>createHash('sha256').update(b).digest('hex');
const files=new Map();
const source={
  url:'https://api.github.com/repos/'+repo+'/releases/123',
  draft:false,prerelease:false,published_at:'2026-12-31T12:30:00Z',
  tag_name:tag,html_url:releases+'/tag/'+tag,body:'## 更新\n\n- 保留 [说明](https://github.com/'+repo+'/issues/1)',
  author:{login:'not-copied'},upload_url:'https://example.invalid/?sig=private',assets:[]
};
for(const suffix of ['-Setup.exe','.zip']){
  const file='GoldenSpatulaBuddy-'+tag+'-Windows-x64'+suffix;
  const pkg=Buffer.from('fixture '+suffix);
  files.set(file,pkg);
  files.set(file+'.sha256',Buffer.from(sha(pkg)+(suffix==='.zip'?' *':'  ')+file+'\r\n'));
}
for(const [name,bytes] of files)source.assets.push({
  name,size:bytes.length,state:'uploaded',browser_download_url:releases+'/download/'+tag+'/'+name,
  digest:'sha256:'+sha(bytes),uploader:{login:'not-copied'}
});
const read=name=>files.get(name);
const index=buildIndex(source,null,{tag_name:'v1.9.12'},read);
assert.deepEqual(buildIndex({...source,assets:source.assets.slice().reverse()},null,index,read),index);
assert.deepEqual(checkIndex(index),index);
assert.equal(index.body,source.body);
assert.doesNotMatch(JSON.stringify(index),/private|author|url":".*example\.invalid|not-copied/);
assert.throws(()=>checkIndex({...index,url:source.url}),/公开字段/);
assert.throws(()=>checkIndex(source),/公开字段/);
assert.throws(()=>buildIndex(source,null,{tag_name:'v1.11.0'},read),/回退/);
for(const [older,newer] of [['v1.0.9','v1.0.10'],['v1.9.10','v1.10.0'],['v1.999999.9','v2.0.0']]){
  preventDowngrade(older,newer);
  assert.throws(()=>preventDowngrade(newer,older),/回退/);
}
function reject(change){
  const data=structuredClone(source);
  change(data);
  let reads=0;
  assert.throws(()=>buildIndex(data,null,null,()=>{reads++;return Buffer.alloc(0);}));
  assert.equal(reads,0,'An invalid API record must fail before resolving a local asset path');
}
for(const value of ['1.10.2','v1.10','v1.10.2-beta','v1.01.2','v1.0.1234567','v1.0.2\n','v../0.2',null]){
  reject(d=>{d.tag_name=value;});
}
for(const key of ['draft','prerelease']){
  reject(d=>{d[key]=true;});
  reject(d=>{delete d[key];});
}
for(const published_at of [null,'','2026-02-30T00:00:00Z','yesterday'])reject(d=>{d.published_at=published_at;});
reject(d=>{d.url=d.url.replace(repo,'other/project');});
reject(d=>{d.html_url+='/';});
reject(d=>{d.body='过'.repeat(16385);});
reject(d=>{d.body='未配对的字符\ud800';});
reject(d=>{d.body='https://release-assets.githubusercontent.com/download?sig=test';});
reject(d=>{d.assets.pop();});
reject(d=>{d.assets.push(d.assets[1]);});
reject(d=>{d.assets[2]=d.assets[1];});
for(const [key,value] of [
  ['name','../setup.exe'],['name','..\\setup.exe'],['name',source.assets[0].name.toLowerCase()],
  ['state','new'],['size',0],['size',.1],['size',128*1024*1024+1],['size','45'],
  ['digest',null],['digest','sha256:'+'F'.repeat(64)],['digest','sha256:'+'0'.repeat(63)],
  ['browser_download_url',source.assets[0].browser_download_url+'?sig=private'],
  ['browser_download_url',source.assets[0].browser_download_url.replace(repo,'other/project')]
])reject(d=>{d.assets[0][key]=value;});
reject(d=>{d.assets[3].size=1025;});
for(const [name,bytes] of files){
  const altered=Buffer.from(bytes);
  altered[0]^=1;
  assert.throws(()=>buildIndex(source,null,null,n=>n===name?altered:read(n)),/GitHub 记录/);
}
for(const suffix of ['-Setup.exe','.zip']){
  const name='GoldenSpatulaBuddy-'+tag+'-Windows-x64'+suffix;
  const correct=sha(files.get(name));
  for(const line of [correct+'  other.zip','0'.repeat(64)+'  '+name,correct+'  '+name+'\n\n']){
    // Even if the API agrees on sidecar bytes, they must still identify the package.
    const data=structuredClone(source),bytes=Buffer.from(line);
    const side=data.assets.find(a=>a.name===name+'.sha256');
    Object.assign(side,{size:bytes.length,digest:'sha256:'+sha(bytes)});
    assert.throws(()=>buildIndex(data,null,null,n=>n===side.name?bytes:read(n)),/包名或摘要/);
  }
}
const page=downloadPage(index);
assert(!page.includes(index.body)&&!page.includes('example.invalid'));
for(const asset of [index.assets[0],index.assets[2]]){
  for(const prefix of ['','https://gh-proxy.com/','https://ghproxy.net/']){
    assert(page.includes(']('+prefix+asset.browser_download_url+')'));
  }
  assert(page.includes(asset.digest.slice(7)));
}
verifyDownloads(index,page.replace(/\n/g,'\r\n'));
assert.throws(()=>verifyDownloads(index,page.replace('ghproxy.net','example.invalid')),/不一致/);
assert.throws(()=>verifyDownloads(index,page.replace(index.assets[2].digest.slice(7),'ab')),/不一致/);
verifyDownloads(checkIndex(require('../updates/latest.json')));
console.log('更新清单格式、发行附件和版本顺序检查通过');
