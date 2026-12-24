// The CPU, GPU, Memory, Disk and Network tiles in three looks a placement chooses from
// (system-data.js → systemStyles): Family, Orbit and Console. Each view is built once per
// tile and look, then only its numbers, classes and path data change with each sample.
// Colors come from the tile's --primary and --accent, so placement overrides reach them.
import {el} from './common.js';
import {icon} from './admin-icons.js';
import * as D from './system-data.js';
import {onMac} from './platform.js';

const app=D.appMemory(onMac);

const NS='http://www.w3.org/2000/svg';
function svg(tag,attrs={},parent){
  const e=document.createElementNS(NS,tag);
  for(const [k,v] of Object.entries(attrs))e.setAttribute(k,v);
  parent?.append(e);return e;
}
const set=(node,text)=>{if(node.textContent!==text)node.textContent=text};
const attr=(node,name,value)=>{value=String(value);if(node.getAttribute(name)!==value)node.setAttribute(name,value)};
const cls=(node,value)=>{if(node.getAttribute('class')!==value)node.setAttribute('class',value)};
const titles={cpu:'CPU',gpu:'GPU',memory:'Memory',disk:'Disk',network:'Network'};

// A number that changes in place. Rolling digits through every value in between read
// as flicker on the Edge, so the reading is averaged over the refresh window instead.
function number(tile,key,format,kind,className='sx-num'){
  const root=el('span',className),value=el('b'),unit=el('small');root.append(value,unit);
  return {root,update(n){const r=format(D.finite(n)?n:null);set(value,r.number);set(unit,r.unit);root.setAttribute('aria-label',D.text(r))}};
}
const pctNum=(tile,key,c)=>number(tile,key,D.percent,'percent',c);
const gibNum=(tile,key,c)=>number(tile,key,D.gib,'memory',c);
const bytesNum=(tile,key,c)=>number(tile,key,D.bytes,'rate',c);
const rateNum=(tile,key,c)=>number(tile,key,D.rate,'rate',c);

