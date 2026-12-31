'use strict';
const assert=require('node:assert/strict');
const {render}=require('../ui/release-notes');

const notes=[
  '## 自定义阵容',
  '',
  '新版会保留 **已有阵容**，也会保留空列表。',
  '换目录前先备份。',
  '',
  '- 复制 `profile/rosters.json`。',
  '* [迁移步骤](https://example.org/guide#copy)',
  '+ ![数据图](https://example.org/test.png)',
  '1. 退出旧版',
  '2. __备份__后复制',
  '',
  '### 更新方式 ###',
  '按说明重新启动。'
].join('\r\n');
assert.equal(render(notes),
  '<h2>自定义阵容</h2><p>新版会保留 <strong>已有阵容</strong>，也会保留空列表。<br>换目录前先备份。</p>'+
  '<ul><li>复制 <code>profile/rosters.json</code>。</li><li>迁移步骤</li><li>数据图</li></ul>'+
  '<ol><li>退出旧版</li><li><strong>备份</strong>后复制</li></ol>'+
  '<h3>更新方式</h3><p>按说明重新启动。</p>');
assert.equal(render('> 提示\n> 下一行\n>\n> - **不覆盖**\n---\n\n内容'),
  '<blockquote><p>提示<br>下一行</p><ul><li><strong>不覆盖</strong></li></ul></blockquote><hr><p>内容</p>');
assert.equal(render('* 一项\n* * *\n1) 另一项\n___'),'<ul><li>一项</li></ul><hr><ol><li>另一项</li></ol><hr>');
assert.equal(render('A | B\n:--- | ---:\n**x** | `Y`\n<图> | 一\\|二\n\n结束'),
  '<table><thead><tr><th>A</th><th>B</th></tr></thead><tbody>'+
  '<tr><td><strong>x</strong></td><td><code>Y</code></td></tr>'+
  '<tr><td>&lt;图&gt;</td><td>一|二</td></tr></tbody></table><p>结束</p>');
assert.equal(render('| 只有 | 分隔符 |'),'<p>| 只有 | 分隔符 |</p>');
assert.equal(render('```html\n  <div>**原样**</div>\n\n```\n# 完成'),
  '<pre><code>  &lt;div&gt;**原样**&lt;/div&gt;\n</code></pre><h1>完成</h1>');
assert.equal(render('~~~~\n~~~\n未闭合'),'<pre><code>~~~\n未闭合</code></pre>');
assert.equal(render('**粗体 `**`** 与 ``含 ` 号``'),'<p><strong>粗体 <code>**</code></strong> 与 <code>含 ` 号</code></p>');
assert.equal(render('`未闭合 **加粗和 [链接]('),'<p>`未闭合 **加粗和 [链接](</p>');
assert.equal(render('转义 \\*\\*文字\\*\\* 和 C:\\test\\notes'),'<p>转义 **文字** 和 C:\\test\\notes</p>');
assert.equal(render('中文\r换行\t🪙\u202E\u2066\0'),'<p>中文<br>换行\t🪙</p>');
assert.equal(render('## 标题\u2028- 内容\u2029换行'),'<h2>标题</h2><ul><li>内容</li></ul><p>换行</p>');
for(const invalid of [null,undefined,{},true,0,'','\n  \n'])assert.equal(render(invalid),'');

// Input is untrusted, including code, labels, destinations and raw HTML.
assert.equal(render('## <img src=x onerror="test()"> & \' "'),
  '<h2>&lt;img src=x onerror=&quot;test()&quot;&gt; &amp; &#39; &quot;</h2>');
assert.equal(render('[**安全**](javascript:alert(1)) [![替代](data:text/plain,x)](file:///test)'),
  '<p><strong>安全</strong> 替代</p>');
assert.equal(render('[显示][id]\n[id]: https://example.org/'),'<p>显示</p>');
assert.equal(render('[提醒]: 不自动安装'),'<p>[提醒]: 不自动安装</p>');
assert.equal(render('`</code><iframe>`\n```\\"><img>\n<script>&lt;\n```'),
  '<p><code>&lt;/code&gt;&lt;iframe&gt;</code></p><pre><code>&lt;script&gt;&amp;lt;</code></pre>');
assert.equal(render('<a href="https://example.org/">文字</a>'),
  '<p>&lt;a href=&quot;https://example.org/&quot;&gt;文字&lt;/a&gt;</p>');
const tags=/<\/?(?:h[1-6]|p|br|strong|code|ul|ol|li|pre|blockquote|hr|table|thead|tbody|tr|th|td)>/g;
for(const input of [
  notes,'[[[[[<svg>](x)](x)](x)](x)](x)','![坏图](javascript:fail(<img>))',
  '# <svg onload=alert(1)>\n~~~/><script>\n</code>\n~~~',
  'a|b\n---|---\n</tr>|<script>alert(1)</script>',
  '['.repeat(16000)+'<img>','[a]('.repeat(4000)+'<b>', '*_`'.repeat(5000)+'<html>',
  '<long>'.repeat(15000)
]){
  const html=render(input);
  assert.doesNotMatch(html.replace(tags,''),/[<>"']/);
  assert.ok(html.length<input.length*12+1000);
}
