'use strict';
// Dev-only test data. Render two Windows client layouts at native game resolution.
// Only crops from existing public fixtures are used, never bundled with the app.
const fs=require('fs'),path=require('path');
const sharp=require('../.work/node_modules/sharp');
const dir=path.resolve(__dirname,'../.work');
const root=path.join(dir,'research/jinchan-tft-assistant/tests/images');
async function run(){
  for(const n of ['board_ingame','reward_balls','bench_forge','augment_choose']){
    await sharp(path.join(root,n+'.png')).resize(2560,1440).toFile(path.join(dir,'full-'+n+'.png'));
  }
  let frame=sharp(path.join(dir,'full-board_ingame.png'));
  let crop=(left,top,width,height)=>frame.clone().extract({left,top,width,height}).png().toBuffer();
  const art=await Promise.all([[994,791,111,128],[1286,542,118,135],[628,919,136,137],[1218,632,118,128]].map(a=>crop(...a)));
  for(let j=0;j<3;j++){
    const layers=[],bars=[[980,465],[1330,680],[651,944]];
    let text=(x,y,str,size)=>'<text x="'+x+'" y="'+y+'" fill="white" font-family="Microsoft YaHei UI" font-weight="bold" font-size="'+size+'">'+str+'</text>';
    let rect=(x,y,w,h,c)=>'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" fill="'+c+'"/>';
    let body=rect(0,0,2560,1440,'#1d3651')+rect(0,0,2560,149,'#111629')+rect(440,1130,1780,310,'#091321');
    body+=text(876,99,'4-2',32)+text(1530,97,'19',32)+text(526,1184,'7级',30)+text(661,1184,'24/48',27)+text(1353,1188,j===2?'48':'52',32);
    body+=text(305,263,'五杀乐队',34)+text(305,305,'5/7',32)+text(305,403,'摇滚恶魔',34)+text(305,443,'3/4',31)+text(305,557,'法师',34)+text(305,598,'2/4',32);
    ['约里克','凯尔','卡尔萨斯','安妮','布隆'].forEach((s,i)=>{if(j!==2||i!==1)body+=text(755+i*271,1412,s,31)});
    ['98','86','73','65','51','47','20','11'].forEach((s,i)=>{if(i!==2)body+=text(2210,176+i*105,'玩家',24);body+=text(i===2?2260:2345,217+i*105,s,i===2?43:25)});
    if(j===2)bars.push([812,942]);
    bars.forEach(([x,y],i)=>{
      body+=rect(x-64,y-6,111,24,'#11131d')+rect(x-42,y,84,6,'#83d677')+rect(x-56,y-1,7,14,'#e09643');
      // A duplicate of an existing portrait would resemble a displaced unit.
      layers.push({input:art[j===1?(i+1)%3:i],left:x-58,top:y+15});
    });
    const image=Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="2560" height="1440">'+body+'</svg>');
    const item=await sharp(path.join(dir,'sync-test/img/19-i1003.png')).resize(82,82).png().toBuffer();
    layers.push({input:item,left:34,top:162});
    await sharp(image).composite(layers).png().toFile(path.join(dir,'full-sim'+(j?j+1:'')+'.png'));
    if(j===0){
      const rail=rect(264,175,272,500,'#1d3651')+text(305,263,'德玛西亚',34)+text(305,305,'3/5',32)+
        text(305,403,'神盾使',34)+text(305,443,'2/4',31)+text(305,557,'约德尔人',34)+text(305,598,'2/4',32);
      const foreign=Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="2560" height="1440">'+rail+'</svg>');
      await sharp(image).composite([...layers,{input:foreign}]).png().toFile(path.join(dir,'full-s16.png'));
      const cards=['飞升','便携锻炉','冲进舞池'].map((name,i)=>{
        const center=Math.round((.277+.223*i)*2560);
        return rect(center-228,352,456,617,'#151f2e')+text(center-name.length*18,655,name,36);
      }).join('');
      const overlay=Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="2560" height="1440">'+cards+'</svg>');
      await sharp(image).composite([...layers,{input:overlay,left:0,top:0}]).png().toFile(path.join(dir,'full-cards.png'));
    }
  }
}
run().catch(e=>{console.error(e);process.exitCode=1;});
