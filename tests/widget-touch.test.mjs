import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import vm from 'node:vm';

test('HID hits the iframe control in widget coordinates and drags its scroll pane',async()=>{
  const source=await readFile(new URL('../ui/touch.js',import.meta.url),'utf8');
  let clicked=0,scrolled=0;
  const events=[];
  class Event {constructor(type, options){this.type=type;Object.assign(this,options)}}
  const widgetWindow={MouseEvent:Event,PointerEvent:Event,getComputedStyle:()=>({overflowY:'auto',overflowX:'hidden'})};
  const button={tagName:'BUTTON',classList:{add(){},remove(){}},isConnected:true,
    scrollHeight:400,clientHeight:120,scrollBy:o=>{assert.equal(o.behavior,'instant');scrolled+=o.top??0},
    closest:selector=>selector.startsWith('input')?null:button,
    dispatchEvent:event=>events.push(event),click:()=>clicked++};
  const widget={defaultView:widgetWindow,elementFromPoint:(x,y)=>x>=0&&y>=0?button:null};
  button.ownerDocument=widget;
  const frame={tagName:'IFRAME',contentDocument:widget,offsetWidth:800,offsetHeight:200,clientLeft:0,clientTop:0,
    getBoundingClientRect:()=>({left:100,top:50,width:800,height:200})};
  const window={addEventListener(){},dispatchEvent(){}};
  vm.runInNewContext(source,{window,document:{elementFromPoint:()=>frame},CustomEvent:Event});
  window.__edgeTouch('down',135,93);window.__edgeTouch('up',135,93);
  assert.equal(clicked,1);assert.deepEqual(events.map(e=>[e.type,e.clientX,e.clientY]),[
    ['pointerdown',35,43],['pointerup',35,43],['mousedown',35,43],['mouseup',35,43],
  ]);
  window.__edgeTouch('down',135,160);window.__edgeTouch('move',135,110);window.__edgeTouch('up',135,110);
  assert.equal(scrolled,50);assert.equal(clicked,1);
});

test('physical report sequences page in both directions inside widgets while preserving scroll and taps',async()=>{
  const script=await readFile(new URL('../ui/touch.js',import.meta.url),'utf8');
  class Event{constructor(type,options){this.type=type;Object.assign(this,options)}}
  const pages=[],pointers=[];let clicks=0,pickers=0,modal=false;
  const button={tagName:'BUTTON',isConnected:true,classList:{add(){},remove(){}},closest:q=>q.startsWith('input')?null:button,
    dispatchEvent:e=>pointers.push(e.type),click:()=>clicks++,scrollWidth:100,clientWidth:100,scrollLeft:0,
    scrollBy(o){assert.equal(o.behavior,'instant');this.scrollLeft+=o.left??0}};
  const widget={elementFromPoint:()=>button,querySelector:()=>modal,defaultView:{PointerEvent:Event,MouseEvent:Event,getComputedStyle:()=>({overflowX:'auto',overflowY:'auto'})}};
  button.ownerDocument=widget;
  const frame={tagName:'IFRAME',contentDocument:widget,offsetWidth:2560,offsetHeight:720,clientLeft:0,clientTop:0,
    getBoundingClientRect:()=>({left:0,top:0,width:2560,height:720})};
  const win={innerWidth:2560,innerHeight:720,addEventListener(){},dispatchEvent:e=>{if(e.type==='edgepageswipe')pages.push(e.detail);if(e.type==='edgepagepicker')pickers++}};
  vm.runInNewContext(script,{window:win,document:{elementFromPoint:()=>frame},CustomEvent:Event});
  function drag(x1,y1,x2,y2){win.__edgeTouch('down',x1,y1);win.__edgeTouch('move',(x1+x2)/2,(y1+y2)/2);win.__edgeTouch('up',x2,y2)}
  drag(1400,240,1100,250);drag(800,250,1090,210);
  assert.deepEqual(pages,[1,-1]);assert.equal(clicks,0);assert.equal(pointers.filter(e=>e==='pointercancel').length,2);
  drag(500,240,525,450);drag(500,240,525,244);assert.equal(pages.length,2);
  button.scrollWidth=500;button.scrollLeft=60;drag(500,250,320,245);
  assert.equal(button.scrollLeft,150);assert.equal(pages.length,2);
  drag(2545,240,2310,240);assert.deepEqual(pages,[1,-1,1]);assert.equal(button.scrollLeft,150);
  button.scrollLeft=400;drag(500,240,330,240);assert.equal(pages.length,4);
  modal=true;drag(2540,240,2200,240);assert.equal(pages.length,4);modal=false;
  drag(600,240,600,240);assert.equal(clicks,1);
  // A mapped widget button at the bezel takes its own tap, even at the picker location.
  drag(5,360,7,362);assert.equal(clicks,2);assert.equal(pickers,0);
  drag(4,360,240,360);assert.equal(clicks,2);assert.equal(pages.at(-1),-1);assert.equal(pickers,0);
});