// A row of segments, lit up to a percentage.
function segments(count,className='sx-seg'){
  const root=el('div',className);root.setAttribute('aria-hidden','true');
  for(let i=0;i<count;i++)root.append(el('i'));
  return {root,update(p,warn=false){
    const lit=D.finite(p)?Math.round(count*D.clamp(p)/100):0;
    root.classList.toggle('warn',warn);
    [...root.children].forEach((s,i)=>s.classList.toggle('on',i<lit));
  }};
}
// Columns of stacked cells, lit to each value (Console histograms).
function blocks(count,levels,label){
  const root=svg('svg',{viewBox:`0 0 ${count} ${levels}`,preserveAspectRatio:'none',class:'sx-blocks',role:'img','aria-label':label});
  const cells=[];
  for(let x=0;x<count;x++){cells.push([]);for(let y=0;y<levels;y++)cells[x].push(svg('rect',{x:x+.1,y:levels-y-1+.12,width:.8,height:.76},root))}
  return {root,update(values,max=100){
    values.forEach((v,x)=>{const lit=D.finite(v)?Math.max(1,Math.round(D.clamp(v/max*100)/100*levels)):0;cells[x].forEach((c,y)=>cls(c,y<lit?'on':''))});
  }};
}
// Down bars above a centre line and up bars below it, each on its own scale.
function mirror(count){
  const root=svg('svg',{viewBox:`0 0 ${count} 100`,preserveAspectRatio:'none',class:'sx-mirror',role:'img'});
  svg('line',{x1:0,x2:count,y1:50,y2:50,class:'axis','vector-effect':'non-scaling-stroke'},root);
  const up=[],down=[];
  for(let i=0;i<count;i++){up.push(svg('rect',{x:i+.12,width:.76,class:'rx'},root));down.push(svg('rect',{x:i+.12,width:.76,y:51.5,class:'tx'},root))}
  return {root,update(rx,tx){
    const mr=Math.max(1,...rx.filter(D.finite)),mt=Math.max(1,...tx.filter(D.finite));
    rx.forEach((v,i)=>{const h=D.finite(v)?Math.max(.6,v/mr*47):0;attr(up[i],'y',(48.5-h).toFixed(2));attr(up[i],'height',h.toFixed(2))});
    tx.forEach((v,i)=>{const h=D.finite(v)?Math.max(.6,v/mt*47):0;attr(down[i],'height',h.toFixed(2))});
    root.setAttribute('aria-label','Download and upload over the last 90 seconds, each on its own scale');
  }};
}
// A dash per time bucket at its level (Unraid's step trace).
function steps(count){
  const root=svg('svg',{viewBox:`0 0 ${count} 100`,preserveAspectRatio:'none',class:'sx-steps',role:'img'});
  for(const y of [1,50,99])svg('line',{x1:0,x2:count,y1:y,y2:y,class:'grid','vector-effect':'non-scaling-stroke'},root);
  const dashes=Array.from({length:count},(_,i)=>svg('line',{x1:i+.15,x2:i+.85,class:'trace','vector-effect':'non-scaling-stroke'},root));
  return {root,update(values,max){
    values.forEach((v,i)=>{const d=dashes[i];if(!D.finite(v)){cls(d,'trace none');return}cls(d,'trace');const y=(97-94*D.clamp(v/max*100)/100).toFixed(2);attr(d,'y1',y);attr(d,'y2',y)});
  }};
}
// Rows of cores by columns of time, each cell stepped by load.
function heatmap(){
  const root=el('div','sx-heat'),labels=el('div','sx-heat-labels'),box=svg('svg',{preserveAspectRatio:'none',role:'img','aria-label':'Load of each core over the last 90 seconds'});
  root.append(labels,box);let rows=-1,cells=[];const cols=30;
  return {root,update(columns){
    const n=columns.at(-1)?.length||0;
    if(n!==rows){
      rows=n;box.replaceChildren();cells=[];
      attr(box,'viewBox',`0 0 ${cols} ${Math.max(1,n)}`);
      labels.replaceChildren(...Array.from({length:n},(_,i)=>el('span','',String(i+1))));
      root.classList.toggle('many',n>12);
      for(let y=0;y<n;y++){cells.push([]);for(let x=0;x<cols;x++)cells[y].push(svg('rect',{x:x+.08,y:y+.1,width:.84,height:.8},box))}
    }
    // 90 samples into 30 columns of three, newest at the right.
    const start=columns.length-cols*3;
    for(let x=0;x<cols;x++){
      const group=[];for(let k=0;k<3;k++){const c=columns[start+x*3+k];if(c)group.push(c)}
      for(let y=0;y<rows;y++){
        const vs=group.map(c=>c[y]).filter(D.finite),step=vs.length?D.heatStep(vs.reduce((a,b)=>a+b,0)/vs.length):null;
        cls(cells[y][x],step==null?'hn':'h'+step);
      }
    }
  }};
}
function ring(className='sx-ring'){
  const root=svg('svg',{viewBox:'0 0 100 100',class:className,'aria-hidden':'true'});
  svg('circle',{cx:50,cy:50,r:42,class:'track'},root);
  const fill=svg('circle',{cx:50,cy:50,r:42,class:'fill',pathLength:100,transform:'rotate(-90 50 50)'},root);
  return {root,update(p){attr(fill,'stroke-dasharray',`${D.finite(p)?D.clamp(p):0} 101`)}};
}
const ticks=(...labels)=>{const t=el('div','sx-ticks');for(const l of labels)t.append(el('span','',l));return t};
const caption=(label,note='')=>{const c=el('div','sx-cap');c.append(el('span','',label),el('em','',note));return c};
const live=()=>{const s=el('span','sx-live');s.append(el('i'),el('span','','Live'));return s};
function setLive(node,m){const on=D.isLive(m);node.classList.toggle('off',!on);set(node.lastChild,on?'Live':'Paused')}

