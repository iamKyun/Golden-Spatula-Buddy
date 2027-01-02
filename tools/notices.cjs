'use strict';
// Run after cargo build. Only the package names, public links and license texts
// are included. Never serialize the metadata object or its local file paths.
const fs = require('node:fs');
const path = require('node:path');
const {execFileSync} = require('node:child_process');
const root = path.resolve(__dirname, '..');
const output = process.argv[2];
if (!output) throw Error('Pass the output file path');
const metadata = JSON.parse(execFileSync('cargo', [
  'metadata','--format-version','1','--locked','--offline',
  '--manifest-path','src-tauri/Cargo.toml','--filter-platform','x86_64-pc-windows-msvc'
], {cwd:root, maxBuffer:32*1024*1024, encoding:'utf8'}));
const deps = metadata.packages.filter(p=>p.source);
const texts = new Map();
const index = [];
const add = filename => {
  const content = fs.readFileSync(filename,'utf8').replace(/\r\n/g,'\n').trim();
  if (!content || content.includes('\0')) throw Error('Invalid notice: '+path.basename(filename));
  if (!texts.has(content)) texts.set(content, texts.size+1);
  return texts.get(content);
};
function sibling(name, filename) {
  const pkg=deps.find(p=>p.name===name);
  if (!pkg) throw Error('Check the notices for '+name);
  return path.join(path.dirname(pkg.manifest_path),filename);
}
function notice(name) {
  return path.join(__dirname,'licenses',name);
}
// Some crates refer to the workspace root or to a standard license, with no
// local license file in their published crate. Reuse the matching text.
function fallback(p) {
  if (p.name.startsWith('webview2-com') && p.license==='MIT') return [notice('webview2-rs-MIT.txt')];
  if (p.name.startsWith('rig-') && p.license==='MIT') return [sibling('rig-core','LICENSE')];
  if (p.name==='alloc-stdlib' && p.license==='BSD-3-Clause') return [sibling('alloc-no-stdlib','LICENSE')];
  if (p.name==='clipboard-win' && p.license==='BSL-1.0') return [sibling('error-code','LICENSE')];
  if (p.name==='selectors' && p.license==='MPL-2.0') return [sibling('cssparser','LICENSE')];
  throw Error('Missing license text for '+p.name+' '+p.version);
}
for (const p of deps) {
  const dir=path.dirname(p.manifest_path);
  const files=fs.readdirSync(dir,{withFileTypes:true})
    .filter(e=>e.isFile() && /^(licen[cs]e|notice|copying|copyright|unlicense)/i.test(e.name))
    .map(e=>path.join(dir,e.name)).sort();
  const refs=(files.length?files:fallback(p)).map(add);
  index.push(p.name+' '+p.version+' | '+p.license+' | '+refs.join(', ')+
    '\n  https://crates.io/crates/'+p.name+'/'+p.version);
}
index.push('Microsoft WebView2 SDK | '+['WebView2-LICENSE.txt','WebView2-NOTICE.txt'].map(n=>add(notice(n))).join(', '));
for (const [name,text,url] of [
  ['Resource Han Rounded CN Medium 0.990','ResourceHanRounded-LICENSE.txt','https://github.com/CyanoHao/Resource-Han-Rounded/releases/tag/v0.990'],
  ['Source Han Sans CN Heavy and Variable 2.005','SourceHanSans-LICENSE.txt','https://github.com/adobe-fonts/source-han-sans/releases/tag/2.005R']
]) index.push(name+' | OFL-1.1 | '+add(path.join(root,'ui','fonts',text))+'\n  '+url);
const header = [
  'Golden Spatula Buddy — third-party notices',
  'Bundled fonts and Rust dependencies for x86_64-pc-windows-msvc (including build tools).',
  'Each number refers to a license or notice reproduced below.',
  'Unmodified crate sources, including MPL-2.0 components, are available at the versioned links.',
  'For the appearance model see models/说明.txt and models/LICENSE-Apache-2.0.txt.',
  'The built-in vision models, ONNX Runtime, licenses, source code and editable',
  'weights ship in models/builtin. See README.md and source.zip in that directory.',
  ''
];
const sections=Array.from(texts,([text,n])=>'\n----- '+n+' -----\n\n'+text+'\n');
fs.writeFileSync(output,[...header,...index,...sections].join('\n'),'utf8');
console.log('Third-party notices: '+deps.length+' crates, '+texts.size+' texts.');
