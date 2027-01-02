'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const read=name=>fs.readFileSync(path.join(__dirname,'../ui',name),'utf8');
const markup=read('index.html'),settings=read('settings.js'),app=read('app.js');
assert.doesNotMatch(markup+settings+app,/syncVision|visionUpdate|visionProgress/);
assert.match(markup,/内置识别模型/);
assert.match(app,/case 'visionStatus':Settings\.vision\(data\)/);
const nodes=new Map();
const element=()=>({
  hidden:false,open:false,dataset:{},children:[],textContent:'',
  replaceChildren(){this.children=[];},
  append(...children){this.children.push(...children);},
  querySelector(name){assert.equal(name,'summary');return $('summary');}
});
function $(key){
  if(!nodes.has(key))nodes.set(key,element());
  return nodes.get(key);
}
const context={$,document:{createElement:element},db:null};
const {vision}=vm.runInNewContext(settings+'\nSettings',context);
const status=$('#visionStatus'),features=$('#visionFeatures'),coverage=$('#visionCoverage');
const names=$('#visionNames'),withdrawn=$('#visionWithdrawn');
function ready(identityIds,withdrawnIds){
  vision({set:19,phase:'ready',detail:'已内置 · 随应用更新',identityIds,withdrawnIds});
}
ready();
assert.equal(status.textContent,'');
context.db={set:19,heroes:[
  {id:'2',price:4,name:'乙'},{id:'1',price:1,name:'甲'},{id:'3',price:1,name:'丙'}
]};
ready(['1','2'],['3']);
assert.match(status.textContent,/随应用更新/);
assert.equal(features.hidden,false);
for(const text of ['棋子定位','商店卡名','中文补读','已选强化图标'])assert.ok(features.textContent.includes(text));
assert.equal(coverage.hidden,false);
assert.match($('summary').textContent,/2 \/ 3/);
assert.deepEqual(names.children.map(el=>el.textContent),['1 费','甲','4 费','乙']);
assert.match(withdrawn.textContent,/丙/);
assert.equal($('#visionFallback').hidden,false);
coverage.open=true;
vision({set:18,phase:'error',detail:'过期赛季'});
assert.equal(coverage.open,true);
assert.match(status.textContent,/随应用更新/);
ready(['1','2','3'],['1']);
assert.equal(withdrawn.hidden,true);
assert.equal($('#visionFallback').hidden,true);
for(const identityIds of [undefined,[],['1','1'],['1','missing']]){
  ready(identityIds);
  assert.equal(coverage.hidden,true);
  assert.equal(coverage.open,false);
  assert.equal(names.children.length,0);
}
const partial={
  set:19,phase:'partial',detail:'已选强化图标因名单变化暂停',
  features:['ocr','identity','board','names'],identityIds:['1','2'],withdrawnIds:['3']
};
vision(partial);
assert.equal($('#visionRow').dataset.phase,'partial');
assert.equal(status.textContent,'S19 · '+partial.detail);
assert.equal(features.textContent,'棋子定位 · 商店卡名 · 中文补读');
assert.ok(!features.hidden&&!coverage.hidden&&!withdrawn.hidden);
assert.match($('#visionFallback').textContent,/商店卡名/);
coverage.open=true;
vision({...partial,set:20,features:['augments'],detail:'旧消息'});
assert.equal(status.textContent,'S19 · '+partial.detail);
assert.equal(coverage.open,true);
vision({...partial,features:['identity']});
assert.ok(features.hidden&&!coverage.hidden&&coverage.open);
assert.doesNotMatch($('#visionFallback').textContent,/商店卡名/);
vision({...partial,features:['augments','board','board','other',null]});
assert.equal(features.textContent,'棋子定位 · 已选强化图标');
assert.ok(coverage.hidden&&!coverage.open&&withdrawn.hidden);
assert.equal(names.children.length,0);
assert.equal(withdrawn.textContent,'');
for(const invalid of [undefined,null,[],{},'identity',['unknown',42,false]]){
  ready(['1','2'],['3']);
  vision({...partial,features:invalid});
  assert.ok(features.hidden&&coverage.hidden&&withdrawn.hidden);
  assert.equal(features.textContent+withdrawn.textContent,'');
}
vision({...partial,phase:'ready',features:['names','ocr']});
assert.equal(features.textContent,'商店卡名 · 中文补读');
assert.ok(coverage.hidden&&withdrawn.hidden);
vision({...partial,phase:'ready',features:['board','names','ocr','augments','identity']});
assert.equal(features.textContent,'棋子定位 · 商店卡名 · 中文补读 · 已选强化图标');
assert.ok(!coverage.hidden&&!withdrawn.hidden);
for(const phase of ['checking','incompatible','error']){
  ready(['1','2'],['3']);
  vision({...partial,phase,detail:'提示'});
  assert.equal(status.textContent,'S19 · 提示');
  assert.ok(coverage.hidden&&features.hidden&&withdrawn.hidden);
  assert.equal(features.textContent+withdrawn.textContent,'');
  assert.equal(names.children.length,0);
}
console.log('PASS • 内置模型逐项展示、部分停用、按费用展示、赛季切换和文件损坏提示');