/* ---------------- Family: Proxmox / oMLX / Unraid vocabulary ---------------- */
function familyHead(kind){
  const head=el('div','sx-head'),mark=el('span','sx-mark'),status=live();
  mark.append(icon(kind));head.append(mark,el('h2','',titles[kind]),status);
  return {head,status};
}
function hero(label){
  const root=el('div','sx-hero'),left=el('div'),side=el('div','sx-side'),name=el('small','',label);
  left.append(name);root.append(left,side);return {root,left,side,name};
}
const family={
  cpu(tile){
    const {head,status}=familyHead('cpu'),h=hero('Processor'),big=pctNum(tile,'cpu','sx-big'),cores=el('span'),top=el('span'),seg=segments(30),heat=heatmap();
    h.left.append(big.root);h.side.append(cores,el('br'),top);
    const lead=el('div','sx-lead'),more=el('div','sx-detail sx-more');lead.append(h.root,seg.root);
    more.append(caption('Cores','last 90 s'),heat.root,ticks('−90 s','−45 s','now'));
    const body=el('div','sx-body');body.append(lead,more);
    return {nodes:[head,body],update(m){
      setLive(status,m);big.update(m.cpu);seg.update(m.cpu);
      set(cores,(m.cores??'—')+' cores');set(top,'peak '+D.text(D.percent(D.peak(m.history,'cpu'))));
      heat.update(tile.cores.columns||[]);
    }};
  },
  gpu(tile){
    const {head,status}=familyHead('gpu'),r=ring(),big=pctNum(tile,'gpu','sx-big'),gauge=el('div','sx-gauge'),dial=el('div','sx-dial'),info=el('dl','sx-pairs');
    const name=el('dd'),top=el('dd');
    dial.append(r.root,big.root);info.append(el('dt','','Device'),name,el('dt','','Recent peak'),top);gauge.append(dial,info);
    const st=steps(45),cap=caption('Activity'),scale=cap.lastChild,more=el('div','sx-detail sx-more');
    more.append(cap,st.root,ticks('−90 s','−45 s','now'));
    const body=el('div','sx-body');body.append(gauge,more);
    return {nodes:[head,body],update(m){
      setLive(status,m);big.update(m.gpu);r.update(m.gpu);
      const p=D.peak(m.history,'gpu'),max=D.quarterScale(p);
      set(name,m.extra?.gpuName||'—');set(top,D.text(D.percent(p)));set(scale,'0–'+max+'% · 90 s');
      st.update(D.buckets(m.history,s=>s.gpu,45),max);
    }};
  },
  memory(tile){
    const {head,status}=familyHead('memory'),h=hero('In use'),big=gibNum(tile,'memory','sx-big'),of=el('span');
    h.left.append(big.root);h.side.append(of);
    const bar=el('div','sx-comp'),parts=['wired','app','compressed'].map(k=>{const i=el('i',k);bar.append(i);return i});bar.append(el('i','free'));
    const legend=el('div','sx-legend sx-more'),rows={};
    for(const [k,l] of [['wired','Wired'],['app',app.word],['compressed','Compressed'],['free','Free']]){
      const row=el('div',k),v=el('b');row.append(el('i'),el('span','',l),v);legend.append(row);rows[k]={row,v};
    }
    const swapNote=el('em'),swap=segments(30,'sx-seg quiet'),tail=el('div','sx-foot sx-more'),cap=caption('Swap');cap.lastChild.replaceWith(swapNote);
    tail.append(cap,swap.root);
    const lead=el('div','sx-lead');lead.append(h.root,bar);
    const body=el('div','sx-body'),detail=el('div','sx-detail sx-more');detail.append(legend,tail);body.append(lead,detail);
    return {nodes:[head,body],update(m){
      setLive(status,m);const p=D.memoryParts(m);big.update(p.used);
      set(of,'of '+(D.finite(p.total)?Math.round(p.total/2**30)+' GiB':'—'));
      ['wired','app','compressed'].forEach((k,i)=>{parts[i].style.width=(p.total&&D.finite(p[k])?100*p[k]/p.total:0)+'%'});
      for(const k of ['wired','app','compressed','free']){rows[k].row.hidden=!D.finite(p[k]);set(rows[k].v,D.text(D.gib(p[k])))}
      set(swapNote,D.finite(p.swap)?D.text(D.gib(p.swap))+' on disk':'—');swap.update(p.total&&D.finite(p.swap)?100*p.swap/p.total:0);
    }};
  },
  disk(tile){
    const {head,status}=familyHead('disk'),h=hero('Startup volume'),big=bytesNum(tile,'disk','sx-big');
    h.left.append(big.root);big.root.lastChild.classList.add('free-unit');
    const seg=segments(30),usage=el('div','sx-mono'),slots=el('div','sx-slots'),count=el('em'),cap=caption('Volumes');cap.lastChild.replaceWith(count);
    const lead=el('div','sx-lead');lead.append(h.root,seg.root,usage);
    const more=el('div','sx-detail sx-more');more.append(cap,slots);
    const body=el('div','sx-body');body.append(lead,more);let signature='';
    return {nodes:[head,body],update(m,slot){
      setLive(status,m);const {selected:v,all}=D.diskView(m,slot.volume);
      set(h.name,v?.name||'No volume');big.update(v?.free);
      const warn=v?.pct>90;seg.update(v?.pct,warn);
      set(usage,v?`${D.text(D.percent(v.pct))} used · ${D.text(D.bytes(v.used))} of ${D.text(D.bytes(v.total))}`:'—');
      const shown=all.slice(0,4);set(count,all.length+' mounted');
      const sig=shown.map(x=>x.mount).join('|');
      if(sig!==signature){signature=sig;slots.replaceChildren(...shown.map((x,i)=>{
        const s=el('div','sx-slot'+(i===0?' selected':'')),well=el('div','well'),fill=el('i'),pct=el('b'),name=el('span','name',x.name),size=el('small');
        well.append(fill,pct);s.append(well,name,size);return s;
      }))}
      shown.forEach((x,i)=>{const s=slots.children[i],[fill,pct]=s.firstChild.children;
        fill.style.height=D.clamp(x.pct)+'%';s.classList.toggle('warn',x.pct>90);s.classList.toggle('full',x.pct>82);
        set(pct,D.text(D.percent(x.pct)));set(s.lastChild,D.text(D.bytes(x.total)));s.title=x.name+' · '+D.text(D.bytes(x.free))+' free';});
    }};
  },
  network(tile){
    const {head,status}=familyHead('network'),down=rateNum(tile,'rx','sx-rate rx'),up=rateNum(tile,'tx','sx-rate tx');
    down.root.prepend(el('i','','↓'));up.root.prepend(el('i','','↑'));
    const rates=el('div','sx-rates');rates.append(down.root,up.root);
    const peakDown=el('span'),peakUp=el('span'),chart=mirror(60);
    const top=ticks('','Download'),bottom=ticks('','Upload');top.firstChild.replaceWith(peakDown);bottom.firstChild.replaceWith(peakUp);
    const more=el('div','sx-detail');more.append(top,chart.root,bottom);
    const body=el('div','sx-body');body.append(rates,more);
    return {nodes:[head,body],update(m){
      setLive(status,m);down.update(m.rx);up.update(m.tx);
      set(peakDown,'peak ↓ '+D.text(D.rate(D.peak(m.history,'rx'))));set(peakUp,'peak ↑ '+D.text(D.rate(D.peak(m.history,'tx'))));
      chart.update(D.buckets(m.history,s=>s.rx,60),D.buckets(m.history,s=>s.tx,60));
    }};
  },
};