test('a package view scrolls with the finger by touch, even when its CSS asks for smooth scrolling',async()=>{
  const script=await readFile(new URL('../ui/package-sdk.js',import.meta.url),'utf8');
  class Event{constructor(type,options){this.type=type;Object.assign(this,options)}}
  const listeners=new Map(),calls=[];
  const host={postMessage(){}};
  // A guide list styled scroll-behavior:smooth, as a plugin might have it.
  const list={tagName:'DIV',scrollTop:0,scrollHeight:4000,clientHeight:600,scrollWidth:800,clientWidth:800,
    closest:()=>null,dispatchEvent(){},parentElement:null,
    scrollBy(o){calls.push(o);if(o.behavior!=='instant')return;this.scrollTop+=o.top??0}};
  const window={parent:host,addEventListener:(name,cb)=>listeners.set(name,cb),dispatchEvent(){}};
  const document={documentElement:{dataset:{},style:{setProperty(){}}},addEventListener(){},querySelector:()=>null,elementFromPoint:()=>list};
  vm.runInNewContext(script,{window,document,Event,PointerEvent:Event,MouseEvent:Event,setTimeout,
    getComputedStyle:()=>({overflowY:'auto',overflowX:'hidden',scrollBehavior:'smooth'})});
  const touch=(kind,x,y)=>listeners.get('message')({source:host,data:{dashledge:1,type:'touch',kind,x,y}});
  touch('down',400,500);for(let y=480;y>=200;y-=20)touch('move',400,y);touch('up',400,200);
  assert.equal(list.scrollTop,300,'the list moved exactly as far as the finger');
  assert.ok(calls.length>=10&&calls.every(o=>o.behavior==='instant'&&o.left===undefined));
});

test('a slider in a scrolling list waits for the finger: sideways sets it, up or down scrolls, and it never turns the page',async()=>{
  const script=await readFile(new URL('../ui/package-sdk.js',import.meta.url),'utf8');
  class Event{constructor(type,options){this.type=type;Object.assign(this,options)}}
  const listeners=new Map(),sent=[];
  const host={postMessage(m){sent.push(m)}};
  const list={tagName:'DIV',scrollTop:0,scrollHeight:4000,clientHeight:600,scrollWidth:800,clientWidth:800,
    parentElement:null,closest:()=>null,dispatchEvent(){},
    scrollBy(o){this.scrollTop+=o.top??0}};
  const events=[];
  const range={tagName:'INPUT',type:'range',min:'0',max:'100',step:'1',value:'50',disabled:false,isConnected:true,
    parentElement:list,classList:{add(){},remove(){}},
    matches:s=>s.includes('type=range'),closest(s){return s.includes('input')?this:null},
    getBoundingClientRect:()=>({left:100,width:400,top:0,height:40}),
    dispatchEvent(e){events.push([e.type,Number(this.value)])}};
  const window={parent:host,addEventListener:(name,cb)=>listeners.set(name,cb),dispatchEvent(){}};
  const document={documentElement:{dataset:{},style:{setProperty(){}}},addEventListener(){},querySelector:()=>null,elementFromPoint:()=>range};
  vm.runInNewContext(script,{window,document,Event,PointerEvent:Event,MouseEvent:Event,setTimeout,
    getComputedStyle:node=>node===list?{overflowY:'auto',overflowX:'hidden'}:{overflowY:'visible',overflowX:'visible'}});
  const touch=(kind,x,y)=>listeners.get('message')({source:host,data:{dashledge:1,type:'touch',kind,x,y}});
  const gestures=()=>sent.filter(m=>m?.type==='gesture');

  // Up and down over the slider scrolls the list and leaves the value alone.
  touch('down',300,500);
  assert.deepEqual(events,[],'nothing happens until the finger shows a direction');
  for(let y=480;y>=300;y-=20)touch('move',300,y);touch('up',300,300);
  assert.deepEqual(events.filter(e=>e[0]==='input'||e[0]==='change'),[]);assert.ok(list.scrollTop>150);

  // A sideways drag sets the value as it goes, commits once, and keeps the page.
  sent.length=0;
  touch('down',300,500);for(let x=320;x<=400;x+=20)touch('move',x,502);touch('up',400,502);
  assert.equal(range.value,75);
  assert.deepEqual(events.filter(e=>e[0]==='change'),[['change',75]]);
  assert.ok(gestures().length&&gestures().every(m=>m.page===false),'a slider drag never turns the page');

  // A tap sets it where it lands and commits.
  events.length=0;
  touch('down',200,500);touch('up',200,500);
  assert.deepEqual(events,[['input',25],['change',25]]);
});

