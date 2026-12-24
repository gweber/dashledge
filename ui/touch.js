// The Edge sends coordinates in logical window pixels. A swipe belongs to the
// document where it started, including the original widget inside a layout tile.
(() => {
  const slop = 12;
  let gesture;

  function local(frame, x, y) {
    const rect = frame.getBoundingClientRect();
    return [(x - rect.left) * frame.offsetWidth / rect.width - frame.clientLeft,
      (y - rect.top) * frame.offsetHeight / rect.height - frame.clientTop];
  }
  function hit(x, y) {
    let doc = document, target = doc.elementFromPoint(x, y);
    while (target?.tagName === 'IFRAME' && target.contentDocument) {
      [x, y] = local(target, x, y);
      doc = target.contentDocument;
      target = doc.elementFromPoint(x, y);
    }
    // A sandboxed package frame can't be reached into: its own SDK replays the touch.
    const remote = target?.tagName === 'IFRAME' && target.dataset.packageFrame ? target : null;
    return {doc, target, x, y, remote};
  }
  // Map root coordinates into a frame, through any same-origin frames around it.
  function toFrame(frame, x, y) {
    const chain = [];
    for (let f = frame; f; f = f.ownerDocument === document ? null : f.ownerDocument.defaultView.frameElement) chain.unshift(f);
    for (const f of chain) [x, y] = local(f, x, y);
    return [x, y];
  }
  function forward(frame, message) {
    // The bridge lets a view turn pages or focus the window only right after a real touch.
    frame.__lastTouch = Date.now();
    frame.contentWindow?.postMessage({dashledge: 1, type: 'touch', ...message}, '*');
  }
  function scroller(target, axis) {
    for (let node = target; node; node = node.parentElement) {
      const style = node.ownerDocument.defaultView.getComputedStyle(node);
      const vertical = axis === 'y';
      if (/(auto|scroll)/.test(vertical ? style.overflowY : style.overflowX) &&
          (vertical ? node.scrollHeight > node.clientHeight : node.scrollWidth > node.clientWidth)) return node;
    }
  }
  // Choose one owner for the entire gesture. Swiping a scrollable carousel
  // moves its content. Either bezel, or an outward drag at its end, changes page.
  function begin(point,x,y){
    const scrollX=scroller(point.target,'x');
    return {point,x,y,lastX:x,lastY:y,scrollX,scrollY:scroller(point.target,'y'),
      left:scrollX?.scrollLeft||0,max:scrollX?scrollX.scrollWidth-scrollX.clientWidth:0,
      bezel:x<=24||x>=window.innerWidth-24,home:homeStrip(x,y),
      blocked:point.target?.closest('input,textarea,select,[contenteditable=true]')||
        point.doc.querySelector?.('dialog[open]')||document.querySelector?.('dialog[open]')};
  }
  function track(g,x,y){
    const dx=x-g.x,dy=y-g.y;
    const tolerance=g.pressed?.matches?.('.sp-controls button') ? Math.min(24,g.pressed.clientWidth/3) : slop;
    if(!g.axis&&Math.hypot(dx,dy)>tolerance){
      g.axis=Math.abs(dx)>Math.abs(dy)?'x':'y';
      g.pressed?.classList.remove('edge-pressed');
      const room=dx<0?g.left<g.max-1:g.left>1;
      g.page=g.axis==='x'&&!g.blocked&&(g.bezel||!g.scrollX||!room);
      g.lift=g.axis==='y'&&dy<0&&g.home&&!g.blocked;
    }
  }
  // The bottom middle of the display is the home strip: a swipe up from it opens the
  // page selector, whatever widget lies under the finger.
  function homeStrip(x,y){
    const w=window.innerWidth||0,h=window.innerHeight||0;
    if(!w||!h)return false;
    return y>=h-Math.max(24,h*.06)&&Math.abs(x-w/2)<=w/6;
  }
  function lifted(g,x,y){
    const rise=g.y-y;
    return !!g.lift&&rise>=Math.max(40,(window.innerHeight||540)*.08)&&rise>=Math.abs(x-g.x)*1.2;
  }
  function openSelector(){window.dispatchEvent(new CustomEvent('edgepagepicker'))}
  // A package view reports a mouse drag in its own coordinates; the host knows where the frame sits.
  window.__edgeLift=(x0,y0,x1,y1)=>{
    if(document.querySelector?.('dialog[open]'))return false;
    const g={x:x0,y:y0,lift:homeStrip(x0,y0)};
    if(!lifted(g,x1,y1))return false;
    openSelector();return true;
  };
  function direction(g,x,y){
    const dx=x-g.x;
    const threshold=Math.max(48,Math.min(96,(window.innerWidth||1280)*0.05));
    if(!g.page||Math.abs(dx)<threshold||Math.abs(dx)<Math.abs(y-g.y)*1.4)return 0;
    return dx<0?1:-1;
  }
  function turn(step){window.dispatchEvent(new CustomEvent('edgepageswipe',{detail:step}))}
  function blankEdge(point,x,y){
    if(x>14||Math.abs(y-window.innerHeight/2)>30)return false;
    // The picker has no transparent hit surface over the widget. Only unclaimed
    // page background in this small region handles a tap.
    if(point.target?.closest('button,a,label,summary,[role=button],input,textarea,select,[tabindex],[contenteditable=true]'))return false;
    if(point.doc!==document && !['BODY','HTML','MAIN'].includes(point.target?.tagName))return false;
    return !point.doc.querySelector?.('dialog[open]')&&!document.querySelector?.('dialog[open]');
  }
  function pointer(type, point) {
    const win = point.doc.defaultView;
    point.target?.dispatchEvent(new win.PointerEvent(type, {
      bubbles:true, cancelable:true, pointerId:1, pointerType:'touch', isPrimary:true,
      clientX:point.x, clientY:point.y, buttons:type === 'pointerdown' ? 1 : 0,
    }));
  }
  // Synthetic HID pointer events do not run the browser's native range drag.
  function rangeTouch(range,x,commit){
    const rect=range.getBoundingClientRect();
    const [left]=rootPoint(range.ownerDocument,rect.left,rect.top);
    const [right]=rootPoint(range.ownerDocument,rect.right,rect.top);
    if(right<=left)return;
    const fraction=Math.min(1,Math.max(0,(x-left)/(right-left)));
    const min=Number(range.min),max=Number(range.max),step=Number(range.step)||1;
    range.value=min+Math.round(fraction*(max-min)/step)*step;
    const Event=range.ownerDocument.defaultView.Event;
    range.dispatchEvent(new Event('input',{bubbles:true}));
    if(commit)range.dispatchEvent(new Event('change',{bubbles:true}));
  }
  function webTouch(g,kind,x,y){
    const page=g.web;
    track(g,x,y);
    // After a double tap, a drag belongs to what was tapped: a map pans, a chart selects.
    if(page.direct&&g.axis){
      if(!g.dragging){g.dragging=true;page.drag('start',g.x,g.y)}
      page.drag(kind==='up'?'end':'move',x,y);
      if(kind==='up')gesture=null;
      return;
    }
    g.page=g.axis==='x'&&!g.blocked;
    if(kind==='move'){
      if(g.axis==='y'&&!g.lift)page.scroll(x,y,0,g.lastY-y);
      g.lastX=x;g.lastY=y;
      return;
    }
    gesture=null;
    const step=direction(g,x,y);
    if(step)turn(step);
    else if(lifted(g,x,y))openSelector();
    else if(!g.axis)page.tap(x,y);
  }
  // The panel can go away under a finger (unplugged, direct touch turned off), so its lift
  // never arrives. The next touch lets go of what that finger held: a control left pressed
  // would stay highlighted, and the dashboard doesn't redraw a tile that has one.
  function release(){
    (gesture?.range||gesture?.pressed)?.classList.remove('edge-pressed');
    gesture=null;
  }
  window.__edgeTouch = (kind, x, y) => {
    const point = hit(x,y);
    window.dispatchEvent(new CustomEvent('edgetouch', {detail:{kind,x,y}}));
    // A web page Dashledge lays over a package's frame (`web-views.js`): the page gets the
    // touch, but a sideways swipe still turns Dashledge's page and the home strip still lifts.
    if (kind === 'down') release();
    const page = kind === 'down' && point.remote && window.__webviewAt?.(x,y);
    if (page) {
      gesture = begin(point,x,y);
      gesture.web = page;
      return;
    }
    if (gesture?.web) { webTouch(gesture,kind,x,y); return; }
    if (kind === 'down' && point.remote) {
      gesture = begin(point,x,y);
      gesture.remote = point.remote;
      point.remote.__gestureVerdict = false;
      const [fx, fy] = toFrame(point.remote, x, y);
      forward(point.remote, {kind, x:fx, y:fy, bezel:gesture.bezel});
      return;
    }
    if (kind === 'down') {
      const pressed = point.target?.closest("button,a,label,summary,[role=button],input,textarea");
      pressed?.classList.add('edge-pressed');
      gesture = begin(point,x,y);gesture.pressed=pressed;
      if(pressed?.matches?.('input[type=range][data-edge-range]')&&!pressed.disabled){
        gesture.range=pressed;rangeTouch(pressed,x,false);return;
      }
      pointer('pointerdown',point);
      return;
    }
    const g = gesture;
    if (!g) return;
    if (g.remote) {
      track(g,x,y);
      // The frame reports whether a horizontal drag has content of its own to scroll.
      g.page = g.axis === 'x' && !g.blocked && (g.bezel || g.remote.__gestureVerdict === true);
      const [fx, fy] = toFrame(g.remote, x, y);
      // Once the home strip owns the drag, the view stops seeing it, so nothing in it scrolls.
      if (kind === 'move') { if (!g.lift) forward(g.remote, {kind, x:fx, y:fy}); return; }
      gesture = null;
      const step = direction(g,x,y), lift = !step && lifted(g,x,y);
      const edge = x <= 14 && Math.abs(y - window.innerHeight/2) <= 30;
      forward(g.remote, {kind, x:fx, y:fy, turned:!!step||lift, edge});
      if (step) turn(step);
      else if (lift) openSelector();
      return;
    }
    if(g.range){
      if(g.range.isConnected&&!g.range.disabled)rangeTouch(g.range,x,kind==='up');
      if(kind==='up'){g.range.classList.remove('edge-pressed');gesture=null}
      return;
    }
    track(g,x,y);
    if (kind === 'move') {
      // The content follows the finger whatever the widget's CSS scroll-behavior says: a smooth
      // scroll would restart its animation on every move and trail behind.
      if (g.axis === 'x'&&!g.page) g.scrollX?.scrollBy({left:g.lastX-x,behavior:'instant'});
      if (g.axis === 'y'&&!g.lift) g.scrollY?.scrollBy({top:g.lastY-y,behavior:'instant'});
      g.lastX=x; g.lastY=y;
      return;
    }
    gesture=null;
    g.pressed?.classList.remove('edge-pressed');
    const step=direction(g,x,y);
    if(step){
      pointer('pointercancel',g.point);
      turn(step);
      return;
    }
    if(lifted(g,x,y)){
      pointer('pointercancel',g.point);
      openSelector();
      return;
    }
    // Dispatch the release even if the finger moved outside its iframe (e.g. a poster wall).
    pointer('pointerup',point.doc === g.point.doc ? point : g.point);
    if (g.axis || !point.target?.isConnected || point.doc !== g.point.doc) return;
    const released=point.target.closest("button,a,label,summary,[role=button],input,textarea");
    if(g.pressed!==released)return;
    if(blankEdge(point,x,y)){openSelector();return}
    const field=point.target.closest('input,textarea,[contenteditable=true]');
    if (field) {
      const bridge=window.__TAURI__||window.parent?.__TAURI__;
      bridge?.core?.invoke('focus_window').catch(()=>{});
      field.focus();
    }
    const win=point.doc.defaultView;
    const opts={bubbles:true,cancelable:true,clientX:point.x,clientY:point.y,view:win};
    for (const type of ['mousedown','mouseup']) point.target.dispatchEvent(new win.MouseEvent(type,opts));
    if (typeof point.target.click === 'function') point.target.click();
    else point.target.dispatchEvent(new win.MouseEvent('click',opts));
  };
  // Pointer input in previews and on devices delivering browser events uses
  // the same distance, direction and scroll ownership rules as IOHID input.
  function rootPoint(doc,x,y){
    while(doc!==document){
      const f=doc.defaultView.frameElement;
      if(!f)break;
      const r=f.getBoundingClientRect();
      x=r.left+(x+f.clientLeft)*r.width/f.offsetWidth;
      y=r.top+(y+f.clientTop)*r.height/f.offsetHeight;
      doc=f.ownerDocument;
    }
    return [x,y];
  }
  // Where the system itself delivers touch (Windows, and Linux without direct touch), the
  // browser would claim a drag as its own pan and cancel it, so a swipe would never turn
  // the page. It gets no pan or zoom here; the content follows the finger the way it does
  // under direct touch, and a tap still clicks.
  const NO_PAN='*,*::before,*::after{touch-action:none!important}';
  function noPan(doc){
    if(!doc.createElement||doc.querySelector?.('style[data-edge-touch]'))return;
    const style=doc.createElement('style');style.dataset.edgeTouch='';style.textContent=NO_PAN;
    (doc.head||doc.documentElement)?.append(style);
  }
  // Windows reports where each finger comes down on the Edge, in root page coordinates.
  // A package frame there was really touched, which the bridge needs to know.
  window.__edgeTouched=(x,y)=>{
    const point=hit(x,y);
    if(point.remote)point.remote.__lastTouch=Date.now();
    // A tap on a web page reached it natively; the page may have focused a text field.
    if(point.remote)window.__webviewTapped?.(x,y);
  };
  let browserGesture;
  window.__bindPageSwipe=doc=>{
    let suppressClick=false;
    noPan(doc);
    doc.addEventListener('pointerdown',e=>{
      if(!e.isTrusted||!e.isPrimary||e.button!==0)return;
      suppressClick=false;
      const [x,y]=rootPoint(doc,e.clientX,e.clientY);
      browserGesture=begin({target:e.target,doc},x,y);browserGesture.id=e.pointerId;
    },true);
    doc.addEventListener('pointermove',e=>{
      const g=browserGesture;
      if(!e.isTrusted||g?.id!==e.pointerId)return;
      const [x,y]=rootPoint(doc,e.clientX,e.clientY);
      track(g,x,y);
      // A finger scrolls the content itself, as under direct touch; a mouse leaves it to the wheel.
      if(e.pointerType==='touch'){
        if(g.axis==='x'&&!g.page)g.scrollX?.scrollBy({left:g.lastX-x,behavior:'instant'});
        if(g.axis==='y'&&!g.lift)g.scrollY?.scrollBy({top:g.lastY-y,behavior:'instant'});
        g.lastX=x;g.lastY=y;
      }
    },true);
    doc.addEventListener('pointerup',e=>{
      const g=browserGesture;
      if(!e.isTrusted||!g||g.id!==e.pointerId)return;
      browserGesture=null;
      const [x,y]=rootPoint(doc,e.clientX,e.clientY);track(g,x,y);
      const step=direction(g,x,y);
      if(step){suppressClick=true;turn(step)}
      else if(lifted(g,x,y)){suppressClick=true;openSelector()}
      else if(e.pointerType==='touch'&&!g.axis&&e.target?.closest?.('input,textarea,[contenteditable=true]')){
        // A tapped text field brings the window forward, so a keyboard types into it. The tap
        // didn't focus it, because the window doesn't activate on touch, so focus it here.
        const bridge=window.__TAURI__||window.parent?.__TAURI__;
        bridge?.core?.invoke('focus_window').catch(()=>{});
        e.target.closest('input,textarea,[contenteditable=true]').focus({preventScroll:true});
      }
    },true);
    doc.addEventListener('pointercancel',e=>{if(e.isTrusted)browserGesture=null},true);
    doc.addEventListener('click',e=>{
      if(!e.isTrusted)return;
      if(suppressClick){suppressClick=false;e.preventDefault();e.stopImmediatePropagation();return}
      if(e.detail>0&&blankEdge({target:e.target,doc},...rootPoint(doc,e.clientX,e.clientY))){
        e.preventDefault();e.stopImmediatePropagation();window.dispatchEvent(new CustomEvent('edgepagepicker'));
      }
    },true);
    doc.addEventListener('keydown',e=>{
      if(e.altKey&&e.code==='KeyP'){e.preventDefault();window.dispatchEvent(new CustomEvent('edgepagepicker'))}
    });
  };
  if(document.addEventListener)window.__bindPageSwipe(document);
  window.addEventListener('contextmenu', event => event.preventDefault());
})();
