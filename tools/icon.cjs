const fs=require('node:fs');
const sharp=require('../.work/node_modules/sharp');
const corgi=fs.readFileSync('ui/mark.png');
(async()=>{
  const sizes=[16,20,24,32,40,48,64,96,128,256];
  const head=Buffer.alloc(6+16*sizes.length),bufs=[];
  let off=head.length;
  head.writeUInt16LE(1,2);head.writeUInt16LE(sizes.length,4);
  for(let i=0;i<sizes.length;i++){
    const n=sizes[i],p=6+i*16;
    const b=await sharp(corgi).resize(n,n).ensureAlpha().png({compressionLevel:9}).toBuffer();
    head[p]=head[p+1]=n%256;
    head.writeUInt16LE(1,p+4);head.writeUInt16LE(32,p+6);
    head.writeUInt32LE(b.length,p+8);head.writeUInt32LE(off,p+12);off+=b.length;
    bufs.push(b);
    if(n===256)fs.writeFileSync('src-tauri/icons/icon.png',b);
  }
  for(const dest of ['ui/mark.ico','src-tauri/icons/icon.ico'])fs.writeFileSync(dest,Buffer.concat([head,...bufs]));
})();
