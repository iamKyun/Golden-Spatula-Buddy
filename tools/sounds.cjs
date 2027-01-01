'use strict';
// Rebuild the synthetic cues with Node alone. The two recorded salute clips
// are separate assets and must not be overwritten. Times are in milliseconds.
// Each strike has a brief contact sound and a set of independently damped modes.
const fs=require('node:fs');
const path=require('node:path');
const rate=32000, samples=ms=>Math.round(ms*rate/1000);
const destination=path.join(__dirname,'..','src-tauri','sounds');
const tau=2*Math.PI;
const wood=[[1,1,1],[1.56,.31,.52],[2.65,.21,.34],[4.07,.08,.28]];
const glass=[[1,1,1],[2.19,.18,.57],[3.32,.11,.44],[4.48,.06,.36]];
const brass=[[1,.82,.86],[1.49,.33,.7],[2.02,.35,1],[3.11,.16,.37],[4.23,.09,.4]];

function strike(at,pitch,decay,gain,modes=wood,bend=.045){
  return [samples(at),t=>{
    const touch=1-Math.exp(-t/1.35);
    const phase=tau*pitch/1000*(t+8*bend*(1-Math.exp(-t/8)));
    let wave=0;
    for(const [ratio,amplitude,life] of modes){
      wave+=amplitude*Math.sin(ratio*phase)*Math.exp(-t/(life*decay));
    }
    return gain*touch*wave;
  }];
}

// Band-limited friction for sliding cards and the little metal catch.
// Use a local seed so changing one effect cannot change another.
function brush(at,duration,gain,low,high,attack=.4){
  const pole=hz=>1-Math.exp(-tau*hz/rate);
  const a=pole(low),b=pole(high);
  let seed=0x5ca1ab1e+samples(at+duration),slow=0,fast=0,soft=0;
  return [samples(at),t=>{
    const x=t/duration;
    if(x>=1)return 0;
    seed=(Math.imul(seed,1664525)+1013904223)>>>0;
    const value=seed/2147483648-1;
    slow+=a*(value-slow);
    fast+=b*(value-fast);
    soft+=b*(fast-slow-soft);
    const env=Math.sin(Math.PI/2*(x<attack?x/attack:(1-x)/(1-attack)));
    return gain*soft*env*env;
  }];
}

