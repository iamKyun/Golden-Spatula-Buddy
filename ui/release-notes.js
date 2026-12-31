'use strict';
// Render the subset used in GitHub releases. Text always goes through the
// app's esc helper. No part of the input becomes a tag, attribute or URL.
const ReleaseNotes=(()=>{
  const tags=['h1','h2','h3','h4','h5','h6'];
  const entities={'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'};
  const safe=s=>typeof esc==='function'?esc(s):s.replace(/[&<>"']/g,c=>entities[c]);

  // Index pairs once. Repeated incomplete labels or URLs must not make us
  // scan to the end of the line for every opening bracket.
  function pairs(s){
    const end=new Map(),labels=[],urls=[],ticks=new Map();
    for(let i=0;i<s.length;i++){
      const c=s[i];
      if(c==='\\'){i++;continue;}
      if(c==='[')labels.push(i);
      if(c===']'&&labels.length)end.set(labels.pop(),i);
      if(c==='(')urls.push(i);
      if(c===')'&&urls.length)end.set(urls.pop(),i);
      if(c==='`'){
        const start=i;
        while(s[i+1]==='`')i++;
        const n=i-start+1,prev=ticks.get(n);
        if(prev!==undefined)end.set(prev,start);
        ticks.set(n,start);
      }
    }
    return end;
  }
  function inline(s,depth=0){
    if(depth>=4||!/[\\*_`\[]/.test(s))return safe(s);
    const end=pairs(s),out=[];
    let start=0,mark='',open=0;
    function token(i,html,next){
      out.push(safe(s.slice(start,i)),html);
      start=next;
      return next-1;
    }
    for(let i=0;i<s.length;i++){
      const c=s[i];
      if(c==='\\'&&/[\\*_`\[\]()!|]/.test(s[i+1])){
        i=token(i,safe(s[i+1]),i+2);
      }else if(c==='`'){
        let j=i+1;
        while(s[j]==='`')j++;
        const close=end.get(i);
        i=close===undefined?j-1:token(i,'<code>'+safe(s.slice(j,close))+'</code>',close+j-i);
      }else if(c==='['||c==='!'&&s[i+1]==='['){
        const begin=c==='!'?i+1:i,close=end.get(begin);
        if(close===undefined)continue;
        const delimiter=s[close+1],last=end.get(close+1);
        if(last!==undefined&&(delimiter==='('||delimiter==='[')){
          i=token(i,inline(s.slice(begin+1,close),depth+1),last+1);
        }
      }else if((c==='*'||c==='_')&&s[i+1]===c){
        const next=c+c;
        if(!mark&&!/\s/.test(s[i+2]||' ')){
          i=token(i,next,i+2);
          open=out.length-1;
          mark=next;
        }else if(mark===next&&!/\s/.test(s[i-1])){
          out[open]='<strong>';
          i=token(i,'</strong>',i+2);
          mark='';
        }
      }
    }
    out.push(safe(s.slice(start)));
    return out.join('');
  }

  const rule=s=>/^(?:-{3,}|\*{3,}|_{3,})$/.test(s.replace(/[ \t]/g,''));
  const list=s=>/^([-*+]|\d{1,9}[.)])\s+(\S.*)$/.exec(s);
  const ordered=m=>/\d/.test(m[1]);
  const cells=s=>s.replace(/^\|/,'').replace(/\|$/,'').split(/(?<!\\)\|/).map(v=>v.trim());
  function tableStart(line,next){
    if(!line.includes('|')||!next?.includes('|'))return;
    const div=cells(next);
    if(div.length<2||div.length>20||!div.every(v=>/^:?-{3,}:?$/.test(v)))return;
    const head=cells(line);
    if(head.length===div.length)return head;
  }
  function blocks(lines,quoted=false){
    const out=[],para=[];
    function flush(){
      if(para.length)out.push('<p>'+para.join('<br>')+'</p>');
      para.length=0;
    }
    for(let i=0;i<lines.length;){
      const line=lines[i++].trim();
      if(!line){flush();continue;}
      const fence=/^(`{3,}|~{3,})/.exec(line);
      const title=/^(#{1,6})\s+(\S.*)$/.exec(line);
      const divider=rule(line);
      const quote=!quoted&&line.startsWith('>');
      const ref=/^\[[^\]]{1,256}\]:\s*<?(?:[a-z][a-z\d+.-]*:|[/#])/i.test(line);
      const head=tableStart(line,lines[i]?.trim()),item=list(line);
      if(!fence&&!title&&!divider&&!quote&&!ref&&!head&&!item){para.push(inline(line));continue;}
      flush();
      if(fence){
        const code=[],marker=fence[1];
        while(i<lines.length){
          const row=lines[i++],trim=row.trim();
          if(trim.startsWith(marker)&&/^(`+|~+)$/.test(trim))break;
          code.push(row);
        }
        out.push('<pre><code>'+safe(code.join('\n'))+'</code></pre>');
      }else if(title){
        const tag=tags[title[1].length-1];
        out.push('<'+tag+'>'+inline(title[2].replace(/[ \t]#+$/,'').trimEnd())+'</'+tag+'>');
      }else if(divider)out.push('<hr>');
      else if(quote){
        const rows=[line.slice(1).trimStart()];
        while(i<lines.length&&lines[i].trimStart().startsWith('>'))rows.push(lines[i++].trimStart().slice(1).trimStart());
        out.push('<blockquote>'+blocks(rows,true)+'</blockquote>');
      }else if(ref)continue;
      else if(head){
        out.push('<table><thead><tr><th>'+head.map(s=>inline(s)).join('</th><th>')+'</th></tr></thead><tbody>');
        i++;
        while(i<lines.length&&lines[i].includes('|')){
          const row=cells(lines[i].trim());
          if(row.length!==head.length)break;
          out.push('<tr><td>'+row.map(s=>inline(s)).join('</td><td>')+'</td></tr>');
          i++;
        }
        out.push('</tbody></table>');
      }else{
        const tag=ordered(item)?'ol':'ul';
        out.push('<'+tag+'>','<li>'+inline(item[2])+'</li>');
        while(i<lines.length){
          const line=lines[i].trim(),next=list(line);
          if(!next||rule(line)||ordered(next)!==ordered(item))break;
          out.push('<li>'+inline(next[2])+'</li>');
          i++;
        }
        out.push('</'+tag+'>');
      }
    }
    flush();
    return out.join('');
  }
  function render(text){
    if(typeof text!=='string')return '';
    const s=text.replace(/\r\n?|[\u2028\u2029]/g,'\n').replace(/[\0-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g,'');
    // Keep very large inputs readable without building thousands of DOM nodes.
    if(s.length>65536)return '<pre><code>'+safe(s)+'</code></pre>';
    return blocks(s.split('\n'));
  }
  return {render};
})();
if(typeof module==='object')module.exports=ReleaseNotes;
