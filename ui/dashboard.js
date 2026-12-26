import {mountMarkets} from './markets.js';
import {mountPhotos,editPhotos} from './photos.js';
import {mountShortcuts,editShortcuts} from './mac-shortcuts.js';
import {renderSlack} from './slack.js';
import {slackWidgets} from './slack-catalog.js';
import {renderGoogle} from './google-desk.js';
import {renderAppleMusic} from './apple-music.js';
import {renderSpotify} from './spotify.js';
import {mountDmd} from './rundmd/player.js';
import {appendPage,assignWidget,pickWidget,slotsNeedingFix} from './page-actions.js';
import {renderPageCards,cardKeys} from './page-switcher.js';
import {shownGeneral,loadGeneral,onShownGeneral} from './general.js';
import {instrumentKinds,renderInstrument} from './instruments.js';
import {mountOriginal,mountPackage,widgetSources,packageConnections} from './original-widgets.js';
import {titles,layout,readPath,originalKinds} from './model.js';
import {addBundledDmdPage,ensure,state,current,activate,save,invoke,el,button,num} from './common.js';
import {loadPackages,nativeViewport,packageInfo,installedPackages,languagesOf} from './packages.js';
import {syncInstalled} from './widget-catalog.js';
import {widgetState} from './widget-state.js';
import {blurFrames,deliverMetrics,paceFrames} from './package-bridge.js';
import {pageActivity} from './page-activity.js';
import {editPackageSettings,settingValues} from './package-settings.js';
import {applyTileColors,readPreview,PREVIEW_KEY} from './placement-colors.js';
import {openSettingsAt} from './settings-route.js';
import {touchHint,HINT_EVERY,QUIET_EVERY} from './touch-hint.js';
import {applyWallpaper,wallpaperIds} from './page-wallpaper.js';
import {desktopParams,desktopTarget,MISSING} from './desktop-host.js';
import {TOUCH_TEST_KEY,TOUCH_RESULT_KEY,readRequest,placeTarget,judge} from './touch-test.js';
import {onMac,thisComputer} from './platform.js';
import {applyTheme} from './themes.js';
import {untilNextSecond,patchChildren} from './tile-draw.js';
import {waitingHandoff,handoffTitle} from './upgrade-handoff.js';
// Where the page selector's Edit button opens Settings. index.html says Mac; other systems
// say this computer.
const editWhere=onMac?'Mac':'this computer';
const $=s=>document.querySelector(s);
await loadPackages();
let config=ensure();
// A window pinned to the Mac desktop shows one page or section, never the Edge's current page.
const desktop=desktopParams(location.search);
if(desktop)document.body.classList.add('desktop-host');
syncInstalled(config,[...installedPackages.values()]);
let page,tiles=[],timer,metrics={},sample=0;
const history=new Map(),feeds=new Map();
function appendSeries(key,value){
  const a=history.get(key)||[];a.push(Number.isFinite(value)?value:null);
  if(a.length>90)a.shift();history.set(key,a);return a;
}
function chart(a,color,domain){
  const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
  svg.setAttribute('class','chart');svg.setAttribute('viewBox','0 0 240 70');svg.setAttribute('preserveAspectRatio','none');
  const peak=domain||Math.max(1,...a.filter(Number.isFinite)),path=document.createElementNS(svg.namespaceURI,'path');
  let restart=true,d='';a.forEach((v,i)=>{if(v==null){restart=true;return}d+=(restart?'M':'L')+(240*i/Math.max(1,a.length-1)).toFixed(1)+' '+(67-v/peak*63).toFixed(1)+' ';restart=false});
  path.setAttribute('d',d);path.setAttribute('fill','none');path.setAttribute('stroke',color);path.setAttribute('vector-effect','non-scaling-stroke');path.setAttribute('stroke-width','2');svg.append(path);return svg;
}
function list(items){const l=el('div','list');for(const [a,b] of items){const r=el('div','line');r.append(el('b','',a),el('span','',b));l.append(r)}return l}
const value=t=>el('div','value',t),sub=t=>el('p','sub',t);
let prefs=shownGeneral();
function clockText(timeZone){
  return new Date().toLocaleTimeString(undefined,{hour:'2-digit',minute:'2-digit',...(prefs.showSeconds?{second:'2-digit'}:{}),timeZone});
}
function focus(tile){
  const key='ew.focus',duration=prefs.focusMinutes*60;
  const f=JSON.parse(localStorage.getItem(key)||'null')||{left:duration,end:0};
  const left=f.end?Math.max(0,Math.ceil((f.end-Date.now())/1000)):f.left;
  function put(o){if(o)localStorage.setItem(key,JSON.stringify(o));else localStorage.removeItem(key);renderTile(tile)}
  const controls=el('div','controls');controls.append(button(f.end&&left?'Pause':'Start',()=>put(f.end&&left?{end:0,left}:{end:Date.now()+(left||duration)*1000,left:left||duration})),button('Reset',()=>put(null)));
  return [value(Math.floor(left/60)+':'+String(left%60).padStart(2,'0')),sub('Focus session'),controls];
}
function shared(key,fetcher,seconds){
  let f=feeds.get(key);if(!f){f={next:0};feeds.set(key,f)}
  if(!f.loading&&Date.now()>=f.next){
    f.loading=true;f.next=Date.now()+seconds*1000;
    fetcher().then(d=>{f.data=d;f.error=null}).catch(e=>{f.error=String(e)}).finally(()=>{f.loading=false;for(const t of tiles)if(t.feed===key)drawTile(t)});
  }return f;
}
function remote(tile,src,plugin){
  const key=JSON.stringify([src.id,src.kind,src.address]);tile.feed=key;
  const f=shared(key,()=>invoke('widget_source_read',{kind:src.kind,address:src.address}),6);
  if(f.data==null)return [sub(f.error||'Connecting…')];
  return plugin?customView(tile,plugin,f.data,f.error?src.name+' · last reading · '+f.error:src.name):[sub('No widget field configured')];
}
function customView(t,custom,data,label){
  const v=readPath(data,custom.field);
  if(custom.view==='list'){
    const rows=Array.isArray(v)?v.slice(0,24).map((item,i)=>[item?.name||item?.title||String(i+1),String(item?.value??item?.status??(typeof item==='object'?'':item))]):Object.entries(v&&typeof v==='object'?v:{}).slice(0,24).map(([k,x])=>[k,String(x)]);
    return [list(rows),sub(label)];
  }
  const out=[value((Number.isFinite(v)?num(v):String(v??'—'))+' '+custom.unit)];
  if(custom.view==='trend'){
    const key='custom:'+t.slot.id;if(t.customSample!==sample){appendSeries(key,v);t.customSample=sample}
    out.push(chart(history.get(key)||[],custom.accent));
  }
  return [...out,sub(label)];
}
function saveSection(tile,kind,properties){
  const latest=state(),target=latest.pages.find(p=>p.id===tile.pageId);
  const i=target?.slots.findIndex(s=>s.id===tile.slot.id)??-1;
  if(i<0||JSON.stringify(target.slots[i])!==JSON.stringify(tile.slot))throw Error('This section changed. Close and select it again.');
  target.slots[i]={...assignWidget(latest,kind,tile.slot),...properties};
  save(latest);mount();
}
// A placement draft from the settings window (colors and package settings), shown on
// one placement until it's saved or discarded. `shown(slot)` is the slot as the tile
// should draw it.
let placementPreview=readPreview();
const shown=s=>{
  if(placementPreview?.slot!==s.id)return s;
  const out={...s,colors:placementPreview.colors};
  if(placementPreview.packageSettings)out.packageSettings=placementPreview.packageSettings;
  return out;
};
function previewPlacement(next){
  const before=placementPreview;placementPreview=next;
  for(const view of mountedPages.values())for(const tile of view.tiles){
    if(tile.slot.id!==before?.slot&&tile.slot.id!==next?.slot)continue;
    const slot=shown(tile.slot);
    applyTileColors(tile.box,slot);tile.box.style.setProperty('--accent',slot.colors?.accent||config.plugins.find(p=>p.id===slot.kind)?.accent||'var(--highlight)');
    tile.dispose?.colors?.(slot.colors);
    if(before?.packageSettings||next?.packageSettings)tile.dispose?.settings?.(slot.packageSettings);
  }
}
window.addEventListener('storage',e=>{if(e.key===PREVIEW_KEY)previewPlacement(readPreview(e.newValue))});

