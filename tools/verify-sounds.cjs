'use strict';
// Tauri embeds these recordings in the application. Check the actual binary,
// so a stale Cargo build cannot package yesterday's sounds or omit new lines.
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const root=path.resolve(__dirname,'../src-tauri/sounds');
function verify(binary){
  const effects=fs.readdirSync(root).filter(name=>name.endsWith('.wav'));
  const voices=path.join(root,'voice');
  const speech=fs.existsSync(voices)?fs.readdirSync(voices).filter(name=>name.endsWith('.wav')):[];
  for(const name of [...effects,...speech.map(file=>'voice/'+file)]){
    const bytes=fs.readFileSync(path.join(root,name));
    assert.ok(bytes.length>44&&binary.includes(bytes),'Missing or outdated embedded audio: '+name);
  }
  return {effects:effects.length,voices:speech.length};
}
if(require.main===module){
  const count=verify(fs.readFileSync(process.argv[2]));
  console.log('PASS • Embedded audio matches '+count.effects+' sound assets and '+count.voices+' in-game voice clips');
}
module.exports=verify;