test('a slider outside a scrolling list follows the finger from the first touch',async()=>{
  const script=await readFile(new URL('../ui/package-sdk.js',import.meta.url),'utf8');
  class Event{constructor(type,options){this.type=type;Object.assign(this,options)}}
  const listeners=new Map(),events=[];
  const host={postMessage(){}};
  const range={tagName:'INPUT',type:'range',min:'0',max:'100',step:'1',value:'50',disabled:false,isConnected:true,
    parentElement:null,classList:{add(){},remove(){}},
    matches:s=>s.includes('type=range'),closest(s){return s.includes('input')?this:null},
    getBoundingClientRect:()=>({left:100,width:400,top:0,height:40}),
    dispatchEvent(e){events.push([e.type,Number(this.value)])}};
  const window={parent:host,addEventListener:(name,cb)=>listeners.set(name,cb),dispatchEvent(){}};
  const document={documentElement:{dataset:{},style:{setProperty(){}}},addEventListener(){},querySelector:()=>null,elementFromPoint:()=>range};
  vm.runInNewContext(script,{window,document,Event,PointerEvent:Event,MouseEvent:Event,setTimeout,
    getComputedStyle:()=>({overflowY:'visible',overflowX:'visible'})});
  const touch=(kind,x,y)=>listeners.get('message')({source:host,data:{dashledge:1,type:'touch',kind,x,y}});
  touch('down',500,20);
  assert.deepEqual(events,[['input',100]]);
  touch('move',300,60);touch('up',300,60);
  assert.deepEqual(events.slice(1),[['input',50],['input',50],['change',50]]);
});

// Windows delivers touch itself, as trusted pointer events, and the browser would claim a
// drag as its own pan. The page turns the pan off, scrolls with the finger itself, and
// learns from Rust which package frame a finger came down on.
test('system touch: no browser pan, the finger scrolls, a tapped field asks for the window, and a tap marks its package frame',async()=>{
  const source=await readFile(new URL('../ui/touch.js',import.meta.url),'utf8');
  class Event{constructor(type,options){this.type=type;Object.assign(this,options)}}
  const listeners={},appended=[],invoked=[];
  const list={tagName:'DIV',scrollTop:0,scrollHeight:900,clientHeight:300,scrollWidth:100,clientWidth:100,parentElement:null,
    closest:()=>null,scrollBy(o){assert.equal(o.behavior,'instant');this.scrollTop+=o.top??0}};
  const field={tagName:'INPUT',parentElement:list,closest:q=>q.includes('input')?field:null,focused:0,focus(){this.focused++}};
  const packageFrame={tagName:'IFRAME',dataset:{packageFrame:'weather'}};
  let under=list;
  const doc={addEventListener:(type,cb)=>{listeners[type]=cb},createElement:()=>({dataset:{},textContent:''}),
    head:{append:node=>appended.push(node)},querySelector:()=>null,elementFromPoint:()=>under,
    defaultView:{getComputedStyle:node=>({overflowY:node===list?'auto':'visible',overflowX:'hidden'})}};
  list.ownerDocument=field.ownerDocument=doc;
  const win={innerWidth:1920,innerHeight:540,addEventListener(){},dispatchEvent(){},
    __TAURI__:{core:{invoke:command=>{invoked.push(command);return Promise.resolve()}}}};
  vm.runInNewContext(source,{window:win,document:doc,CustomEvent:Event});
  assert.equal(appended.length,1);assert.match(appended[0].textContent,/touch-action:none!important/);
  const at=(target,x,y,pointerType='touch')=>({isTrusted:true,isPrimary:true,button:0,pointerId:7,pointerType,target,clientX:x,clientY:y});
  const drag=(target,points,pointerType)=>{listeners.pointerdown(at(target,...points[0],pointerType));
    for(const p of points.slice(1))listeners.pointermove(at(target,...p,pointerType));listeners.pointerup(at(target,...points.at(-1),pointerType))};
  drag(list,[[500,400],[500,350],[502,300]]);
  assert.equal(list.scrollTop,100,'the list follows the finger');
  // A mouse drag leaves scrolling to the wheel, as before.
  drag(list,[[500,400],[500,300]],'mouse');assert.equal(list.scrollTop,100);
  drag(field,[[300,200]]);assert.deepEqual(invoked,['focus_window']);assert.equal(field.focused,1);
  drag(field,[[300,200]],'mouse');assert.deepEqual(invoked,['focus_window'],'a mouse click needs no help: it brings the window forward itself');
  // A tap Windows reports over a package frame marks that frame, and only a frame.
  win.__edgeTouched(400,300);assert.equal(packageFrame.__lastTouch,undefined);
  under=packageFrame;const before=Date.now();win.__edgeTouched(400,300);
  assert.ok(packageFrame.__lastTouch>=before);
});

