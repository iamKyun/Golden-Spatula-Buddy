'use strict';
// Exercise Windows theme-change events without touching the actual system
// setting or using a WebView profile from an existing installation.
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const source=fs.readFileSync(require.resolve('../ui/appearance.js'),'utf8');
function boot(saved,blocked=false){
  const messages=[],dataset={},inputs=['dark','light','system'].map(value=>({value,addEventListener(_,fn){this.select=fn;}}));
  const media={matches:false,addEventListener(_,fn){this.notify=fn;}};
  let ready;
  vm.runInNewContext(source,{
    window:{matchMedia(query){assert.equal(query,'(prefers-color-scheme: dark)');return media;}},
    document:{
      documentElement:{dataset},addEventListener(name,fn){assert.equal(name,'DOMContentLoaded');ready=fn;},
      getElementById(id){assert.equal(id,'appearanceModes');return {querySelectorAll:()=>inputs};}
    },
    localStorage:{
      getItem(key){assert.equal(key,'appearance');if(blocked)throw Error();return saved;},
      setItem(key,value){assert.equal(key,'appearance');if(blocked)throw Error();saved=value;}
    },
    toast(message){messages.push(message);}
  });
  const firstPaint={...dataset};
  ready();
  return {firstPaint,dataset,messages,get saved(){return saved;},choice:()=>inputs.find(i=>i.checked)?.value,
    choose(value){for(const i of inputs)i.checked=i.value===value;inputs.find(i=>i.checked).select();},
    windows(dark){media.matches=dark;media.notify();}};
}
const app=boot('obsolete');
assert.deepEqual(app.firstPaint,{appearance:'system',scheme:'light'});
assert.equal(app.choice(),'system');
app.windows(true);
assert.equal(app.dataset.scheme,'dark');
app.choose('light');
app.windows(false);app.windows(true);
assert.equal(app.dataset.scheme,'light');
assert.equal(app.saved,'light');
app.choose('dark');
app.windows(false);
assert.equal(app.dataset.scheme,'dark');
const reopened=boot(app.saved);
assert.deepEqual(reopened.firstPaint,{appearance:'dark',scheme:'dark'});
assert.equal(reopened.choice(),'dark');
reopened.choose('system');
assert.equal(reopened.dataset.scheme,'light');
reopened.windows(true);
assert.equal(reopened.dataset.scheme,'dark');
assert.equal(reopened.saved,'system');
const blocked=boot(null,true);
blocked.choose('dark');
assert.equal(blocked.dataset.scheme,'dark');
assert.equal(blocked.messages.length,1);
console.log('PASS • 系统外观变化、手动固定、重开恢复与存储不可用回退');