// Replace a section's stored properties without resetting its widget or connection.
function saveSlot(tile,properties){
  const latest=state(),target=latest.pages.find(p=>p.id===tile.pageId);
  const i=target?.slots.findIndex(s=>s.id===tile.slot.id)??-1;
  if(i<0||JSON.stringify(target.slots[i])!==JSON.stringify(tile.slot))throw Error('This section changed. Close and select it again.');
  target.slots[i]={...target.slots[i],...properties};
  save(latest);mount();
}
// The package's gear: the same editor as Pages & layouts, for this placement.
function openPackageSettings(t,custom){
  return editPackageSettings({title:custom.title+' · This placement',brand:custom.title,icon:'/widget-icon/'+encodeURIComponent(custom.id),
    schema:custom.settings||[],languages:languagesOf(custom.id),values:settingValues(custom.settings,t.slot.packageSettings),touch:true,choices:{kind:custom.id,source:t.slot.source||''},
    save:values=>saveSlot(t,{packageSettings:values})});
}
function renderTile(t){
  const {slot:s,box}=t,kind=s.kind,custom=config.plugins.find(p=>p.id===kind);
  // A placement's own colors override General on this tile only.
  const colors=shown(s).colors;
  applyTileColors(box,{colors});
  const title=titles[kind]||custom?.title||handoffTitle(config,kind)||'Missing plugin';box.style.setProperty('--accent',colors?.accent||custom?.accent||'var(--highlight)');
  if(slackWidgets[kind]){renderSlack(box,s);return}
  if(kind==='applemusic'){renderAppleMusic(box);return}
  if(kind==='googledesk'){renderGoogle(box,s.id);return}
  if(kind==='markets'){t.dispose??=mountMarkets(box,s,props=>saveSection(t,kind,props));return}
  if(kind==='photos'){t.dispose??=mountPhotos(box,s,photoDisplay=>saveSection(t,'photos',{photoDisplay}));return}
  if(kind==='shortcuts'){t.dispose??=mountShortcuts(box,s,items=>saveSection(t,'shortcuts',{shortcutPins:items}));return}
  if(kind==='spotify'){renderSpotify(box);return}
  if(kind==='rundmd'){t.dispose??=mountDmd(box);return}
  // A bundled widget that became a plugin: the section waits for it to be installed.
  const moved=waitingHandoff(config,kind);
  if(moved){
    const note=el('div','package-disabled');
    note.append(el('strong','',moved.title+' moved to the Plugin Directory'),el('p','','Campo-Deck’s '+moved.title+' widget is now a plugin. Install it to bring back this section and its connection.'+(moved.note?' '+moved.note:'')));
    note.append(button('Install '+moved.title,()=>openSettingsAt({tab:'Marketplace',widget:kind}).catch(e=>{note.querySelector('p').textContent=String(e)})));
    box.replaceChildren(note);return;
  }
  // A placement whose package is gone, such as an unpacked folder removed from Studio
  // with no installed copy. It keeps its section until the package comes back.
  if(!custom&&kind!=='empty'&&!Object.hasOwn(titles,kind)){
    const note=el('div','package-disabled');
    note.append(el('strong','','Missing widget'),el('p','','This widget isn’t installed. Load its folder again in Studio, install it, or choose another widget for this section in Settings.'));
    box.replaceChildren(note);return;
  }
  if(custom?.disabled){
    const note=el('div','package-disabled');
    note.append(el('strong','',title+' is turned off'),el('p','','The Plugin Directory pulled this version: '+custom.disabled+' Update or remove it in Settings › Widgets › Plugin Directory.'));
    note.append(button('Open in Plugin Directory',()=>openSettingsAt({tab:'Marketplace',widget:kind}).catch(e=>{note.querySelector('p').textContent=String(e)})));
    box.replaceChildren(note);return;
  }
  // A widget alone on its page renders at the display's real size if its manifest asks.
  const solo=config.pages.find(p=>p.id===t.pageId)?.slots.length===1;
  if(originalKinds.includes(kind)){
    const bundled=packageInfo.get(kind);
    t.dispose??=mountOriginal(box,shown(s),config.sources,{native:solo&&nativeViewport(kind),colors,openSettings:bundled?.settings?.length?()=>openPackageSettings(t,bundled):null});return}
  if(custom?.apiVersion===2){t.dispose??=mountPackage(box,shown(s),custom,config.sources,{native:solo&&custom.viewport==='native',colors,openSettings:()=>openPackageSettings(t,custom),saveSettings:values=>saveSlot(t,{packageSettings:values})});return}
  if(kind==='notes'&&box.querySelector('textarea'))return;
  let nodes=[];
  if(instrumentKinds.includes(kind)){box.classList.add('instrument');box.dataset.kind=kind;nodes=renderInstrument(kind,metrics,t)}
  else if(kind==='clock')nodes=[value(clockText()),sub(new Date().toLocaleDateString(undefined,{weekday:'long',month:'long',day:'numeric'}))];
  else if(kind==='notes'){const a=el('textarea');a.value=localStorage.getItem('ew.notes')||'';a.placeholder='Write a note';a.oninput=()=>localStorage.setItem('ew.notes',a.value);nodes=[a]}
  else if(kind==='focus')nodes=focus(t);
  else if(custom?.feed==='mac')nodes=customView(t,custom,metrics,thisComputer);
  else if(kind==='world')nodes=[list([['Local',undefined],['Los Angeles','America/Los_Angeles'],['New York','America/New_York'],['London','Europe/London'],['Tokyo','Asia/Tokyo']].map(([label,timeZone])=>[label,clockText(timeZone)]))];
  else if(kind==='empty'){
    if(box.querySelector('.add-widget'))return;
    const pageId=t.pageId;
    nodes=[button('+ Add widget',()=>{const latestConfig=state();pickWidget(latestConfig,kind=>{
      if(kind==='photos'){editPhotos(null,photoDisplay=>saveSection(t,'photos',{photoDisplay}),{touch:true});return}
      if(kind==='shortcuts'){editShortcuts([],items=>saveSection(t,'shortcuts',{shortcutPins:items}),{touch:true,title:'Choose shortcuts'});return}
      const latest=state(),target=latest.pages.find(p=>p.id===pageId);
      const i=target?.slots.findIndex(item=>item.id===s.id)??-1;
      if(i>=0){target.slots[i]=assignWidget(latest,kind,target.slots[i]);save(latest)}
      mount();
    },{touch:true,stateOf:kind=>widgetState(latestConfig,kind,{bundled:packageInfo.get(kind)||null})})},'add-widget')];
  }
  else {const src=config.sources.find(x=>x.id===s.source);nodes=src?remote(t,src,custom):[sub('Connect '+title+' to show it here.'),button('Connect '+title,()=>openSettingsAt({widget:kind,slot:s.id,connect:true}))]}
  if(instrumentKinds.includes(kind)){
    nodes.forEach((node,i)=>{
      const current=box.children[i];
      if(!current)box.append(node);else if(current!==node)current.replaceWith(node);
    });
    while(box.children.length>nodes.length)box.lastElementChild.remove();
    return;
  }
  patchChildren(box,[el('h2','',title),...nodes]);
}
// Draw one tile. A widget that throws says so in its own section: it must not keep the
// rest of the page from drawing or end the once-a-second loop.
function drawTile(t){
  try{renderTile(t)}
  catch(error){
    console.error('Campo-Deck: tile',t.slot.kind,error);
    const note=el('div','package-disabled');
    note.append(el('strong','','This widget couldn’t draw'),el('p','',String(error?.message||error)));
    t.box.replaceChildren(note);
  }
}
// Preserve original subviews, scroll positions and metric histories across page changes.
// Keeping the iframe in the document also avoids WebKit reloading it on reattachment.
const mountedPages=new Map();
function conceal(grid){blurFrames(grid)}
// Pages that aren't showing rest, unless the user keeps them running. The level sits on the
// grid too, for a view that loads or reconnects later.
const activity=pageActivity((id,level)=>{
  const grid=mountedPages.get(id)?.grid;
  if(grid){grid.dataset.activity=level;paceFrames(grid,level)}
});
function removePage(view){
  conceal(view.grid);
  for(const tile of view.tiles){tile.dispose?.();tile.readings?.forEach(reading=>reading.stop())}
  view.grid.remove();
}
// Instruments, clocks and Run-DMD size their px values by --px-scale, so a solo page drawn at the
// native viewport keeps the physical size it had on the scaled 1920 × 540 canvas.
function pxScale(){
  const native=!!window.frameElement?.hasAttribute('data-native-viewport');
  document.documentElement.style.setProperty('--px-scale',native?String(Math.min(innerWidth/1920,innerHeight/540)):'1');
}
addEventListener('resize',pxScale);
let fitted=false;
function mount(){
  config=state();
  const target=desktop&&desktopTarget(desktop,config,prefs.vertical);
  if(target?.missing)return showMissing(target.missing);
  $('#tiles .desktop-missing')?.remove();
  page=target?target.view:current(config);
  $('#tiles').setAttribute('aria-label',page.name);
  // A pinned section draws as the tile it is on the Edge, not as a full-screen page.
  const soloKind=!target?.single&&page.slots.length===1?page.slots[0].kind:null;
  document.body.classList.toggle('full-widget',['spotify','applemusic','googledesk','shortcuts','photos','markets'].includes(soloKind)||!!slackWidgets[soloKind]||soloKind==='rundmd'||originalKinds.includes(soloKind)||config.plugins.some(p=>p.id===soloKind&&p.apiVersion===2));
  const frame=window.frameElement;
  if(frame&&target){
    // The desktop window locks its shape only once told, so the first draw always says so.
    const canvas=target.single?target.canvas.join('x'):'';
    if((frame.dataset.canvas||'')!==canvas||!fitted){fitted=true;if(canvas)frame.dataset.canvas=canvas;else delete frame.dataset.canvas;frame.dispatchEvent(new Event('dashboardfit'))}
  }
  if(frame){
    const music=['spotify','applemusic'].includes(soloKind),native=['applemusic','googledesk','shortcuts','photos','markets','clock','world','rundmd'].includes(soloKind)||instrumentKinds.includes(soloKind)||!!slackWidgets[soloKind]||nativeViewport(soloKind)||config.plugins.some(p=>p.id===soloKind&&p.viewport==='native');
    if(frame.hasAttribute('data-full-spotify')!==music||frame.hasAttribute('data-native-viewport')!==native){
      frame.toggleAttribute('data-full-spotify',music);
      frame.toggleAttribute('data-native-viewport',native);
      frame.dispatchEvent(new Event('dashboardfit'));
    }
  }
  pxScale();
  // A desktop window mounts only its own page; the Edge also warms the others.
  const shownPages=target?[page]:[page,...config.pages.filter(p=>p.id!==page.id)];
  for(const [id,view] of mountedPages){
    if(!shownPages.some(p=>p.id===id)){removePage(view);mountedPages.delete(id)}
  }
  for(const p of shownPages){
    let view=mountedPages.get(p.id);
    // Package settings reach a live view by message, so they don't rebuild the page.
    // A plugin's connector is opened with every connection its placement holds, so adding,
    // editing or removing any of them rebuilds the page, not only the chosen one.
    const plugin=s=>config.plugins.find(v=>v.id===s.kind);
    const signature=JSON.stringify([p.slots.map(({packageSettings,colors,...slot})=>slot),p.slots.map(s=>originalKinds.includes(s.kind)
      ?widgetSources(s.kind,s.source,config.sources)
      :[plugin(s),config.sources.find(v=>v.id===s.source),packageConnections(s,plugin(s),config.sources)])]);
    if(view&&view.signature!==signature){removePage(view);activity.drop(p.id);view=null}
    if(view)view.tiles.forEach((tile,i)=>{
      const next=p.slots[i];
      if(JSON.stringify(next.packageSettings)!==JSON.stringify(tile.slot.packageSettings))tile.dispose?.settings?.(shown(next).packageSettings);
      if(JSON.stringify(next.colors)!==JSON.stringify(tile.slot.colors)){tile.dispose?.colors?.(shown(next).colors);applyTileColors(tile.box,shown(next))}
      tile.slot=next;
    });
    if(!view){
      const grid=el('div','tile-grid');grid.dataset.page=p.id;
      const instances=p.slots.map(slot=>({slot,pageId:p.id,box:el('article','tile')}));
      grid.hidden=p.id!==page.id;grid.append(...instances.map(t=>t.box));$('#tiles').append(grid);
      view={grid,tiles:instances,signature};mountedPages.set(p.id,view);
      for(const tile of instances)if(originalKinds.includes(tile.slot.kind)||config.plugins.some(v=>v.id===tile.slot.kind)||['spotify','applemusic'].includes(tile.slot.kind))drawTile(tile);
    }
    layout(view.grid,p.preset,p.regions,prefs.vertical);
    // A page-level change such as its wallpaper doesn't rebuild the page, so apply it here.
    // A section pinned on its own fills its window at the size it has on the Edge: no frame.
    applyWallpaper(view.grid,target?.single?null:p);
    if(p.id===page.id){view.grid.hidden=false;tiles=view.tiles;tiles.forEach(drawTile)}
    else if(!view.grid.hidden){conceal(view.grid);view.grid.hidden=true}
  }
  activity.update(shownPages,page.id,prefs);
  if($('#picker')?.open)renderPages();
  const usedFeeds=new Set([...mountedPages.values()].flatMap(v=>v.tiles.map(t=>t.feed)));
  for(const key of feeds.keys())if(!usedFeeds.has(key))feeds.delete(key);
}
// The pinned page or section is gone: say so once and tell Dashledge, which flags the
// pin in Settings.
function showMissing(what){
  for(const view of mountedPages.values())removePage(view);
  mountedPages.clear();tiles=[];
  if($('#tiles .desktop-missing'))return;
  $('#tiles').replaceChildren(el('p','desktop-missing',MISSING[what]));
  invoke('desktop_pin_orphaned').catch(()=>{});
}
function switchPage(next){activate(next);mount();if($('#picker').open)$('#picker').close()}
// A bundled widget whose manifest asks for a connection shows nothing until it has one.
const bundledNeedsSource=slot=>!!packageInfo.get(slot.kind)?.sources&&!widgetSources(slot.kind,slot.source,config.sources).length;
const fixes=p=>slotsNeedingFix(config,p,bundledNeedsSource);
// The page selector: one card per page, fitted to the screen.
let stopFitting=null;
function renderPages(){
  stopFitting?.();
  $('#page-count').textContent=config.pages.length===1?'1 page':config.pages.length+' pages';
  const here=fixes(page);
  $('#picker-note').textContent=here?page.name+' has '+here+(here===1?' tile that needs':' tiles that need')+' a fix. Tap the tile to fix it.':'';
  $('#picker-settings').setAttribute('aria-label','Edit '+page.name+' on '+editWhere);
  stopFitting=renderPageCards($('#page-list'),{config,currentId:page.id,vertical:prefs.vertical,choose:switchPage,fixes});
}
function openPages(){
  if($('#picker').open)return;
  conceal(mountedPages.get(page.id)?.grid);
  // Open first so the grid is fitted to the space it really has.
  $('#picker').showModal();renderPages();
  const selected=$('#page-list .page-card.selected');
  selected?.focus({preventScroll:true});selected?.scrollIntoView({block:'nearest'});
}
$('#picker').addEventListener('close',()=>{stopFitting?.();stopFitting=null});
cardKeys($('#page-list'));
$('#add-page').onclick=()=>{const latest=state();const added=appendPage(latest);save(latest);switchPage(added)};
$('#widget-pages').onclick=openPages;
// Opens Pages & layouts on the computer at the page the Edge is showing.
$('#picker-settings').textContent='Edit on '+editWhere;
$('#picker-settings').onclick=()=>{$('#picker').close();openSettingsAt({tab:'Layouts',page:page.id}).catch(()=>{})};
$('#dismiss').onclick=()=>$('#picker').close();
window.addEventListener('edgepageswipe',({detail:step})=>{
  if(desktop)return;
  if(document.querySelector('dialog[open]')||config.pages.length<2)return;
  const index=config.pages.findIndex(p=>p.id===page.id);
  switchPage(config.pages[(index+step+config.pages.length)%config.pages.length]);
});
window.addEventListener('edgepagepicker',()=>{if(!desktop)openPages()});
window.addEventListener('storage',e=>{if(e.key==='edge-workbench.layout.v1'||(!desktop&&e.key==='edge.current'))mount()});
// Touch test from Settings › Display & touch: only the Edge shows it, not the preview
// window or the Pages & layouts stage. The first tap is judged and reported back.
const onEdge=()=>{try{return window.parent!==window&&window.parent.document.body.classList.contains('edge-output')}catch{return false}};
function touchTest(request){
  if(!onEdge()||document.querySelector('.touch-test'))return;
  const layer=el('div','touch-test'),circle=el('div','touch-target');
  layer.setAttribute('role','dialog');layer.setAttribute('aria-label','Touch test');
  const target=placeTarget(innerWidth,innerHeight);
  Object.assign(circle.style,{left:target.x-target.r+'px',top:target.y-target.r+'px',width:2*target.r+'px',height:2*target.r+'px'});
  layer.append(el('p','touch-test-label','Touch test · Tap the circle'),circle);document.body.append(layer);
  let timer=0;
  const finish=result=>{
    clearTimeout(timer);
    localStorage.setItem(TOUCH_RESULT_KEY,JSON.stringify({id:request.id,...result}));
    setTimeout(()=>layer.remove(),result.cancelled?0:900);
  };
  timer=setTimeout(()=>finish({cancelled:true}),20000);
  layer.addEventListener('pointerdown',e=>{
    e.preventDefault();e.stopPropagation();
    // A split page is a 1920 × 540 canvas scaled to the Edge: report in the Edge's pixels.
    const frameScale=(window.frameElement?.getBoundingClientRect().width||innerWidth)/innerWidth;
    const result=judge(target,{x:e.clientX,y:e.clientY},frameScale*(devicePixelRatio||1));
    const mark=el('i','touch-mark');Object.assign(mark.style,{left:e.clientX+'px',top:e.clientY+'px'});
    layer.classList.add(result.onTarget?'hit':'miss');layer.append(mark);finish(result);
  },{once:true});
}
window.addEventListener('storage',e=>{if(e.key===TOUCH_TEST_KEY){const request=readRequest(e.newValue);if(request)touchTest(request)}});
// Missing touch access, told on the Edge itself. A finger still clicks as the mouse there.
let hintRefusals=0;
async function watchTouch(){
  const {refusals,hint}=touchHint(await invoke('touch_status').catch(()=>null),hintRefusals);
  hintRefusals=refusals;
  const shown=document.querySelector('.touch-hint');
  if(!hint)shown?.remove();
  else if(!shown){
    const box=el('div','touch-hint'),copy=el('div');box.setAttribute('role','status');
    copy.append(el('strong','',hint.title),el('p','',hint.text));
    box.append(copy,button('Open Settings',()=>openSettingsAt({tab:'Display'}).catch(()=>{}),'primary'),button('Hide',()=>{box.hidden=true}));
    document.body.append(box);
  }
  setTimeout(watchTouch,refusals?HINT_EVERY:QUIET_EVERY);
}
if(onEdge())watchTouch();
function applyPreferences(settings){
  prefs=settings;
  applyTheme(document.body,prefs.theme);
  document.body.style.setProperty('--primary',prefs.primary);
  document.body.style.setProperty('--highlight',prefs.accent);
  document.body.classList.toggle('vertical',prefs.vertical);
  mount();
}
onShownGeneral(applyPreferences);applyPreferences(prefs);
loadGeneral().catch(()=>{});
let nextMetrics=0;
async function tick(){
  if(!document.hidden){
    let fresh=false;
    if(Date.now()>=nextMetrics){
      nextMetrics=Date.now()+950;
      try{
        const next=await invoke('read_metrics');
        if(next&&(!sample||next.history?.at(-1)?.at!==metrics.history?.at(-1)?.at)){
          metrics=next;sample++;fresh=true;deliverMetrics(metrics);
        }
      }catch{}
    }
    for(const t of tiles){
      if(!fresh&&(instrumentKinds.includes(t.slot.kind)||config.plugins.some(p=>p.id===t.slot.kind&&p.feed==='mac')))continue;
      if(!t.box.querySelector('.edge-pressed')&&!t.box.matches(':active'))drawTile(t);
    }
    for(const view of mountedPages.values()){
      if(!view.grid.hidden)continue;
      for(const tile of view.tiles){
        const f=feeds.get(tile.feed);
        if((f&&!f.loading&&Date.now()>=f.next)||fresh&&config.plugins.some(v=>v.id===tile.slot.kind&&v.feed==='mac'&&v.view==='trend'))drawTile(tile);
      }
    }
  }
  timer=setTimeout(tick,untilNextSecond(Date.now()));
}tick();window.addEventListener('blur',()=>conceal(mountedPages.get(page.id)?.grid));
window.addEventListener('pagehide',()=>{clearTimeout(timer);for(const view of mountedPages.values())removePage(view);mountedPages.clear()});

addBundledDmdPage().then(added=>{if(added)mount()});
// Dashledge keeps the wallpapers pages name and, once a launch, forgets the rest.
invoke('wallpaper_prune',{keep:wallpaperIds(config)}).catch(()=>{});