test('in a package view, system touch scrolls with the finger and a tapped field asks the host for the window',async()=>{
  const script=await readFile(new URL('../ui/package-sdk.js',import.meta.url),'utf8');
  class Event{constructor(type,options){this.type=type;Object.assign(this,options)}}
  const listeners=new Map(),sent=[],appended=[];
  const host={postMessage:message=>sent.push(message)};
  const list={tagName:'DIV',scrollTop:0,scrollHeight:4000,clientHeight:600,scrollWidth:800,clientWidth:800,parentElement:null,
    closest:()=>null,scrollBy(o){assert.equal(o.behavior,'instant');this.scrollTop+=o.top??0}};
  const field={tagName:'INPUT',parentElement:list,closest:q=>q.includes('input')?field:null,focused:0,focus(){this.focused++}};
  const window={parent:host,innerWidth:1200,innerHeight:600,addEventListener(){},dispatchEvent(){}};
  const document={documentElement:{dataset:{},style:{setProperty(){}}},head:{append:node=>appended.push(node)},
    createElement:()=>({textContent:''}),addEventListener:(name,cb,capture)=>{if(capture)listeners.set(name,cb)},querySelector:()=>null,elementFromPoint:()=>list};
  vm.runInNewContext(script,{window,document,Event,PointerEvent:Event,MouseEvent:Event,setTimeout,innerWidth:1200,innerHeight:600,
    getComputedStyle:node=>({overflowY:node===list?'auto':'visible',overflowX:'hidden'})});
  assert.ok(appended.some(node=>/touch-action:none!important/.test(node.textContent)));
  const at=(target,x,y,pointerType='touch')=>({isTrusted:true,isPrimary:true,button:0,pointerId:3,pointerType,target,clientX:x,clientY:y});
  listeners.get('pointerdown')(at(list,600,500));
  for(const y of [470,420,380])listeners.get('pointermove')(at(list,600,y));
  listeners.get('pointerup')(at(list,600,380));
  assert.equal(list.scrollTop,120,'the list follows the finger');
  listeners.get('pointerdown')(at(field,300,100));listeners.get('pointerup')(at(field,300,100));
  assert.ok(sent.some(message=>message.type==='focus-window'));
  assert.equal(field.focused,1,'the tap itself left the field unfocused');
});

test('a finger whose lift never arrives leaves nothing pressed after the next touch',async()=>{
  const source=await readFile(new URL('../ui/touch.js',import.meta.url),'utf8');
  class Event{constructor(type,options){this.type=type;Object.assign(this,options)}}
  const make=()=>{const classes=new Set();return {tagName:'BUTTON',classes,classList:{add:c=>classes.add(c),remove:c=>classes.delete(c)},isConnected:true,
    closest(q){return q.startsWith('input')||q.startsWith('[')?null:this},dispatchEvent(){},click(){}}};
  const a=make(),b=make(),view={PointerEvent:Event,MouseEvent:Event,getComputedStyle:()=>({overflowX:'hidden',overflowY:'hidden'})};
  const doc={elementFromPoint:x=>x<100?a:b,querySelector:()=>null,defaultView:view};
  a.ownerDocument=b.ownerDocument=doc;
  const win={innerWidth:2560,innerHeight:720,addEventListener(){},dispatchEvent(){}};
  vm.runInNewContext(source,{window:win,document:doc,CustomEvent:Event});
  win.__edgeTouch('down',50,50);assert.ok(a.classes.has('edge-pressed'));
  // The panel was unplugged here: no 'up'.
  win.__edgeTouch('down',500,50);win.__edgeTouch('up',500,50);
  assert.ok(!a.classes.has('edge-pressed'));assert.ok(!b.classes.has('edge-pressed'));
});
