'use strict';

// Read-only. Commit messages identify candidates. Only review of the shipped
// changes and the live GitHub issue can establish whether it is resolved.
const {execFileSync}=require('node:child_process');
const path=require('node:path');
const root=path.resolve(__dirname,'..');
const tag=/^v\d+\.\d+\.\d+$/;
function refs(message){
  const result=new Set();
  // Do not treat owner/repo#7, URLs to another project, or CSS colors as local issues.
  const ref=/(?:^|[\s(（,，、;；:：])(?:(?:refs?|fix(?:e[sd])?|close[sd]?|resolve[sd]?|issue|关联|修复|解决|参考|撤销)[ \t]*[:：]?[ \t]*)?#([1-9]\d*)(?![a-z0-9_])/gi;
  for(const match of message.matchAll(ref)){
    const id=Number(match[1]);
    if(Number.isSafeInteger(id))result.add(id);
  }
  return [...result];
}
function collect(log){
  const byIssue=new Map();
  const fields=log.split('\0');
  if(fields.pop()!==''||fields.length%2)throw Error('提交日志不完整');
  for(let i=0;i<fields.length;i+=2){
    const hash=fields[i],message=fields[i+1];
    for(const id of refs(message)){
      if(!byIssue.has(id))byIssue.set(id,[]);
      byIssue.get(id).push({hash,title:message.split(/\r?\n/,1)[0]});
    }
  }
  return [...byIssue].sort(([a],[b])=>a-b);
}
function scan(previous,target,cwd=root){
  if(!tag.test(previous)||!(target==='HEAD'||tag.test(target)||/^[a-f0-9]{7,40}$/i.test(target))){
    throw Error('用法 node tools/release-issues.cjs <上次正式标签> <HEAD、发布提交或正式标签>');
  }
  const git=(...args)=>execFileSync('git',args,{cwd,encoding:'utf8',maxBuffer:32*1024*1024,windowsHide:true});
  const commit=rev=>git('rev-parse','--verify',(tag.test(rev)?'refs/tags/'+rev:rev)+'^{commit}').trim();
  const from=commit(previous),to=commit(target);
  if(git('rev-parse','--is-shallow-repository').trim()==='true')throw Error('提交历史不完整，请先获取完整历史和正式标签');
  if(git('merge-base',from,to).trim()!==from)throw Error('上次正式标签不在发布提交的历史中，请核对范围');
  const log=git('log','-z','--reverse','--format=%H%x00%B',from+'..'+to);
  return {from,to,issues:collect(log)};
}
if(require.main===module){
  try{
    const {from,to,issues}=scan(...process.argv.slice(2,4));
    console.log(from+'..'+to);
    if(!issues.length)console.log('未找到本仓库的 Issue 引用');
    for(const [id,commits] of issues){
      console.log('#'+id+'  https://github.com/iamKyun/Golden-Spatula-Buddy/issues/'+id);
      for(const {hash,title} of commits)console.log('  '+hash.slice(0,12)+'  '+title);
    }
    console.log('请用 GitHub 插件核对提交、撤销和未解决的反馈。此命令不会修改 Issue。');
  }catch(err){
    console.error(err.message);
    process.exitCode=1;
  }
}
module.exports={refs,collect,scan};
