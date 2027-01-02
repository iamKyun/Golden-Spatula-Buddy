'use strict';
// S19. The guide contains a temporary board and a different set of finishers.
// Select the route by IDs, then solve the next move from verified live positions.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const S=typeof module==='object'?require('./synergy'):root.Synergy;
  const Rules=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const finish=['5564','5567','5553','3557','3559','4559','5559','2556'];
  const setup=['1550','2550','2555','3552','4561','1562','2558','3554','2553'];
  const sea=['1562','1550','2550','2564','1560','2551'];
  const start=['1562','1550','2550','1563','2555','3552'];
  const names=['崔斯特','泽丽','蒙多医生','加里奥','卡莎','蕾欧娜','努努和威朗普','贾克斯',
    '伊莉丝','安妮','俄洛伊','布隆','梅尔','芸阿娜','卢锡安','巴德','伊泽瑞尔','雷克顿','塔里克','艾希','吉格斯','史密奇'];
  const keys=[...finish,...setup,'2564','1560','2551','1563','7552'];
  const same=(a,b)=>a.length===b.length&&b.every(id=>a.includes(id));
  const core=c=>!!c?.imported&&same(c.heroes.map(u=>u.heroId),finish);
  const valid=(db,cards,ids,temp,active)=>db.set===19&&same(ids,finish)&&same(temp,setup)&&
    keys.every((id,i)=>cards[id]?.name===names[i])&&cards['7552'].unlock?.startsWith('9级起;激活9个及以上的非单人羁绊')&&
    cards['2551'].unlock?.includes('【海之歌】')&&active(db,setup).length>=9;
  const carries=['5564','5567'];
  const tanks=['5553','3557','4559','5559','2556','2564','1560','2555','3552','1550','2550'];
  const difference=(a,b)=>a.filter(id=>!b.includes(id));
  const short=card=>card.id==='5559'?'努努':card.name==='蒙多医生'?'蒙多':card.name;
  // Only the first pair is executable. Later steps are conditional on a fresh read.
  function sequence(r,target,stage){
    const {bench,level,cards,traits,stars}=r;
    let field=r.field.slice();
    const path=[];
    if(!r.safe)return path;
    while(path.length<level){
      const before=traits(field),open=field.length<level;
      const incoming=target.filter(id=>bench.includes(id)&&!field.includes(id));
      let best;
      for(const add of incoming){
        for(const remove of open?[null]:difference(field,target)){
          if(remove&&(r.fixed.has(remove)||stars[remove]>=3||stage!=='unlock'&&carries.includes(remove)))continue;
          if(remove&&stage!=='unlock'){
            if(stars[remove]>stars[add]&&cards[add].price<5)continue;
            if(['2551','1562'].includes(remove)&&!carries.includes(add)&&!field.some(id=>carries.includes(id)))continue;
            if(stage==='finish'&&tanks.includes(remove)&&!tanks.includes(add)&&field.filter(id=>tanks.includes(id)).length<=2)continue;
          }
          const next=field.filter(id=>id!==remove).concat(add),after=traits(next);
          const gain=difference(after,before),lose=difference(before,after);
          const pair=add==='5567'&&remove==='2551'||add==='5564'&&remove==='1562'||
            stage==='finish'&&add==='3557'&&['3554','2558'].includes(remove)&&next.includes('7552')||
            stage==='finish'&&add==='5559'&&['2564','1550','2555'].includes(remove)&&next.includes('3557');
          const score=gain.length*7-lose.length*6+stars[add]*3+cards[add].price-(remove?stars[remove]*3:0)+
            Number(pair)*9+Number(carries.includes(add))*4+Number(add==='7552')*4+
            Number(stage==='unlock'&&after.length>=9)*50-Number(['2551','1562'].includes(remove)&&!pair)*6;
          if(!best||score>best.score)best={add,remove,score,next,gain,lose,count:after.length,slot:r.slots[add]};
        }
      }
      if(!best)break;
      best.delta=r.change(field,best.next);
      field=best.next;
      path.push(best);
      if(stage==='unlock'&&best.count>=9)break;
    }
    return path;
  }
  // Compare the next actual breakpoint, including upgrades to an active trait.
  // Only consider a shop card for purchase. The transfer still requires a bench slot.
  function flex(db,b,r,final){
    const {stars,cards,field,bench}=r;
    const shop=b.shop.filter(id=>!b.units.includes(id)&&E.shopCost(b.economy.gold,cards[id]?.price,b.funds));
    const ids=E.unique([...field,...bench,...shop]).filter(id=>cards[id]&&!final.includes(id)&&!b.tasks[id]?.blocked);
    const base={};
    for(const id of final)for(const t of new Set(cards[id].traits))
      base[t]=(base[t]||0)+Rules.traitWeight(db,t,stars[id]);
    const options=[];
    for(const id of ids){
      const price=cards[id].price,star=stars[id]||1,live=field.includes(id),gain=[];
      let score=star*6+price*2+Number(live)*2+Number(!!stars[id]);
      for(const name of new Set(cards[id].traits)){
        const value=base[name]||0;
        const levels=Rules.tiers(db.traits.find(t=>t.name===name)?.numList);
        // The tenth slot follows the same non-solo breakpoints as the native check.
        if(levels.length===1&&levels[0]===1)continue;
        const added=Rules.traitWeight(db,name,star);
        const tier=levels.findLast(n=>n>value&&n<=value+added);
        if(!tier)continue;
        gain.push(tier+name);
        score+=value<levels[0]?9:5;
      }
      if(live&&star===3)score+=100;
      if(live||gain.length||price===5)options.push({id,star,score,live,gain});
    }
    const current=options.find(c=>c.live);
    return options.filter(c=>!current||c.live||c.star>=current.star)
      .sort((a,z)=>z.score-a.score||Number(z.live)-Number(a.live)||a.id.localeCompare(z.id))[0];
  }
  // One planner serves both named routes and any team that needs Smeech.
  // Only a complete held route is eligible for deployment. Missing pieces
  // travel separately so neither the HUD nor Rig can mistake them for a bench.
  function unlock(db,b,c,observed,projection,ids){
    if(db?.set!==19)return;
    const r=S.roster(db,b),{cards,level,field,bench}=r;
    const task=b.tasks['7552'],panel=task.fromPanel&&!task.reading.stale;
    const value=panel?task.value:observed.count;
    const count=value==null?'待识别':(panel?'任务 ':'估计 ')+Math.min(9,value)+'/9';
    const met=level>=9&&value>=9,full=r.occupied>=9;
    const conflict=panel&&!met&&(projection?.conflict||observed.count>=9);
    const best=!met&&!conflict&&projection?.best||null;
    const target=best?.ids||field;
    const name=id=>cards[id].name,names=list=>list.map(name).join('、');
    const path=best?.complete&&!best.missing.length?sequence(r,target,'unlock'):[];
    if(path.length&&path.at(-1).count<9)path.length=0;
    const transfer=path[0],recruit=[];
    let phase='拼九羁绊',step,detail,focus={},completion;
    if(met){
      phase=panel?'等结算':'核对任务栏';
      step='先别拆，打完一轮等结算';
      detail='留 '+cards['7552'].price+' 金。确认解锁或实际来牌后，再换回成型阵容。';
    }else if(conflict){
      phase='核对任务栏';
      step='任务栏与估算不一致，先别拆';
      detail='任务栏 '+value+'/9，棋盘估计 '+(projection?.current??observed.count)+' 个。核对转职、弈子身份与条件。';
    }else if(transfer){
      const {add,remove}=transfer;
      step=transfer.step=(remove?'下'+name(remove)+'，上':'有空位上')+name(add);
      const targetCount=Math.min(9,best.value);
      detail=transfer.detail=[transfer.delta,'这步预计 '+Math.min(9,transfer.count)+'/9',
        path.length>1?'手里 '+path.length+' 步可到 '+targetCount+'/9，换后复核':'核对任务栏，等结算再换回',
        remove?'先留换下的牌，核对装备':''].filter(Boolean).join('。');
      focus={portrait:add};
    }else if(!r.safe){
      step=b.combat?'下轮核对场上和备战席':'先核对场上位置和星级';
      detail='等己方棋盘读清再算，先别拆阵。';
    }else if(best){
      const {missing,cost,complete,shelf,affordable,fits}=best;
      const who=names(missing),gold=b.economy.gold;
      if(missing.length===1&&complete&&fits){
        completion=missing[0];
        recruit.push(completion);
      }
      step=!fits?'备战席空间不足，先核对留牌':
        shelf&&!affordable?(b.funds?.checking?'先核对投资图标，暂不买牌':Number.isInteger(gold)?who+'还差 '+(cost+(b.funds?.protect||0)-gold)+' 金':'商店有'+who+'，先核对金币'):
        completion&&affordable?'先留'+who+' · '+cost+' 金':
        missing.length?'留意'+who+'，暂不拆阵':'保留'+names(best.adds)+'，先别拆阵';
      if(completion&&affordable)focus={shopHero:completion};
      detail=[missing.length?'补齐后再上场试算':'手牌试算',best.delta,
        '预计 '+Math.min(9,best.value)+'/9',complete?'到手再核对位置':'还差 '+(9-best.value)+' 个，先保战力'].filter(Boolean).join('。');
    }else{
      step='先保战力，等能补羁绊的牌';
      detail='当前未找到能增加羁绊的安全换法。保留主力和三星弈子。';
    }
    return {dynamic:true,remix:!!ids&&core(c),ids,display:target,keep:target,recruit,transfer,path,field,bench,full,completion,
      panel,value,count,ready:false,met,phase,step,detail,focus,bridge:!!transfer,projection:best?projection:null,
      line:'史密奇 · '+phase+' · '+count};
  }
  function plan(db,b,observed,cards,review){
    if(db?.set!==19)return;
    const {level,gold,xp,hp}=b.economy,owned=new Set(b.units),shop=new Set(b.shop);
    const r=S.roster(db,b);
    const name=id=>short(cards[id]),have=id=>owned.has(id);
    const task=b.tasks['7552'],ready=task.ready;
    const panel=task.fromPanel&&!task.reading.stale;
    const value=panel?task.value:observed.placed.length!==r.field.length?
      (r.field.length?r.traits(r.field).length:null):observed.count;
    const count=value==null?'待识别':(panel?'任务 ':'估计 ')+Math.min(9,value)+'/9';
    const met=level>=9&&value>=9;
    const late=level>=9,activeTurn=!b.combat&&!b.rolling&&!b.draft&&!b.choices?.some(Boolean);
    const ashe=b.tasks['2551']?.ready;
    const seaCount=sea.slice(3).filter(id=>have(id)||shop.has(id)).length;
    const preferSea=ashe||seaCount===2||!start.slice(3).some(have);
    const early=preferSea?sea:start;
    const prep=level>=7&&Number(b.round?.split('-')[0])>=4;
    const strength=hp!=null&&hp<=35;
    const full=(b.pieces||[]).filter(p=>p[1]!=null).length>=9;
    let target,phase,step,detail,focus={},path=[],tenth;
    const final=finish.concat('7552');
    if(ready){
      phase=have('7552')?'九五换阵':'已解锁';
      target=final;
      const pick=level===10&&r.safe&&final.every(id=>r.field.includes(id))?flex(db,full?{...b,shop:[]}:b,r,final):null;
      if(pick){
        tenth=pick.id;
        target=final.concat(tenth);
      }
      path=sequence(r,target,'finish');
      const missing=target.filter(id=>!have(id));
      step=missing.length?'先找'+missing.slice(0,2).map(name).join('、'):'核对成型牌的上场位置';
      detail='加里奥配史密奇开爵士乐，努努配加里奥开主唱。蒙多和蕾欧娜凑经纪人，后排有接装人再换。';
      if(!have('7552')){
        step=shop.has('7552')?(E.shopCost(gold,cards['7552'].price,b.funds)?'拿史密奇，先留爵士乐':'商店有史密奇，先核对金币'):'留 '+cards['7552'].price+' 金等史密奇来牌';
        if(shop.has('7552')){focus={shopHero:'7552'};path=[];}
      }else if(final.every(id=>r.field.includes(id))){
        phase=level===10?'十人口补位':'九五已成';
        step=pick?(pick.live?'保留'+name(tenth)+'，补两星':'第十人看'+name(tenth)):
          level===10?'保留九人，等能补羁绊或五费的来牌':'先补前排与双核两星，再看升 10';
        detail=pick?name(tenth)+' · '+pick.star+' 星 · '+(pick.gain.join('、')||'保留单卡战力'):
          '九人先站稳，再按来牌、星级和羁绊选第十人。';
      }
    }else{
      phase=prep?'四阶段备九':preferSea?'海之歌过渡':'离子火花过渡';
      target=level?[...early,...['3554','2553']].slice(0,level):[];
      if(preferSea&&!ashe){
        if(have('1563')||shop.has('1563'))target=target.map(id=>id==='2551'?'1563':id);
        else target=target.filter(id=>id!=='2551');
      }
      if(!preferSea&&level===8)target=target.map(id=>id==='2553'?'2558':id);
      // The named mission still verifies the allowed opener and every move.
      // Use the player's ordering for the subset compatible with that mission.
      if(review?.personal&&review.index<2){
        const requested=review.ids.filter(id=>target.includes(id));
        if(requested.length)target=E.unique([...requested,...target]);
      }
      const hasSea=have('2564')||have('1560');
      const xpCost=E.levelCost(xp,b.funds);
      step=!level?'核对等级，先保留芸阿娜':strength?'先补两星稳血，留住过渡后排':
        prep?level===8&&xpCost!=null?'升 9 需 '+xpCost+' 金，先备史密奇任务牌':'保留过渡阵，准备升 9':
        preferSea&&!ashe?(hasSea?'海之歌弈子带两件装备，解锁艾希':'先留雷克顿或塔里克，准备解锁艾希'):
        ashe&&!have('2551')?(shop.has('2551')?'艾希来牌，先核对金币':'艾希已解锁，留意来牌，先攒钱'):
        preferSea?'艾希和芸阿娜过渡，先攒钱':'芸阿娜带装过渡，留意海之歌';
      detail=prep?'先保留艾希和芸阿娜，九级能凑够羁绊再换。':
        preferSea?'雷克顿、塔里克、艾希开海之歌。安妮、伊莉丝、芸阿娜开离子火花。':'前排用伊莉丝、安妮、俄洛伊和布隆。艾希与海之歌前排齐了再转。';
      // A full six-unit board is only dismantled for the complete replacement.
      if(level>=4&&(!strength||r.field.length<level)&&
        (r.field.length<level||preferSea&&sea.every(have)&&sea.every(id=>r.stars[id]))){
        path=sequence(r,target,'early');
        if(r.field.length<level)path=path.slice(0,level-r.field.length);
      }
    }
    const missing=ids=>ids.filter(id=>!have(id));
    const throughFour=level>=3&&level<=8;
    const helpers=throughFour?E.unique([...target,...(level<=7?['2564','1560',...(ashe?['2551']:[])]:[])]):[];
    const pair=helpers.filter(id=>E.mergeStar(b,id)===2);
    const bank=prep||late?setup:throughFour?setup.filter(id=>['1550','2550','1562'].includes(id)):[];
    // Reserve final cards in parallel, without treating them as active task pieces.
    const saves=prep||late?missing(finish):[];
    const wanted=ready?missing(['7552',...(tenth?[tenth]:[])]):
      E.unique([...pair,...missing(helpers),...missing(bank),...saves]);
    const recruit=full?wanted.filter(id=>E.mergeInfo(b,id)):wanted;
    if(full&&!ready&&!path.length&&activeTurn)step='备战席已满，先核对留牌';
    const keep=ready?target:E.unique([...target,...bank,...helpers,...(prep||late?finish:[])]);
    const buy=recruit.find(id=>shop.has(id)&&E.shopCost(gold,cards[id].price,b.funds));
    if(buy&&!ready&&activeTurn){
      step=(pair.includes(buy)?'合两星':'先留')+name(buy);
      focus={shopHero:buy};
    }
    const transfer=path[0];
    if(transfer){
      const {add,remove,gain,lose}=transfer;
      step=transfer.step=(remove?'下'+cards[remove].name+'，上':'有空位上')+cards[add].name;
      const delta=[gain.length?'开'+gain.join('、'):'',lose.length?'暂失'+lose.join('、'):''].filter(Boolean).join('，');
      transfer.delta=tenth===add?detail:delta;
      const next=path[1];
      detail=transfer.detail=[tenth===add?detail:delta,
        next?'换后复核，再看'+(next.remove?name(next.remove)+'换':'补')+name(next.add):remove?'换下先留，核对装备':'上场后复核'].filter(Boolean).join('。');
      focus={portrait:add};
    }
    if(!activeTurn){step='下轮复核上场与备战席';focus={};}
    return {remix:true,ids:setup,display:target,keep,recruit,transfer,path,field:observed.placed,bench:[...observed.bench],
      panel,value,count,ready,met,phase,step,detail,focus,line:phase+(late&&!ready?' · '+count:''),tenth,full,prepare:prep,
      early:throughFour,sea:preferSea,threat:strength};
  }
  // Track only a suggested change seen on a subsequent full read. When the
  // helper filled an empty slot there is no original piece to put back.
  function returns(){
    let key='',pending,swapped=[];
    function clear(){key='';pending=null;swapped=[];}
    function observe(db,b,c,quest,review,watch){
      if(db?.set!==19){clear();return;}
      const task=b.tasks['7552'],team=E.playable(c).map(h=>h.heroId);
      const now=[db.set,b.lock,c.compId,...team].join('|');
      if(now!==key||!task?.special){clear();key=now;}
      if(!task?.special||b.combat||b.draft||b.rolling||b.choices?.some(Boolean))return;
      // The two split-board routes already have their own checked finishers.
      if(quest?.ids||!task.ready&&!quest?.dynamic){clear();return;}
      const r=S.roster(db,b),{cards,field,bench,stars,slots,level}=r;
      if(!r.safe||level<9)return;
      if(pending){
        const {add,off,previous}=pending;
        if(field.includes(add)&&!r.fixed.has(add)&&(!off||bench.includes(off)&&stars[off]>=pending.star)&&
          same(field,previous.filter(id=>id!==off).concat(add))){
          swapped.push({add,off,proof:pending.proof});
          pending=null;
        }else if(!same(field,previous))pending=null;
      }
      swapped=swapped.filter(({add,off,fill})=>field.includes(add)&&!field.includes(off)&&!field.includes(fill));
      if(!task.ready){
        const option=quest.projection?.best;
        // A fast buy and swap can happen between two full reads. Record the
        // possible pair, but require the same subsequent board proof as above.
        const preview=quest.completion&&option?.affordable&&!option.adds.length&&option.remove.length<=1;
        const add=quest.transfer?.add||(preview&&quest.completion);
        const off=quest.transfer?quest.transfer.remove:preview&&option.remove[0];
        // Keep the earlier trial locally. Rig replays it before it can
        // authorize returning a unit outside the final roster.
        const proof=add&&{level,before:field.map(id=>[id,stars[id]]),
          path:quest.transfer?quest.path.map(m=>[m.add,m.remove||null,stars[m.add]]):[[add,off||null,1]]};
        pending=add?{add,off:off||null,star:stars[off],previous:field,proof}:null;
        if(quest.met&&swapped.length){
          const keep=swapped.map(x=>x.off).filter(id=>bench.includes(id));
          quest.keep=E.unique([...quest.keep,...keep]);
          if(keep.length){
            const names=keep.slice(-2).map(id=>cards[id].name).join('、');
            quest.returnHint='先留'+names+'，确认解锁后再换回';
            quest.step='先别拆阵，留住'+names;
          }
        }
        return;
      }
      pending=null;
      const wanted=new Set([...team,...(review?.ids||[]),...(review?.nextIds||[]),...(watch||[])]);
      if(!swapped.length)return;
      if(team.includes('7552')&&!b.units.includes('7552')&&b.shop.includes('7552')&&
        r.occupied<9&&E.shopCost(b.economy.gold,cards['7552'].price,b.funds))return;
      const eligible=id=>bench.includes(id)&&(!review?.personal||review.ids.includes(id))&&
        (!b.tasks[id]||b.tasks[id].ready);
      const core=team.filter(eligible);
      const valid=[];
      for(const pair of swapped){
        const {add,off}=pair;
        if(r.fixed.has(add)||wanted.has(add)||stars[add]>=3)continue;
        const original=eligible(off)&&stars[add]<=stars[off];
        const fill=original?off:core.find(id=>stars[add]<=stars[id]);
        if(fill)valid.push({pair,fill,original});
      }
      const best=valid.findLast(x=>x.original&&wanted.has(x.fill))||valid.findLast(x=>x.original)||valid.at(-1);
      if(!best)return;
      const {pair,fill:add,original}=best,remove=field.length<level?null:pair.add;
      pair.fill=add;
      const phase=original?'换回原阵':'换回成型牌';
      const delta=r.change(field,field.filter(id=>id!==remove).concat(add));
      const step=remove?'下'+cards[remove].name+'，上'+cards[add].name:'有空位上'+cards[add].name;
      const detail=[delta,'备战席 '+(slots[add]+1)+' '+phase+'，先核对装备和星级'].filter(Boolean).join('。');
      const transfer={add,remove,slot:slots[add],step,delta,detail};
      return {recovery:true,proof:pair.proof,original,ready:true,phase,line:'史密奇已解锁 · '+phase,
        display:[],keep:E.unique(valid.map(x=>x.fill)),recruit:[],transfer,field,bench,step,detail,focus:{portrait:add}};
    }
    return {clear,observe};
  }
  // No free-form model answer can authorize a preview or a return arrow.
  // Unowned units travel separately from the verified bench transfer.
  function overlay({b,quest:q,r},hud){
    if(!q||b.combat||b.rolling||b.draft||b.choices?.some(Boolean))return;
    if(q.ready){
      const task=b.tasks['7552'];
      if(!task?.ready||!q.transfer||!hud?.change||q.tenth===q.transfer.add)return;
      return {kind:'return',confirmed:!!(task.marked||task.reading?.done&&!task.reading.stale),
        original:!!q.original,...(q.ids?{route:'preset'}:{})};
    }
    if(!q.dynamic)return;
    if(q.transfer&&hud?.change)return {kind:'move',board:q.display,path:q.path.map(m=>[m.add,m.remove])};
    const best=q.projection?.best;
    if(best?.complete&&best.missing.length===1&&best.shelf){
      const id=best.missing[0];
      // Preserve a higher-priority merge when two offers compete for gold.
      if(r.offer?.budget&&r.offer.targets[0].heroId!==id)return;
      return {kind:'draw',id,board:best.ids,buy:!!(best.affordable&&q.completion===id&&r.offer?.budget)};
    }
  }
  const api={core,setup,valid,plan,unlock,returns,overlay};
  if(typeof module==='object'&&module.exports)module.exports=api;else root.Smeech=api;
})(globalThis);