// Duration, loudest 60 ms RMS (dBFS), then layers. The frequent UI cues
// stay below the less frequent in-match cues, even on quiet speakers.
const effects={
  tap:[75,-29,
    strike(0,535,10,1,wood,.33),brush(0,12,.47,650,3300,.1)],
  switch:[153,-29,
    brush(0,117,.61,380,2110),strike(21,556,19,.35,glass,-.48),strike(63,741,15,.21,glass,-.16)],
  main:[251,-26,
    strike(0,493.88,29,1,wood),strike(72,739.99,38,.88,glass,-.09),brush(32,61,.19,620,2500)],
  star:[332,-27,
    strike(0,987.77,44,1,glass,0),strike(72,1479.98,53,.71,glass,0),strike(116,1975.53,35,.23,glass,0)],
  lock:[210,-25,
    brush(0,20,.62,1500,5400,.08),strike(0,1050,11,.4,brass),
    strike(67,314,22,1),strike(68,645,16,.47,brass),brush(65,30,.8,410,3300,.1)],
  release:[199,-27,
    strike(0,375,18,.84),brush(13,79,.62,740,3800),strike(58,865,22,.55,brass,-.3)],
  // The wooden grip hits first, then the blade bounces twice. A soft sigh
  // trails the last contact, leaving room for the character's eyes to shut.
  nap:[955,-26,
    brush(0,119,.5,180,1670,.63),strike(110,279,20,.82,wood,.14),
    strike(114,873,42,.49,brass,.012),brush(108,24,.6,415,3080,.12),
    strike(252,859,31,.38,brass,.01),strike(253,310,13,.4),
    strike(331,862,22,.23,brass,.01),strike(332,301,10,.23),
    brush(360,580,.65,160,1030,.23),brush(388,477,.13,620,2450,.24)],
  // A short intake of breath, then the knight catches the handle.
  wake:[961,-26,
    brush(0,167,.7,230,1740,.69),strike(50,554,47,.48,wood,-.65),
    brush(585,162,.43,190,1260,.65),strike(744,347,22,.73,wood,.08),
    brush(746,26,.76,730,3250,.15),strike(753,1090,36,.57,brass,.01)],
  buy:[312,-23,
    strike(0,1046.5,50,.84,brass,0),brush(0,16,.4,900,5700,.09),
    strike(76,1318.51,39,.63,brass,0),strike(130,1046.5,19,.24,brass,0)],
  deploy:[255,-23,
    brush(0,117,.62,355,2460,.61),strike(15,349.23,24,.51,wood,-.14),
    strike(96,523.25,28,1),strike(97,261.63,23,.71),brush(95,21,.58,615,2800,.12)],
  restore:[284,-23,
    strike(0,784,28,.76,glass),brush(33,111,.5,440,2340,.25),
    strike(100,523.25,33,1),strike(125,261.63,24,.48)],
  equip:[295,-24,
    brush(0,56,.48,1230,5100,.22),strike(12,265,14,.69),strike(38,740,47,.87,brass,.012),
    strike(63,1480,26,.17,glass)],
  position:[241,-24,
    strike(0,490,15,.75,wood,.19),strike(93,490,22,1,wood,.16),brush(91,16,.35,540,3300,.09)],
  hold:[355,-21,
    strike(0,392,32,.81,wood,.02),strike(124,261.63,41,1,wood,.02),
    strike(124,523.25,31,.31,glass,.01),brush(123,27,.31,350,1940,.06)],
  level:[452,-23,
    strike(0,440,39,.8,glass,0),strike(86,659.26,43,.86,glass,0),
    strike(172,880,58,.81,glass,0),strike(174,440,43,.4,wood,0)],
  roll:[282,-25,
    ...[0,64,123].flatMap((at,i)=>[brush(at,78,.75,490,2670,.52),
      strike(at+39,550+i*62,14,.45,wood,.26)])]
};

function render([duration,db,...layers]){
  const n=samples(duration),signal=new Float64Array(n);
  for(const [start,voice] of layers){
    for(let i=start;i<n;i++)signal[i]+=voice((i-start)*1000/rate);
  }
  let peak=0,loudest=0,sum=0;
  const span=samples(60);
  for(let i=0;i<n;i++){
    const edge=Math.min(1,(n-i-1)/samples(16));
    signal[i]*=.5-.5*Math.cos(Math.PI*edge);
    peak=Math.max(peak,Math.abs(signal[i]));
    sum+=signal[i]**2-(i<span?0:signal[i-span]**2);
    loudest=Math.max(loudest,sum);
  }
  const gain=Math.min(.58/peak,10**(db/20)/Math.sqrt(loudest/span));
  const wav=Buffer.alloc(44+2*n);
  wav.write('RIFF',0);wav.writeUInt32LE(wav.length-8,4);
  wav.write('WAVEfmt ',8);wav.writeUInt32LE(16,16);
  wav.writeUInt16LE(1,20);wav.writeUInt16LE(1,22);
  wav.writeUInt32LE(rate,24);wav.writeUInt32LE(rate*2,28);
  wav.writeUInt16LE(2,32);wav.writeUInt16LE(16,34);
  wav.write('data',36);wav.writeUInt32LE(n*2,40);
  for(let i=0;i<n;i++)wav.writeInt16LE(Math.round(32767*gain*signal[i]),44+2*i);
  return wav;
}

if(require.main===module){
  fs.mkdirSync(destination,{recursive:true});
  for(const [name,params] of Object.entries(effects)){
    const file=path.join(destination,name+'.wav'),wav=render(params);
    if(!fs.existsSync(file)||!wav.equals(fs.readFileSync(file)))fs.writeFileSync(file,wav);
  }
  console.log('已生成 '+Object.keys(effects).length+' 个本地短音效。');
}
