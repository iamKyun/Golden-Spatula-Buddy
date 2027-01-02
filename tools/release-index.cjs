'use strict';
// Offline only. Supply a public GitHub release response after the assets are published.
const fs=require('node:fs');
const path=require('node:path');
const {createHash}=require('node:crypto');
const {isDeepStrictEqual}=require('node:util');
const root=path.resolve(__dirname,'..');
const indexFile=path.join(root,'updates','latest.json');
const downloadsFile=path.join(root,'updates','README.md');
const repo='iamKyun/Golden-Spatula-Buddy';
const releases='https://github.com/'+repo+'/releases';
const api='https://api.github.com/repos/'+repo+'/releases/';
const maxMetadata=512*1024;
const sha256=bytes=>'sha256:'+createHash('sha256').update(bytes).digest('hex');

function requireValid(condition,message){
  if(!condition)throw Error(message);
}
function version(tag){
  requireValid(typeof tag==='string'&&/^v(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/.test(tag),
    '正式版本号应为 vX.Y.Z');
  return tag.slice(1).split('.').map(Number);
}
function preventDowngrade(previous,next){
  const a=version(previous),b=version(next);
  const changed=a.findIndex((n,i)=>n!==b[i]);
  requireValid(changed<0||b[changed]>a[changed],'拒绝将更新清单回退到旧版本');
}

// Only canonical names and permanent URLs can enter the index or local file lookup.
function compact(data){
  requireValid(data?.draft===false&&data.prerelease===false,'仅接受已公开的正式版本');
  const {tag_name,html_url,body,assets}=data;
  version(tag_name);
  requireValid(html_url===releases+'/tag/'+tag_name,'发布页不属于本项目或版本不一致');
  requireValid(typeof body==='string'&&[...body].length<=16*1024&&
    !/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069\ud800-\udfff]/u.test(body)&&
    !/(?:release-assets|objects)\.githubusercontent\.com|[?&](?:sig|signature|jwt|token|access_token|x-amz-[\w-]+)=/i.test(body),
    '发布说明过长或包含不应写入的内容');
  requireValid(Array.isArray(assets)&&assets.length===4,'正式版本应包含安装包、便携包和两份校验文件');
  const stem='GoldenSpatulaBuddy-'+tag_name+'-Windows-x64';
  const rows=[];
  for(const suffix of ['-Setup.exe','.zip']){
    const file=stem+suffix;
    for(const name of [file,file+'.sha256']){
      const row=assets.find(a=>a?.name===name);
      const browser_download_url=releases+'/download/'+tag_name+'/'+name;
      requireValid(row?.state==='uploaded'&&row.browser_download_url===browser_download_url,
        '附件缺失、上传未完成或下载地址不符');
      const {size,digest}=row;
      requireValid(Number.isSafeInteger(size)&&size>=1&&size<=(name===file?128*1024*1024:1024),
        '发布附件大小不合法');
      requireValid(typeof digest==='string'&&/^sha256:[a-f0-9]{64}$/.test(digest),'缺少有效的 SHA-256 摘要');
      rows.push({name,size,state:'uploaded',browser_download_url,digest});
    }
  }
  return {draft:false,prerelease:false,tag_name,html_url,body,assets:rows};
}

