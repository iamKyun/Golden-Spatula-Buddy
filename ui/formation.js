'use strict';
// A player's three editable boards are independent of OCR stages and the live board.
const Formation=(()=>{
  const rules=typeof module==='object'?require('./season-rules'):globalThis.SeasonRules;
  const formError=(db,board)=>rules.formConflict(db,board.slots.map(p=>p.id));
  const capacity=4*7;
  const names=['前期','中期','后期'],topics=['前期过渡','中期运营','后期运营'];
  const inside=(row,col)=>Number.isInteger(row)&&row>=1&&row<=4&&Number.isInteger(col)&&col>=1&&col<=7;
  const at=(board,row,col)=>board.slots.find(p=>p.row===row&&p.col===col);
  const piece=(board,id)=>board.slots.find(p=>p.id===id);
  function valid(board,index,cards,items){
    if(board?.index!==index||!Array.isArray(board.slots)||board.slots.length>capacity||
      (board.level!=null&&(!Number.isInteger(board.level)||board.level<0||board.level>10))||
      board.population!==board.slots.length||!Array.isArray(board.priority))return false;
    const ids=new Set(),cells=new Set();
    for(const p of board.slots){
      if(typeof p?.id!=='string'||!cards[p.id]?.name||cards[p.id].name!==p.name||ids.has(p.id)||
        !inside(p.row,p.col)||cells.has(p.row*10+p.col)||![0,1,2,3,4].includes(p.stars)||
        !Array.isArray(p.items)||p.items.length>3||!p.items.every(id=>typeof id==='string'&&items[id]?.name))return false;
      ids.add(p.id);cells.add(p.row*10+p.col);
    }
    return board.carry===null||ids.has(board.carry);
  }
  function free(board){
    for(const row of [1,4,2,3])for(const col of [4,3,5,2,6,1,7])if(!at(board,row,col))return {row,col};
  }
  // Reserve known coordinates first so a new card never displaces a retained card.
  function build(index,ids,cards,carry,lookup){
    const board={index,slots:[],carry:ids.includes(carry)?carry:null,population:ids.length,priority:[]};
    for(const id of ids){
      const p=lookup(id),{row,col}=p||{};
      const pos=inside(row,col)&&!at(board,row,col)?{row,col}:{};
      board.slots.push({id,name:cards[id].name,...pos,stars:p?.stars||0,items:[...p?.items||[]]});
    }
    for(const p of board.slots)if(!p.row)Object.assign(p,free(board));
    return board;
  }
  function remove(board,id){
    board.slots=board.slots.filter(p=>p.id!==id);
    board.population=board.slots.length;
    if(board.carry===id)board.carry=null;
  }
  // Replacing the form keeps the role, gear and star target in the same cell.
  function changeForm(board,hero,db){
    const other=rules.opposite(db,hero.id);
    const prior=other&&piece(board,other);
    if(!prior||piece(board,hero.id))return;
    if(board.carry===prior.id)board.carry=hero.id;
    Object.assign(prior,{id:hero.id,name:hero.name});
  }
  function place(board,hero,point=free(board)){
    if(!point||!inside(point.row,point.col))return;
    const {row,col}=point,source=piece(board,hero.id),target=at(board,row,col);
    if(source){
      if(target)Object.assign(target,{row:source.row,col:source.col});
      Object.assign(source,{row,col});
    }else{
      if(target)remove(board,target.id);
      if(board.slots.length>=capacity)return;
      board.slots.push({id:hero.id,name:hero.name,row,col,items:[],stars:0});
      board.population=board.slots.length;
    }
  }
  // A level is a switch point for the coach, never a capacity limit for the canvas.
  const threshold=b=>b.level||[1,Math.min(7,Math.max(5,b.population)),Math.min(10,Math.max(8,b.population))][b.index];
  function wire(b){
    return {index:b.index,level:threshold(b),carry:b.carry,
      slots:b.slots.map(p=>[p.id,p.row,p.col,p.stars,[...p.items]])};
  }
  function proposal(plan,cards,items,db){
    if(!Array.isArray(plan?.boards)||plan.boards.length!==3)return;
    const out=[];
    for(const [index,b] of plan.boards.entries()){
      if(!b||b.index!==index||!b.level||b.level<=(out.at(-1)?.level||0)||!b.carry||
        !Array.isArray(b.slots)||!b.slots.length||!plan.notes?.[topics[index]]?.trim()||
        b.slots.some(p=>!Array.isArray(p)||p.length!==5||!Array.isArray(p[4])))return;
      const slots=b.slots.map(([id,row,col,stars,gear])=>({id,name:cards[id]?.name,row,col,stars,items:[...gear]}));
      const board={index,slots,carry:b.carry,population:slots.length,priority:[],level:b.level};
      if(!valid(board,index,cards,items)||formError(db,board)||slots.some(p=>p.stars<1||p.stars>3||p.items.some(i=>items[i].type!=='成型装备'))||
        !piece(board,b.carry).items.length)return;
      out.push(board);
    }
    return out;
  }
  // Only explicit saved boards can supply a custom transition, never text or OCR reference groups.
  const lookup=new WeakMap();
  function review(db,b,c){
    const archive=c?.archive,level=b.economy?.level;
    if(!c?.imported||!archive?.boards||archive.set!==db.set||!Number.isInteger(level)||level<1||level>10)return;
    if(!lookup.has(db))lookup.set(db,{cards:Object.fromEntries(db.heroes.map(h=>[h.id,h])),
      items:Object.fromEntries((db.items||[]).map(i=>[i.id,i]))});
    const {cards,items}=lookup.get(db);
    const stages=names.map((_,i)=>archive.boards[i]).filter((s,i)=>s?.population&&valid(s,i,cards,items));
    const eligible=stages.filter(s=>threshold(s)<=level);
    const active=eligible.at(-1),previous=eligible.at(-2);
    if(!active)return;
    const next=stages.find(s=>s.index>active.index&&threshold(s)>level);
    const allowed=id=>b.tasks?.[id]?b.tasks[id].ready&&!b.tasks[id].blocked:
      !cards[id].unlock||b.units.includes(id)||b.shop.includes(id)||b.confirmed?.includes(id);
    const owned=new Set(b.units),shelf=new Set(b.shop);
    const weight=p=>Number(p.id===active.carry)*20+Number(owned.has(p.id))*10+
      Number(shelf.has(p.id))*2+p.items.length+Number(p.row===1);
    const picks=active.slots.filter(p=>allowed(p.id)).sort((p,q)=>weight(q)-weight(p)).slice(0,level);
    // Keep stable order if a shop only changes the ranking of already selected pieces.
    const slots=active.slots.filter(p=>picks.includes(p)).sort((a,z)=>Number(z.id===active.carry)-Number(a.id===active.carry));
    if(!slots.length)return;
    const ids=slots.map(p=>p.id),carry=ids.includes(active.carry)?active.carry:null;
    const nextIds=next?.slots.filter(p=>allowed(p.id)&&!ids.includes(p.id)).sort((a,z)=>
      Number(z.id===next.carry)-Number(a.id===next.carry)||Number(owned.has(z.id))-Number(owned.has(a.id))||
      z.items.length-a.items.length).map(p=>p.id)||[];
    const build=slots.map(p=>({heroBaseId:p.id,position:p.row+','+p.col}));
    return {personal:true,index:active.index,phase:names[active.index],carry,slots,build,ids,n:level,
      priorCarry:previous?.carry,priorSlots:previous?.slots||[],waitingCarry:active.carry&&!carry?active.carry:null,
      need:ids.filter(id=>!owned.has(id)),have:ids.filter(id=>owned.has(id)),
      note:archive.notes?.[topics[active.index]]||'',nextIds,nextLevel:next&&threshold(next),nextPhase:next&&names[next.index],
      planned:{index:active.index,level:threshold(active),carry,slots:slots.map(p=>[p.id,p.row,p.col,p.stars,[...p.items]])}};
  }
  // Use pointer capture. Windows WebView can intercept native HTML file drags.
  function bindDrag(root,drop){
    const ghost=root.querySelector('#rosterGhost');
    let drag,suppress=false;
    const hit=e=>document.elementFromPoint(e.clientX,e.clientY)?.closest('[data-row][data-col],#rosterBoardBench');
    function clear(){
      drag?.over?.classList.remove('dropTarget');
      root.classList.remove('movingUnit','dragging');
      ghost.hidden=true;ghost.replaceChildren();drag=null;
    }
    root.addEventListener('pointerdown',e=>{
      const el=e.target.closest('[data-board-unit],[data-unit],[data-choice]:not(:disabled)');
      if(!el||drag||e.button!==0||!e.isPrimary)return;
      const {choice,kind,unit,boardUnit}=el.dataset;
      drag={el,id:choice||unit||boardUnit,kind:kind||'h',placed:!choice,pointer:e.pointerId,x:e.clientX,y:e.clientY};
      if(e.isTrusted)el.setPointerCapture(e.pointerId);
    });
    root.addEventListener('pointermove',e=>{
      if(!drag||drag.pointer!==e.pointerId)return;
      if(ghost.hidden){
        if(Math.hypot(e.clientX-drag.x,e.clientY-drag.y)<5)return;
        root.classList.add('dragging');
        root.classList.toggle('movingUnit',drag.placed);
        ghost.append(drag.el.querySelector('img').cloneNode());
        ghost.hidden=false;
      }
      ghost.style.left=e.clientX+'px';ghost.style.top=e.clientY+'px';
      const target=hit(e);
      if(drag.over===target)return;
      drag.over?.classList.remove('dropTarget');
      drag.over=target;
      if(target&&(target.dataset.boardUnit||(drag.kind==='h'&&(drag.placed||target.dataset.row))))target.classList.add('dropTarget');
    });
    root.addEventListener('pointerup',e=>{
      if(!drag||drag.pointer!==e.pointerId)return;
      const source=drag,target=hit(e),moved=!ghost.hidden;
      clear();
      if(!moved)return;
      suppress=true;setTimeout(()=>suppress=false,0);
      if(target)drop(source,target);
    });
    root.addEventListener('click',e=>{
      if(suppress&&e.detail){e.preventDefault();e.stopImmediatePropagation();}
    },true);
    for(const name of ['pointercancel','lostpointercapture'])root.addEventListener(name,e=>{
      if(drag?.pointer===e.pointerId)clear();
    });
    root.addEventListener('keydown',e=>{
      if(e.key==='Escape'&&drag){e.preventDefault();clear();}
    });
    root.addEventListener('beforetoggle',clear);
    window.addEventListener('blur',clear);
  }
  return {capacity,names,topics,valid,formError,at,piece,build,changeForm,place,remove,bindDrag,wire,proposal,threshold,review};
})();
if(typeof module!=='undefined')module.exports=Formation;else globalThis.Formation=Formation;
