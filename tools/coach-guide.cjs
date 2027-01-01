'use strict';
// Refresh only the illustrations in the README diagram. The layout and
// accessible text remain hand-editable, and GitHub needs no external images.
const fs=require('node:fs');
const path=require('node:path');
const {createHash}=require('node:crypto');
const sharp=require('../.work/node_modules/sharp');
const root=path.resolve(__dirname,'..');
const guide=path.join(root,'docs/assets/coach-guide-corgi.svg');
const art=name=>fs.readFileSync(path.join(root,'src-tauri/assets/overlay',name+'.png'));
const image=(id,size,png)=>'      <image id="'+id+'" width="'+size+'" height="'+size+
  '" href="data:image/png;base64,'+png.toString('base64')+'"/>';
async function refresh(){
  const sheet=art('actions');
  const {width,height}=await sharp(sheet).metadata();
  if(width!==384||height!==384)throw Error('Expected 4 × 4 action sprites at 96 px each');
  const digest=createHash('sha256').update(sheet).digest('hex');
  const lines=['    <g id="hud-art" data-sheet-sha256="'+digest+'">',image('corgi',58,art('corgi'))];
  // Reading order matches overlay/glyphs.rs. Embed only the four cells used.
  for(const [name,slot] of [['up',0],['down',1],['back',2],['buy',6]]){
    const tile=await sharp(sheet)
      .extract({left:slot%4*96,top:Math.floor(slot/4)*96,width:96,height:96})
      .resize(48,48).png({compressionLevel:9}).toBuffer();
    lines.push(image(name,24,tile));
  }
  lines.push('    </g>');
  const svg=fs.readFileSync(guide,'utf8').replace(/\r\n/g,'\n');
  const section=/    <g id="hud-art"[^>]*>[\s\S]*?<\/g>/;
  if(!section.test(svg))throw Error('Guide is missing its hud-art group');
  fs.writeFileSync(guide,svg.replace(section,()=>lines.join('\n')));
}
refresh().catch(error=>{console.error(error);process.exitCode=1;});