/* ---------------- Orbit: every reading is a clock face, now at 12 o'clock ---------------- */
const C=150,R0=58;
function orbFrame(kind,meta){
  const top=el('div','sx-top'),label=el('b','',titles[kind]),note=el('span','',meta);top.append(label,note);
  const orb=el('div','sx-orb'),face=svg('svg',{viewBox:'0 0 300 300','aria-hidden':'true'}),center=el('div','sx-center');
  orb.append(face,center);
  const stats=el('div','sx-stats');
  return {top,note,orb,face,center,stats};
}
function stat(label){const d=el('div'),v=el('b');d.append(v,el('span','',label));return {root:d,v}}
function rays(parent,count,r0,len,className,dir=1){
  const g=svg('g',{class:className},parent),lines=[];
  for(let i=0;i<count;i++){const a=(i+1)/count*2*Math.PI,[x,y]=D.polar(C,C,r0,a);lines.push({line:svg('line',{x1:x,y1:y,x2:x,y2:y},g),a})}
  return values=>{const max=values.max??100;values.forEach((v,i)=>{const {line,a}=lines[i],l=D.finite(v)?Math.max(2,len*Math.min(1,v/max)):0;line.style.display=D.finite(v)?'':'none';const [x,y]=D.polar(C,C,r0+dir*l,a);attr(line,'x2',x);attr(line,'y2',y)})};
}
const nowMark=(parent,r)=>svg('line',{x1:C,x2:C,y1:C-r-8,y2:C-r+8,class:'now'},parent);
const legendRow=(name,k)=>{const d=el('div','sx-key '+k),v=el('b');d.append(el('i'),el('span','',name),v);return {root:d,v}};
const orbit={
  cpu(tile){
    const f=orbFrame('cpu','90 s · now ↑'),big=pctNum(tile,'cpu','sx-big'),sub=el('small');f.center.append(big.root,sub);
    svg('circle',{cx:C,cy:C,r:96,class:'hair'},f.face);
    const history=rays(f.face,90,100,42,'rays');nowMark(f.face,142);
    const coreGroup=svg('g',{class:'cores'},f.face);let n=-1,arcs=[];
    const a=stat('Recent peak'),b=stat('Busiest core');f.stats.append(a.root,b.root);
    return {nodes:[f.top,f.orb,f.stats],update(m){
      big.update(m.cpu);set(sub,(m.cores??'—')+' cores');
      const v=D.buckets(m.history,s=>s.cpu,90);history(v);
      const cores=Array.isArray(m.perCore)?m.perCore:[];
      if(cores.length!==n){n=cores.length;coreGroup.replaceChildren();arcs=cores.map((_,i)=>{
        const gap=Math.min(.06,Math.PI/n/3),a0=i/n*2*Math.PI+gap,a1=(i+1)/n*2*Math.PI-gap;
        svg('path',{d:D.arc(C,C,82,a0,a1),class:'track'},coreGroup);return {fill:svg('path',{class:'fill'},coreGroup),a0,a1};
      })}
      cores.forEach((c,i)=>{const {fill,a0,a1}=arcs[i];attr(fill,'d',D.finite(c)&&c>0?D.arc(C,C,82,a0,a0+(a1-a0)*D.clamp(c)/100):'')});
      set(a.v,D.text(D.percent(D.peak(m.history,'cpu'))));
      const busiest=cores.reduce((best,c,i)=>D.finite(c)&&(best<0||c>cores[best])?i:best,-1);
      set(b.v,busiest<0?'—':'#'+(busiest+1)+' · '+D.text(D.percent(cores[busiest])));
    }};
  },
  gpu(tile){
    const f=orbFrame('gpu',''),big=pctNum(tile,'gpu','sx-big');f.center.append(big.root);
    // The zero line sits just outside the disc behind the number, so a quiet GPU still draws.
    for(const t of [0,.25,.5,.75,1])svg('circle',{cx:C,cy:C,r:(R0+(140-R0)*t).toFixed(1),class:t===1?'hair':'hair dotted'},f.face);
    const shape=svg('polygon',{class:'radar'},f.face),dot=svg('circle',{r:6,class:'head'},f.face),scale=svg('text',{x:C+8,y:20,class:'scale'},f.face);
    nowMark(f.face,140);svg('circle',{cx:C,cy:C,r:R0-6,class:'disc'},f.face);
    const a=stat('Recent peak'),b=stat('Scale');f.stats.append(a.root,b.root);
    return {nodes:[f.top,f.orb,f.stats],update(m){
      big.update(m.gpu);set(f.note,m.extra?.gpuName||'');
      const p=D.peak(m.history,'gpu'),max=D.quarterScale(p),vals=D.carry(D.buckets(m.history,s=>s.gpu,90));
      const r=v=>R0+(140-R0)*D.clamp((D.finite(v)?v:0)/max*100)/100;
      attr(shape,'points',vals.map((v,i)=>D.polar(C,C,r(v),(i+1)/90*2*Math.PI).join(',')).join(' '));
      const [x,y]=D.polar(C,C,r(m.gpu),0);attr(dot,'cx',x);attr(dot,'cy',y);dot.style.display=D.finite(m.gpu)?'':'none';
      set(scale,max+'%');set(a.v,D.text(D.percent(p)));set(b.v,'0–'+max+'%');
    }};
  },
  memory(tile){
    const f=orbFrame('memory','outer ring = swap'),big=gibNum(tile,'memory','sx-big'),sub=el('small');f.center.append(big.root,sub);
    const keys=['wired','app','compressed','free'],paths=keys.map(k=>svg('path',{class:'seg '+k},f.face));
    svg('circle',{cx:C,cy:C,r:136,class:'hair'},f.face);const swap=svg('path',{class:'swap'},f.face);
    f.stats.classList.add('list');const rows=Object.fromEntries([['wired','Wired'],['app',app.word],['compressed','Compressed'],['swap','Swap']].map(([k,l])=>{const r=legendRow(l,k);f.stats.append(r.root);return [k,r]}));
    return {nodes:[f.top,f.orb,f.stats],update(m){
      const p=D.memoryParts(m);big.update(p.used);set(sub,'of '+D.text(D.gib(p.total)));
      let a=0;keys.forEach((k,i)=>{const share=p.total&&D.finite(p[k])?p[k]/p.total*2*Math.PI:0;attr(paths[i],'d',share>.08?D.arc(C,C,112,a+.035,a+share-.035):'');a+=share});
      attr(swap,'d',p.total&&p.swap>0?D.arc(C,C,136,0,Math.min(1,p.swap/p.total)*2*Math.PI):'');
      for(const k of ['wired','app','compressed','swap']){rows[k].root.hidden=!D.finite(p[k]);set(rows[k].v,D.gib(p[k]).number)}
    }};
  },
  disk(tile){
    const f=orbFrame('disk','outer ring = this volume'),big=bytesNum(tile,'disk','sx-big'),sub=el('small','','free');f.center.append(big.root,sub);
    const rings=[0,1,2].map(i=>({track:svg('circle',{cx:C,cy:C,r:132-i*30,class:'track'},f.face),fill:svg('path',{class:'fill'+(i?' other':'')},f.face)}));
    f.stats.classList.add('list');let signature='',rows=[];
    return {nodes:[f.top,f.orb,f.stats],update(m,slot){
      const {selected:v,all}=D.diskView(m,slot.volume),shown=all.slice(0,3);big.update(v?.free);
      rings.forEach((r,i)=>{const x=shown[i];r.track.style.display=r.fill.style.display=x?'':'none';
        if(x){attr(r.fill,'d',D.arc(C,C,132-i*30,0,D.clamp(x.pct)/100*2*Math.PI));r.fill.classList.toggle('warn',x.pct>90)}});
      const sig=shown.map(x=>x.mount).join('|');
      if(sig!==signature){signature=sig;rows=shown.map((x,i)=>legendRow(x.name,i?'other':'this'));f.stats.replaceChildren(...rows.map(r=>r.root))}
      shown.forEach((x,i)=>{set(rows[i].v,D.text(D.percent(x.pct)));rows[i].root.classList.toggle('warn',x.pct>90)});
    }};
  },
  network(tile){
    const f=orbFrame('network','90 s · now ↑'),down=rateNum(tile,'rx','sx-rate rx'),up=rateNum(tile,'tx','sx-rate tx');
    down.root.prepend(el('i','','↓'));up.root.prepend(el('i','','↑'));f.center.append(down.root,up.root);
    svg('circle',{cx:C,cy:C,r:94,class:'hair strong'},f.face);
    const out=rays(f.face,90,98,46,'rays rx'),inn=rays(f.face,90,90,22,'rays tx',-1);nowMark(f.face,144);
    const a=stat('Peak down'),b=stat('Peak up');a.root.classList.add('rx');b.root.classList.add('tx');f.stats.append(a.root,b.root);
    return {nodes:[f.top,f.orb,f.stats],update(m){
      down.update(m.rx);up.update(m.tx);
      const rx=D.buckets(m.history,s=>s.rx,90),tx=D.buckets(m.history,s=>s.tx,90);
      rx.max=Math.max(1,...rx.filter(D.finite));tx.max=Math.max(1,...tx.filter(D.finite));out(rx);inn(tx);
      set(a.v,D.text(D.rate(D.peak(m.history,'rx'))));set(b.v,D.text(D.rate(D.peak(m.history,'tx'))));
    }};
  },
};

