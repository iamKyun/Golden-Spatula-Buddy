'use strict';
const assert=require('node:assert/strict');
const {refs,collect,scan}=require('../tools/release-issues.cjs');

assert.deepEqual(refs('限制同步时间\n\n关联 #1。后台补图标时恢复同步。'),[1]);
assert.deepEqual(refs('fix ref#1\n\nRefs #3, #9，#1\n修复 #17'),[1,3,9,17]);
assert.deepEqual(refs('修复：#14\nRefs: #18\n撤销 #19'),[14,18,19]);
assert.deepEqual(refs('owner/repo#1 https://example.org/#2 #1550ab #0 #012'),[]);
assert.deepEqual(refs('Refs #99999999999999999999999999'),[]);
const log=['abc','规范数据加载\n\n关联 #11。','def','更新提示\n\nRefs #2\nRefs #11','ghi','调整图标',''].join('\0');
assert.deepEqual(collect(log),[
  [2,[{hash:'def',title:'更新提示'}]],
  [11,[{hash:'abc',title:'规范数据加载'},{hash:'def',title:'更新提示'}]]
]);
assert.deepEqual(collect(''),[]);
assert.throws(()=>collect('abc\0缺失分隔符'),/不完整/);
for(const [previous,next] of [['main','HEAD'],['v1.0.0-beta','HEAD'],['v1.0.0','--all'],['v1.0.0','HEAD~1']]){
  assert.throws(()=>scan(previous,next),/用法/);
}
console.log('发布范围与 Issue 引用检查通过');