function checkIndex(data){
  const expected=compact(data);
  requireValid(isDeepStrictEqual(data,expected),'清单应只包含规定的公开字段，并按安装包、便携包排序');
  return expected;
}
function localFile(name,size,dir){
  const file=path.join(dir,name);
  const stat=fs.lstatSync(file);
  requireValid(stat.isFile()&&stat.size===size,'本地发布文件类型或大小不符');
  return fs.readFileSync(file);
}
function buildIndex(data,dir,previous,read=localFile){
  const index=compact(data);
  requireValid(typeof data.url==='string'&&data.url.startsWith(api)&&/^[1-9]\d*$/.test(data.url.slice(api.length)),
    '需要本项目的 GitHub Release API 响应');
  const date=data.published_at;
  requireValid(typeof date==='string'&&/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/.test(date)&&
    Number.isFinite(Date.parse(date))&&new Date(date).toISOString()===date.slice(0,-1)+'.000Z',
    '缺少有效的正式发布时间');
  if(previous)preventDowngrade(previous.tag_name,index.tag_name);
  for(const asset of index.assets){
    const bytes=read(asset.name,asset.size,dir);
    requireValid(bytes.length===asset.size&&sha256(bytes)===asset.digest,'本地发布文件与 GitHub 记录不符');
    if(asset.name.endsWith('.sha256')){
      const line=bytes.toString('utf8').replace(/\r?\n$/,'');
      const pkg=index.assets.find(row=>row.name+'.sha256'===asset.name);
      requireValid(line.slice(0,64).toLowerCase()===pkg.digest.slice(7)&&
        (line.slice(64)==='  '+pkg.name||line.slice(64)===' *'+pkg.name),'校验文件中的包名或摘要不符');
    }
  }
  return index;
}
function readJson(file){
  const stat=fs.lstatSync(file);
  requireValid(stat.isFile()&&stat.size>0&&stat.size<=maxMetadata,'发布信息文件类型或大小不符');
  try{
    return JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(fs.readFileSync(file)));
  }catch{
    throw Error('发布信息应为有效的 UTF-8 JSON 文件');
  }
}
// Keep the first-install links and independent hashes on the project page.
// Never copy release Markdown or arbitrary release response fields into it.
function downloadPage(data){
  const {tag_name,html_url,assets}=checkIndex(data);
  const packages=[assets[0],assets[2]];
  const [setup,zip]=packages.map(a=>a.browser_download_url);
  const rows=[['GitHub 直连',''],['GH-Proxy','https://gh-proxy.com/'],['GHProxy.net','https://ghproxy.net/']]
    .map(([title,prefix])=>'| '+title+' | [下载安装包]('+prefix+setup+') | [下载便携包]('+prefix+zip+') |');
  return [
    '# 金铲铲搭子 '+tag_name+' · Windows x64','',
    '首次使用推荐安装版。想放在自己的文件夹里，就下载便携版并完整解压。','',
    '| 下载源 | 安装版 · '+(assets[0].size/1048576).toFixed(1)+' MiB | 便携版 · '+(assets[2].size/1048576).toFixed(1)+' MiB |',
    '| --- | --- | --- |',...rows,'',
    '优先使用 GitHub 直连。另两条线路由第三方提供，速度和可用性取决于网络。通过加速站下载后，请先核对文件，再打开安装包或解压。','',
    '## 核对文件','',
    '在下载目录打开 PowerShell，运行所下载文件对应的命令。对照下表检查 SHA-256，字母大小写不影响结果。摘要不同请删除文件，换条线路重新下载。','',
    '~~~powershell',...packages.map(a=>"Get-FileHash -Algorithm SHA256 -LiteralPath './"+a.name+"' | Select-Object -ExpandProperty Hash"),'~~~','',
    '| 文件 | SHA-256 |','| --- | --- |',
    ...packages.map((a,i)=>'| '+(i?'便携包':'安装包')+' | `'+a.digest.slice(7)+'` |'),'',
    '[查看本版更新说明]('+html_url+') · [查看最新正式版]('+releases+'/latest) · [返回使用说明](../README.md#快速上手)',''
  ].join('\n');
}
function verifyDownloads(data,text=fs.readFileSync(downloadsFile,'utf8')){
  requireValid(text.replace(/\r\n/g,'\n')===downloadPage(data),'下载链接或摘要与备用清单不一致');
}
function writeAtomic(file,text){
  const tmp=file+'.'+process.pid+'.tmp';
  fs.writeFileSync(tmp,text,{flag:'wx'});
  try{fs.renameSync(tmp,file);}
  finally{fs.rmSync(tmp,{force:true});}
}
function main(args){
  if(args.length===1&&args[0]==='--check'){
    const index=checkIndex(readJson(indexFile));
    verifyDownloads(index);
    console.log('更新清单和下载页校验通过 '+index.tag_name);
    return;
  }
  requireValid(args[0]==='--write'&&(args.length===2||args.length===3)&&args.slice(1).every(s=>s&&!s.startsWith('--')),
    '用法 node tools/release-index.cjs --check 或 --write <公开发行响应.json> [发行目录]');
  const previous=fs.existsSync(indexFile)?checkIndex(readJson(indexFile)):null;
  const index=buildIndex(readJson(args[1]),args[2]||path.join(root,'dist'),previous);
  const text=JSON.stringify(index,null,2)+'\n';
  fs.mkdirSync(path.dirname(indexFile),{recursive:true});
  const page=downloadPage(index);
  writeAtomic(downloadsFile,page);
  writeAtomic(indexFile,text);
  console.log('已核对四份发布附件并生成更新清单和下载页 '+index.tag_name);
}
if(require.main===module){
  try{main(process.argv.slice(2));}
  catch(error){console.error(error.code?'无法读写发布文件，请检查文件和目录':error.message);process.exitCode=1;}
}
module.exports={buildIndex,checkIndex,preventDowngrade,downloadPage,verifyDownloads};