/* ---------------- Console: monospace telemetry ---------------- */
function bar(name){
  const root=el('div','sx-bar'),right=el('span');root.append(el('b','',name),el('hr'),right);return {root,right};
}
function consoleStatus(node,m,warn){
  const on=D.isLive(m);set(node,warn||(on?'● ok':'○ paused'));node.className=warn?'warn':on?'ok':'';
}
function kv(label){const d=el('div','sx-kv'),v=el('b');d.append(el('span','',label),v);return {root:d,v}}
const consoleView={
  cpu(tile){
    const b=bar('cpu'),big=pctNum(tile,'cpu','sx-big'),word=el('span','sx-word','load'),line=el('div','sx-line');line.append(big.root,word);
    const note=el('div','sx-note sx-more'),hist=blocks(30,8,'Total CPU load over the last 90 seconds'),cores=el('div','sx-rows sx-more');
    let n=-1,rows=[];
    return {nodes:[b.root,line,note,hist.root,cores],update(m){
      consoleStatus(b.right,m);big.update(m.cpu);
      set(note,'peak '+D.text(D.percent(D.peak(m.history,'cpu')))+' · '+(m.cores??'—')+' cores');
      hist.update(D.buckets(m.history,s=>s.cpu,30));
      const pc=Array.isArray(m.perCore)?m.perCore:[];
      if(pc.length!==n){n=pc.length;rows=pc.map((_,i)=>{const r=el('div','sx-core'),s=segments(20,'sx-hbar'),v=el('b');r.append(el('span','',String(i+1).padStart(2,'0')),s.root,v);return {r,s,v}});cores.replaceChildren(...rows.map(x=>x.r))}
      pc.forEach((c,i)=>{rows[i].s.update(c);set(rows[i].v,D.finite(c)?String(Math.round(c)):'—')});
    }};
  },
  gpu(tile){
    const b=bar('gpu'),big=pctNum(tile,'gpu','sx-big'),line=el('div','sx-line');line.append(big.root,el('span','sx-word','busy'));
    const note=el('div','sx-note'),hist=blocks(30,12,'GPU activity over the last 90 seconds'),t=ticks('−90 s','now');t.classList.add('sx-more');
    const peak=kv('peak'),floor=kv('idle floor'),facts=el('div','sx-facts sx-more');facts.append(peak.root,floor.root);
    return {nodes:[b.root,line,note,hist.root,t,facts],update(m){
      consoleStatus(b.right,m);big.update(m.gpu);set(note,'device '+String(m.extra?.gpuName||'unknown').toLowerCase());
      hist.update(D.buckets(m.history,s=>s.gpu,30));
      const vals=(m.history||[]).map(s=>s.gpu).filter(D.finite);
      set(peak.v,vals.length?D.text(D.percent(Math.max(...vals))):'—');set(floor.v,vals.length?D.text(D.percent(Math.min(...vals))):'—');
    }};
  },
  memory(tile){
    const b=bar('mem'),big=gibNum(tile,'memory','sx-big'),line=el('div','sx-line');line.append(big.root,el('span','sx-word','used'));
    const note=el('div','sx-note sx-more'),map=el('div','sx-map'),cells=Array.from({length:128},()=>{const c=el('span');map.append(c);return c});
    const rows=Object.fromEntries([['wired','W wired'],['app',app.letter+' '+app.word.toLowerCase()],['compressed','C compressed'],['swap','swap']].map(([k,l])=>{const r=kv(l);r.root.classList.add(k);return [k,r]}));
    const facts=el('div','sx-facts sx-more');facts.append(...Object.values(rows).map(r=>r.root));
    map.classList.add('sx-more');const mini=segments(40,'sx-hbar wide sx-mini');
    return {nodes:[b.root,line,note,map,mini.root,facts],update(m){
      const p=D.memoryParts(m);set(b.right,D.text(D.gib(p.total)));big.update(p.used);mini.update(p.total?100*p.used/p.total:null);
      set(note,p.total?'1 cell = '+D.text(D.gib(p.total/128)):'');
      const per=p.total?p.total/128:0,marks=[];
      if(per){for(const [k,ch] of [['wired','W'],['app',app.letter],['compressed','C']])for(let i=0;i<Math.round((p[k]||0)/per);i++)marks.push([ch,k])}
      cells.forEach((c,i)=>{const [ch,k]=marks[i]||['·','free'];set(c,ch);if(c.className!==k)c.className=k});
      for(const k of Object.keys(rows)){rows[k].root.hidden=!D.finite(p[k]);set(rows[k].v,D.text(D.gib(p[k])))}
    }};
  },
  disk(tile){
    const b=bar('df'),big=bytesNum(tile,'disk','sx-big'),line=el('div','sx-line');line.append(big.root,el('span','sx-word','free'));
    const note=el('div','sx-note sx-more'),meter=segments(40,'sx-hbar wide'),table=el('div','sx-table sx-more');let signature='',rows=[];
    return {nodes:[b.root,line,note,meter.root,table],update(m,slot){
      const {selected:v,all}=D.diskView(m,slot.volume);big.update(v?.free);
      const warn=v?.pct>90;consoleStatus(b.right,m,warn?'▲ '+D.text(D.percent(v.pct)):null);meter.update(v?.pct,warn);
      set(note,v?v.name.toLowerCase()+' · '+D.text(D.bytes(v.total)):'no volume');
      const sig=all.map(x=>x.mount).join('|');
      if(sig!==signature){signature=sig;rows=all.map((x,i)=>{const r=el('div','sx-vol'+(i?'':' selected')),head=el('div'),free=el('b'),use=el('em'),s=segments(40,'sx-hbar wide');
        head.append(el('span','',(i?'':'▸ ')+x.name.toLowerCase()),free,use);r.append(head,s.root);return {r,free,use,s}});table.replaceChildren(...rows.map(x=>x.r))}
      all.forEach((x,i)=>{const w=x.pct>90;set(rows[i].free,D.text(D.bytes(x.free)));set(rows[i].use,D.text(D.percent(x.pct)));rows[i].use.classList.toggle('warn',w);rows[i].s.update(x.pct,w)});
    }};
  },
  network(tile){
    const b=bar('net'),down=rateNum(tile,'rx','sx-big rx'),up=rateNum(tile,'tx','sx-big tx');
    const rxLabel=el('div','sx-note','rx ↓'),txLabel=el('div','sx-note sx-more','tx ↑');
    const rx=blocks(45,7,'Download over the last 90 seconds'),tx=blocks(45,7,'Upload over the last 90 seconds');rx.root.classList.add('rx');tx.root.classList.add('tx');
    const txGroup=el('div','sx-pair sx-more');txGroup.append(txLabel,up.root,tx.root);
    const foot=el('div','sx-note sx-more sx-ends');foot.append(el('span','','scale: own peak'),el('span','','−90 s → now'));
    return {nodes:[b.root,rxLabel,down.root,rx.root,txGroup,foot],update(m){
      consoleStatus(b.right,m);down.update(m.rx);up.update(m.tx);
      const r=D.buckets(m.history,s=>s.rx,45),t=D.buckets(m.history,s=>s.tx,45);
      rx.update(r,Math.max(1,...r.filter(D.finite)));tx.update(t,Math.max(1,...t.filter(D.finite)));
    }};
  },
};

const styles={family,orbit,console:consoleView};
// The tile's root for this kind and the placement's chosen look, built once.
export function systemView(kind,m,tile){
  const style=D.styleOf(tile.slot),key=kind+':'+style;
  // Per-core history is recorded from every sample, whatever the refresh rate.
  if(kind==='cpu')D.recordCores(tile.cores??={},m,90);
  const now=Date.now();
  if(tile.system?.key!==key){
    const view=styles[style][kind](tile),root=el('div','sysw sx-'+style);
    root.dataset.kind=kind;root.append(...view.nodes);
    tile.system={key,root,update:view.update,painted:0};
  }else if(!D.due(tile.system.painted,now,D.refreshOf(tile.slot)))return tile.system.root;
  // A view drawn before the first sample isn't painted yet: that sample shows at once.
  tile.system.painted=m?.history?.length?now:0;
  tile.system.update(D.settled(m||{},D.refreshOf(tile.slot)),tile.slot);
  return tile.system.root;
}
