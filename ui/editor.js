import {leapPairing} from './leap-pairing.js';
import {devicePairing} from './device-pairing.js';
import {readPairingCode,pairingCodeText} from './pairing-code.js';
import {slackSettings,slackAccount} from './slack.js';
import {slackWidgets,slackTarget} from './slack-catalog.js';
import {googleSettings,mailSummary} from './google-desk.js';
import {mountDmd} from './rundmd/player.js';
import {editWatchlist} from './market-watchlist.js';
import {marketConnection,marketPicker} from './markets.js';
import {editPhotos} from './photos.js';
import {editShortcuts,shortcutPins} from './mac-shortcuts.js';
import {catalogGroups,widgetInfo,installed,leftOut,connectionsFor,defaultSource,useDefault,placements,removeWidget,recordPackage,syncInstalled,unlinkUnpacked} from './widget-catalog.js';
import {packageFacts, permissionSummary} from './package-manifest.js';
import {settingsForm,settingValues} from './package-settings.js';
import {savedDefaults,defaultValues,differences,setDefaults,applyEverywhere} from './setting-defaults.js';
import {reorderDrag} from './reorder-drag.js';
import {THEMES,isTheme,themeOf} from './themes.js';
import {nightNow} from './general.js';
import {sectionDrag,cutDrag,pageSide} from './stage-arrange.js';
import {HIGHLIGHTS,TEXTS,placementColors,followsColors,colorKeys,placementOverride,writePreview,clearPreview,rebaseDraft} from './placement-colors.js';
import {connectionLabel} from './display-name.js';
import {commandBlocks,usesThisMac} from './setup-commands.js';
import {snmpAddress,typedSnmpAddress,snmpFields,SNMP_LEVELS,SNMP_AUTH,SNMP_PRIVACY} from './snmp-address.js';
import {general,loadGeneral,updateGeneral,dimensions,onGeneral,defaults as generalDefaults} from './general.js';
import {icon} from './admin-icons.js';
import {onMac,system,thisComputer,thisComputerLower} from './platform.js';
import {systemKinds,styleOf,refreshOf} from './system-data.js';
import {lookPicker,refreshPicker} from './system-look.js';
import {updateView,updateSummary,updateBusy} from './update-status.js';
import {renderMarketplace,submissionFields} from './marketplace.js';
import {widgetState,widgetTrust,NEEDS_YOU,ATTENTION} from './widget-state.js';
import {serverGroups,serverHealth,MAC_ACCESS,accessState,accessValue,accessGroups,networkGroups,helperMachines,HOST_HELPER_RELEASES} from './connections-view.js';
import {dockLockView,DOCK_LOCK_ABOUT,DOCK_LOCK_OPTION,dockLockLimits,permissionText} from './dock-lock.js';
import {needsYou,overviewCounts} from './overview.js';
import {touchscreenOptions,linuxTouchCommand} from './touchscreens.js';
import {whereText,desktops,pinName,subtitle,columns,thumbBoxes,badgeText,startSize,pinChoices,pagePinned,pinEdit,SIZES,addChoices,addToSpace,removeFromSpace} from './desktop-pins-view.js';
import {TOUCH_TEST_KEY,TOUCH_RESULT_KEY,requestTest,describe as describeTap} from './touch-test.js';
import {ROUTE_KEY,takeSettingsRoute,settingsTarget} from './settings-route.js';
import {appendPage,assignWidget,pickWidget} from './page-actions.js';
import {presets,titles,id,resize,resizePlan,resizeMoving,freeSections,split,removeSection,swapSections,dockSection,dividers,moveDivider,regions,layout,plugin,movePage,duplicatePage} from './model.js';
import {dismissMenus} from './menus.js';
import {WHEN_HIDDEN} from './page-activity.js';
import {pageWallpaper,wallpaperUrl,tileAlpha,TILE_STYLES,DEFAULT_DIM,DEFAULT_TILES} from './page-wallpaper.js';
import {addBundledDmdPage,ensure,state,current,activate,save,invoke,el,button,field,select} from './common.js';
import {loadPackages,packageInfo,installedPackages,languagesOf} from './packages.js';
import {localizedPackage} from './package-languages.js';
import {batchLabel,installBatch,planBatch} from './package-batch.js';
import {handoffTitle,waitingHandoff,finishHandoffs,forgetHandoffs} from './upgrade-handoff.js';
await loadPackages();
let config=ensure();
if(syncInstalled(config,[...installedPackages.values()]))save(config);
// The Marketplace tab's loaded catalog, search and open plugin; IDs installed from it label Studio cards.
const marketState={};
let marketIds=new Set();
// Record installed packages the layout is missing (see syncInstalled) and keep their entries current.
async function syncLayout(){
  const list=await invoke('list_packages');
  if(syncInstalled(config,list)){save(config);syncSourceTables();if(tab!=='Marketplace')render()}
  await completeHandoffs();
}
// A bundled widget that became a plugin (upgrade-handoff.js): once the plugin is installed,
// Rust moves each of its connections' credentials over. One that fails tries again next time.
async function completeHandoffs(){
  if(!config.handoffs)return;
  const {finished,error}=await finishHandoffs(config,invoke);
  if(finished.length&&change(()=>forgetHandoffs(config,finished),false))syncSourceTables();
  if(error)notice('Couldn’t move a saved connection to its new plugin: '+error);
}
function loadMarketIds(){invoke('marketplace_installed').then(ids=>{marketIds=new Set(ids);if(tab==='Widget Studio'||tab==='Studio')render()}).catch(()=>{})}
loadMarketIds();
let tab='Overview',chosen=current(config).id,index=0,undo=[],statusTimer,trayCategory='All';
const main=document.querySelector('#editor');
// Route keys (settings-route.js) name every screen: keep them stable. The top bar maps them (paintNav).
// Tabs that were split or merged, so an old route or button still lands somewhere.
const tabAlias={General:'Display',About:'Updates'};
const sourcesStatus=new Map();
// Repaints the row of a connection that is on screen now, by the same key, when a test ends.
const sourcePaints=new Map();
// The latest running test of each connection. An edit drops it, so a late answer about the old key is ignored.
const sourceTests=new Map();
function forgetTest(source){const key=source.kind+'|'+source.address;sourcesStatus.delete(key);sourceTests.delete(key)}
function decorated(label,action,symbol,cls=''){const b=button(label,action,cls);b.prepend(icon(symbol));return b}
function heading(text,actions){const h=el('header','admin-heading');h.append(el('h1','',text));if(actions)h.append(actions);return h}
// This Mac (This computer off the Mac): Display & touch, Appearance and Voice, one switch apart.
// The keys are routes.
const macTabs=[['Display','Display & touch'],['Appearance','Appearance'],['Voice','Voice']];
function macHeading(current,actions){
  const h=heading(thisComputer,actions),views=el('div','segments mac-switch');
  views.setAttribute('role','group');views.setAttribute('aria-label',thisComputer);
  for(const [key,label] of macTabs){
    const b=button(label,()=>{if(key!==tab)go(key)},key===current?'selected':'');
    b.setAttribute('aria-pressed',String(key===current));views.append(b);
  }
  h.querySelector('h1').after(views);
  return h;
}
// Widgets: what's installed and the Marketplace, one switch apart. The keys are routes.
function widgetsHeading(current,actions){
  const h=heading('Widgets',actions),views=el('div','segments widgets-switch');
  views.setAttribute('role','group');views.setAttribute('aria-label','Widgets');
  for(const [key,label] of [['Widget Studio','Installed'],['Marketplace','Plugin Directory']]){
    const b=button(label,()=>{if(key!==tab)go(key)},key===current?'selected':'');
    b.setAttribute('aria-pressed',String(key===current));views.append(b);
  }
  h.querySelector('h1').after(views);
  return h;
}
function tag(kind){const t=el('span','kind-icon');t.dataset.kind=kind;const info=widgetInfo(config,kind);
  if(info?.icon){const image=el('img');image.src=info.icon;image.alt='';t.append(image)}else t.append(icon(kind));
  return t}
// The widget tray: a titled panel with search, category chips and tiles (icon, name, a
// note). Pages & layouts puts widgets in sections with it, and Desktop pins them, so both
// look and work the same. `groups` is [[title, items]]; an item is {key, label, icon,
// note: {text, tone?}, selected?, match?, aria?}. With `drop`, a tile can also be dragged
// onto a target the page names (see trayDrag).
// Category chips in one row that scrolls sideways, with ‹ and › buttons that show only
// when there's more that way. The chosen chip is scrolled into view.
function chipCarousel(chips){
  const row=el('div','chip-carousel'),go=dir=>chips.scrollBy({left:dir*Math.max(160,chips.clientWidth*.7),behavior:'smooth'});
  const arrow=(dir,label)=>{const b=button('',()=>go(dir),'chip-arrow '+(dir<0?'prev':'next'));b.append(icon(dir<0?'chevron-left':'chevron-right'));b.setAttribute('aria-label',label);b.tabIndex=-1;return b};
  const prev=arrow(-1,'Show earlier categories'),next=arrow(1,'Show more categories');
  const paint=()=>{
    const max=chips.scrollWidth-chips.clientWidth;
    prev.hidden=chips.scrollLeft<=1;next.hidden=chips.scrollLeft>=max-1;
    row.classList.toggle('overflows',max>1);
  };
  chips.addEventListener('scroll',paint,{passive:true});
  new ResizeObserver(paint).observe(chips);
  // A wheel turned up or down scrolls the row sideways, as a trackpad swipe does.
  chips.addEventListener('wheel',e=>{if(Math.abs(e.deltaY)>Math.abs(e.deltaX)&&chips.scrollWidth>chips.clientWidth){chips.scrollLeft+=e.deltaY;e.preventDefault()}},{passive:false});
  chips.addEventListener('click',()=>requestAnimationFrame(()=>chips.querySelector('.selected')?.scrollIntoView({block:'nearest',inline:'nearest',behavior:'smooth'})));
  requestAnimationFrame(()=>{chips.querySelector('.selected')?.scrollIntoView({block:'nearest',inline:'nearest'});paint()});
  row.append(prev,chips,next);
  return row;
}
// Dragging a tray tile, done with pointer events: the app's WebKit never sees an HTML5
// drag's dragover or drop, because Tauri's native drag-and-drop handler claims them. A copy
// of the tile follows the pointer, the target under it gets `drop-target`, and releasing
// there calls `drop.place(item, target)`. `drop.at(x, y)` finds the target under a point,
// fresh each time, since a redraw may replace the targets mid-drag. `drop.start`/`drop.end`
// let the page hold its redraws meanwhile, and `done` runs once a drag ends.
function trayDrag(item,e,tile,drop,done){
  if(e.button!==0)return;
  const sx=e.clientX,sy=e.clientY;let ghost=null,layer=null,over=null;
  const move=ev=>{
    if(!ghost){
      if(Math.hypot(ev.clientX-sx,ev.clientY-sy)<6)return;
      const r=tile.getBoundingClientRect();
      ghost=tile.cloneNode(true);ghost.classList.add('drag-ghost');ghost.style.width=r.width+'px';
      ghost.dataset.dx=String(sx-r.left);ghost.dataset.dy=String(sy-r.top);
      // Inside a tray-tiles layer, so the copy keeps the tile's look.
      layer=el('div','tray-tiles drag-layer');layer.append(ghost);
      document.body.append(layer);document.body.classList.add('widget-dragging');
      // Keep the pointer's events here even over a frame, such as the live page's.
      try{tile.setPointerCapture(ev.pointerId)}catch{}
      drop.start?.();
    }
    ghost.style.transform='translate('+(ev.clientX-+ghost.dataset.dx)+'px,'+(ev.clientY-+ghost.dataset.dy)+'px)';
    const target=drop.at(ev.clientX,ev.clientY);
    if(target!==over){over?.classList.remove('drop-target');over=target;over?.classList.add('drop-target')}
  };
  const end=ev=>{
    removeEventListener('pointermove',move);removeEventListener('pointerup',end);removeEventListener('pointercancel',end);
    if(!ghost)return;
    layer.remove();document.body.classList.remove('widget-dragging');over?.classList.remove('drop-target');
    drop.end?.();done();
    const target=ev.type==='pointerup'?drop.at(ev.clientX,ev.clientY):null;
    if(target)drop.place(item,target);
  };
  addEventListener('pointermove',move);addEventListener('pointerup',end);addEventListener('pointercancel',end);
}
function widgetTray({title,groups,category,setCategory,onPick,hint,query='',drop=null}){
  // The click that follows a drag isn't a pick.
  let dragged=false;
  const lib=el('div','library-list tray-tiles'),search=input();search.type='search';search.placeholder='Find a widget';search.setAttribute('aria-label','Find a widget');
  search.value=query;
  const searchBox=el('div','search-box');searchBox.append(icon('find'),search);
  const chips=el('div','tray-chips');
  chips.setAttribute('role','group');chips.setAttribute('aria-label','Categories');
  if(category()!=='All'&&!groups.some(([g])=>g===category()))setCategory('All');
  const total=groups.reduce((n,[,items])=>n+items.length,0);
  for(const [name,label] of [['All','All '+total],...groups.map(([g])=>[g,g])]){
    const chip=button(label,()=>{setCategory(name);for(const c of chips.children){const on=c===chip;c.classList.toggle('selected',on);c.setAttribute('aria-pressed',String(on))}fill()},name===category()?'selected':'');
    chip.setAttribute('aria-pressed',String(name===category()));chips.append(chip);
  }
  const fill=()=>{
    lib.replaceChildren();
    const q=search.value.trim().toLowerCase();
    for(const [group,items] of groups){
      if(category()!=='All'&&group!==category()&&!q)continue;
      for(const item of items){
        if(q&&!(item.label.toLowerCase().includes(q)||(item.match||'').toLowerCase().includes(q)))continue;
        const b=button('',()=>{if(!dragged)onPick(item)},'tray-tile'+(item.selected?' selected':''));
        const note=el('small','tray-note');
        if(item.note?.tone)note.append(el('i','tray-dot '+item.note.tone));
        note.append(el('span','',item.note?.text||''));
        const text=el('span','tray-text');text.append(el('strong','',item.label),note);
        b.append(item.icon,text);
        if(item.selected)b.setAttribute('aria-current','true');
        b.setAttribute('aria-label',item.aria||item.label);
        if(drop){
          b.draggable=false;for(const img of b.querySelectorAll('img'))img.draggable=false;
          b.addEventListener('pointerdown',e=>trayDrag(item,e,b,drop,()=>{dragged=true;setTimeout(()=>dragged=false,0)}));
        }
        lib.append(b);
      }
    }
    if(!lib.childElementCount)lib.append(el('p','sub','No matching widgets'));
  };
  search.oninput=()=>{fill();onQuery?.(search.value)};
  let onQuery=null;
  fill();
  const trayHead=el('div','tray-head');trayHead.append(el('h2','',title),searchBox);
  const section=el('section','panel library tray');section.setAttribute('aria-label','Widget library');
  section.append(trayHead,chipCarousel(chips),lib);
  if(hint)section.append(el('p','sub tray-hint',hint));
  return {section,search,fill,onQuery:f=>onQuery=f};
}
function panel(title,...children){const p=section(title,...children);p.classList.add('panel');return p}
let detail=null,studioCategory,studioQuery='';
function go(next){tab=tabAlias[next]||next;detail=null;render()}
function widgetSettings(kind){studioCategory=widgetInfo(config,kind)?.category;tab='Widget Studio';detail=kind;render()}
// A package's Marketplace page, where its updates and pulled versions are handled.
function openInMarketplace(kind){marketState.detail=kind;go('Marketplace')}
// A widget's trust and state, the same on every list (widget-state.js). Updates are known
// once the Marketplace catalog has loaded, which Widgets asks for quietly.
const marketEntry=kind=>marketState.view?.plugins?.find(p=>p.id===kind)||null;
const stateOf=kind=>widgetState(config,kind,{bundled:packageInfo.get(kind)||null,market:marketEntry(kind)});
const trustOf=kind=>widgetTrust(config,kind,{marketIds});
const badge=({label,tone})=>el('span','market-badge '+tone,label);
function loadCatalogQuietly(){
  if(marketState.view||marketState.loading)return;
  marketState.loading=true;
  invoke('marketplace_catalog',{refresh:false}).then(view=>{marketState.view=view;marketState.unreachable=false;paintNav();if(['Overview','Updates','Widget Studio','Marketplace'].includes(tab))render()})
    .catch(()=>{marketState.unreachable=true;if(tab==='Updates')render()}).finally(()=>{marketState.loading=false});
}
// The one action that fixes a widget's state.
function fixState(kind,state){
  if(['pulled','approve','update'].includes(state.key))return openInMarketplace(kind);
  if(state.key==='connect')return sourceForm(kind);
  if(state.key==='place')return placeDialog(kind);
  widgetSettings(kind);
}
// Add a widget to a page: an empty section, or a new full-screen page. Photos and
// Shortcuts open their editors first, as they do in Pages & layouts.
function placeDialog(kind,{step=null}={}){
  const title=widgetInfo(config,kind)?.title||titles[kind];
  const spaces=config.pages.flatMap(p=>p.slots.flatMap((s,i)=>s.kind==='empty'?[[s.id,p.name+' · Section '+(i+1)]]:[]));
  const where=select([['new','A new full-screen page'],...spaces],spaces[0]?.[0]||'new',()=>{});
  formDialog('Add '+title+' to a page',[...(step?[step]:[]),field('Where',where),el('p','sub','Choose an empty section, or give it a page of its own.')],()=>{
    const destination=where.value;setTimeout(()=>placeAt(kind,title,destination));
  },'Add',step?'Skip for now':'Cancel');
}
function placeAt(kind,title,destination){
  const custom=['photos','shortcuts'].includes(kind);
  if(destination!=='new'){
    const target=config.pages.find(p=>p.slots.some(s=>s.id===destination)),i=target?.slots.findIndex(s=>s.id===destination)??-1;
    if(i<0||target.slots[i].kind!=='empty')return notice('That section changed. Choose again.');
    if(custom)return configureSection(target,i,kind);
    change(()=>{target.slots[i]=assignWidget(config,kind,target.slots[i]);chosen=target.id;index=i;tab='Layouts';detail=null});
    return;
  }
  const make=properties=>{
    config=state();
    change(()=>{
      const names=new Set(config.pages.map(p=>p.name));
      const next=appendPage(config);next.name=title;
      for(let n=2;names.has(next.name);n++)next.name=title+' '+n;
      next.slots[0]={...assignWidget(config,kind,next.slots[0]),...properties};
      chosen=next.id;index=0;activate(next);tab='Layouts';detail=null;
    });
  };
  if(custom)configureWidget(kind,{},make,'New '+title+' page');else make({});
}

const sourceNames={json:'JSON endpoint'};
function notice(text){const n=document.querySelector('#notice');n.textContent=text;clearTimeout(statusTimer);statusTimer=setTimeout(()=>n.textContent='',6000)}
function input(value='',type='text'){const n=el('input');n.type=type;n.value=value;return n}
function section(title,...children){const s=el('section');s.append(el('h2','',title),...children);return s}
function row(...children){const r=el('div','row');r.append(...children);return r}
function page(){return config.pages.find(p=>p.id===chosen)||config.pages[0]}
function change(fn,layoutEdit=true){
  const before=JSON.stringify(config);
  try{fn();save(config)}catch(e){config=JSON.parse(before);notice(e.message||String(e));return false}
  if(layoutEdit){undo.push(before);if(undo.length>30)undo.shift()}else undo=[];
  render();return true;
}
function formDialog(title,fields,apply,submitLabel='Save',cancelLabel='Cancel'){
  const d=el('dialog','admin-dialog'),f=el('form','fields'),error=el('p','form-error');
  d.setAttribute('aria-label',title);error.setAttribute('role','alert');
  const ok=el('button','primary',submitLabel),actions=row(button(cancelLabel,()=>d.close()),ok);
  actions.classList.add('form-actions');f.append(el('h2','',title),...fields,error,actions);
  d.append(f);document.body.append(d);d.onclose=()=>d.remove();
  f.onsubmit=async e=>{e.preventDefault();ok.disabled=true;try{await apply();d.close()}catch(e){error.textContent=e.message||String(e)}finally{ok.disabled=false}};
  d.showModal();
  return d;
}
function nameDialog(title,value,cb){const n=input(value);n.required=true;n.maxLength=60;formDialog(title,[field('Name',n)],()=>{if(!n.value.trim())throw Error('Enter a name');cb(n.value.trim())})}
function renamePage(pageId,name){change(()=>{const page=config.pages.find(v=>v.id===pageId);if(!page)throw Error('That page is gone.');page.name=name})}
function pageControls(p){
  // The layout may have been reloaded while a dialog was open: edit the page as it is now.
  const move=delta=>change(()=>{let i=config.pages.findIndex(v=>v.id===p.id),j=i+delta;if(j>=0&&j<config.pages.length)[config.pages[i],config.pages[j]]=[config.pages[j],config.pages[i]]});
  const options=el('details','page-options');options.dataset.menu='';
  options.append(el('summary','','Page options'));
  options.append(row(
    button('Rename',()=>nameDialog('Rename page',p.name,name=>renamePage(p.id,name))),
    button('Move left',()=>move(-1)),button('Move right',()=>move(1)),
    button('Duplicate',()=>change(()=>{const copy=duplicatePage(config,p);chosen=copy.id;index=0;activate(copy)})),
    button('Wallpaper…',()=>editWallpaper(p.id)),
    button('When not showing…',()=>editWhenHidden(p.id)),
    button('Pin to desktop…',()=>pinFrom({page:p.id,slot:''})),
    button('Delete',()=>{if(config.pages.length===1)return notice('Keep at least one page.');formDialog('Delete '+p.name+'?',[el('p','sub','Undo can restore this page.')],()=>change(()=>{const at=config.pages.findIndex(v=>v.id===p.id);if(at<0)throw Error('That page is gone.');config.pages.splice(at,1);chosen=config.pages[0].id;index=0;activate(page())}))}),
    ));
  const undoButton=decorated('Undo',()=>{config=JSON.parse(undo.pop());save(config);chosen=page().id;index=0;activate(page());render()},'undo');
  undoButton.disabled=!undo.length;
  // Where this page, or a widget on it, is pinned to the Mac desktop.
  const pinned=pagePinned(p,desktopPins.pins||[],pinDesktops());
  if(!pinsLoaded){pinsLoaded=true;reloadPins().then(()=>{if(tab==='Layouts')render()}).catch(()=>{})}
  const r=row(options,undoButton);
  if(pinned){const b=button(pinned,()=>go('Desktop'),'market-badge ok layouts-pinned');b.title='Manage in Desktop';r.append(b)}
  return r;
}
// What a page does while another one shows: rest, keep running, or follow Display & touch.
function editWhenHidden(pageId){
  const p=config.pages.find(v=>v.id===pageId),choice=select(WHEN_HIDDEN,p.whenHidden||'',()=>{});
  formDialog('When '+p.name+' isn’t showing',[field('This page',choice),
    el('p','sub','A paused page stops drawing until you swipe to it. Its readings and history carry on. Display & touch '+(general().pauseHidden===false?'keeps pages running':'pauses pages')+' at the moment.')],
  ()=>{if(!change(()=>{const target=config.pages.find(v=>v.id===pageId);if(!target)throw Error('That page is gone.');if(choice.value)target.whenHidden=choice.value;else delete target.whenHidden}))throw Error('The choice wasn’t saved.')});
}
// A page's wallpaper: a picture, how dark it sits behind the page, and how much of it shows
// through the tiles. The sample shows the draft; Save applies it, so Undo can take it back.
function editWallpaper(pageId){
  const p=config.pages.find(v=>v.id===pageId);if(!p)return;
  const saved=pageWallpaper(p);
  const draft={image:saved?.image||'',dim:saved?.dim??DEFAULT_DIM,tiles:saved?.tiles||DEFAULT_TILES};
  const sample=el('div','wallpaper-sample');sample.setAttribute('aria-hidden','true');
  sample.append(el('i'),el('i'),el('i'),el('span','wallpaper-empty','No picture chosen'));
  const status=el('small','sub wallpaper-status');status.setAttribute('role','status');
  const choose=button('Choose picture…',async()=>{
    choose.disabled=true;status.textContent='';
    try{const image=await invoke('wallpaper_import');if(image){draft.image=image;paint()}}
    catch(e){status.textContent=String(e?.message||e)}
    finally{choose.disabled=false}
  });
  const actions=row(choose);
  if(saved)actions.append(button('Remove wallpaper',()=>{d.close();change(()=>{const target=config.pages.find(v=>v.id===pageId);if(target)delete target.wallpaper})}));
  const dim=el('input');dim.type='range';dim.min=0;dim.max=80;dim.step=5;dim.id='wallpaper-dim';dim.value=Math.round(draft.dim*100);
  const dimValue=el('span','wallpaper-value');
  dim.oninput=()=>{draft.dim=dim.valueAsNumber/100;paint()};
  const dimRow=el('div','wallpaper-dim-row');dimRow.append(dim,dimValue);
  const tiles=el('div','swatches text wallpaper-tiles');tiles.setAttribute('role','radiogroup');tiles.setAttribute('aria-label','Tiles');
  for(const [key,label] of TILE_STYLES){const b=button(label,()=>{draft.tiles=key;paint()},'swatch-choice');b.setAttribute('role','radio');b.dataset.key=key;tiles.append(b)}
  const tilesField=el('div','field');tilesField.append(el('span','','Tiles'),tiles);
  function paint(){
    sample.classList.toggle('has-image',!!draft.image);
    sample.style.setProperty('--wallpaper',draft.image?'url("'+wallpaperUrl(draft.image)+'")':'none');
    sample.style.setProperty('--wallpaper-dim',String(draft.dim));
    sample.style.setProperty('--tile-alpha',String(tileAlpha(draft.tiles)));
    choose.textContent=draft.image?'Choose another picture…':'Choose picture…';
    dimValue.textContent=Math.round(draft.dim*100)+'%';
    dim.disabled=!draft.image;
    for(const b of tiles.children){b.setAttribute('aria-checked',String(b.dataset.key===draft.tiles));b.disabled=!draft.image}
  }
  paint();
  const d=formDialog('Wallpaper · '+p.name,[sample,actions,status,field('Dim the picture',dimRow),tilesField,
    el('small','sub','The picture shows around the tiles and through Tinted and See-through tiles. A widget that fills its whole section, or the whole page, draws its own background over it.')],
  ()=>{
    if(!draft.image)throw Error('Choose a picture first.');
    if(!change(()=>{const target=config.pages.find(v=>v.id===pageId);if(!target)throw Error('That page is gone.');target.wallpaper={...draft}}))throw Error('The wallpaper wasn’t saved.');
  });
  d.classList.add('wallpaper-dialog');
}
let pinsLoaded=false;
// Pin a page or section from Pages & layouts: the same sheet as Display & touch.
async function pinFrom(preset){
  try{
    await reloadPins();
    if(!signals.display)signals.display=await invoke('display_info');
  }catch(e){return notice(String(e.message||e))}
  openPinSheet(preset,()=>render());
}
function configureWidget(kind,slot,save,title){
  if(kind==='photos')editPhotos(slot.photoDisplay,photoDisplay=>save({photoDisplay}),{title});
  else editShortcuts(slot.kind==='shortcuts'?shortcutPins(slot):[],shortcutPins=>save({shortcutPins}),{title});
}
function configureSection(p,i,kind='shortcuts'){
  const previous=p.slots[i],before=JSON.stringify(previous);
  configureWidget(kind,previous,properties=>{
    config=state();
    const target=config.pages.find(v=>v.id===p.id),position=target?.slots.findIndex(v=>v.id===previous.id)??-1;
    if(position<0||JSON.stringify(target.slots[position])!==before)throw Error('This section changed. Close and select it again.');
    change(()=>{
      target.slots[position]={...assignWidget(config,kind,previous),...properties};
      chosen=p.id;index=position;activate(target);
    });
  },titles[kind]+' · '+p.name+' · Section '+(i+1));
}
// The selected placement's panel. Connection, layout and widget-specific actions apply
// at once. Colors and package settings are a draft that previews on the Edge until
// Save or Discard; selecting another placement or leaving the tab discards it.
let placementDraft=null;
function discardDraft(){if(placementDraft){placementDraft=null;clearPreview()}}
const HEX=/^#[0-9a-f]{6}$/i;
function placementPanel(p,i,s,assign,vertical){
  const custom=config.plugins.find(v=>v.id===s.kind),feed=custom?.feed||s.kind;
  const name=s.kind==='empty'?'Empty section':widgetInfo(config,s.kind)?.title||titles[s.kind]||custom?.title||'Missing widget';
  const box=el('section','panel placement-panel');box.setAttribute('aria-label','Placement: '+name);
  const head=el('header','placement-head'),label=el('div','placement-name');
  label.append(el('strong','',name),el('small','sub',p.name+' · '+(p.slots.length===1?'fills the page':'section '+(i+1)+' of '+p.slots.length)));
  head.append(tag(s.kind),label,button(s.kind==='empty'?'Add widget':'Change',()=>pickWidget(config,kind=>assign(i,kind),{stateOf})));
  box.append(head);
  const group=(title,...children)=>{const g=el('section','placement-group');g.setAttribute('aria-label',title);g.append(el('h3','',title),...children);return g};

  // Applies at once.
  if(Object.hasOwn(sourceNames,feed)){
    const chips=el('div','placement-chips');chips.setAttribute('role','radiogroup');chips.setAttribute('aria-label','Connection');
    for(const c of connectionsFor(config,s.kind)){
      const chip=button('',()=>change(()=>s.source=c.id),'chip');
      chip.setAttribute('role','radio');chip.setAttribute('aria-checked',String(s.source===c.id));
      chip.append(el('i','chip-dot'),el('span','',connectionLabel(c)));chips.append(chip);
    }
    const sources=el('div','placement-chips-row');sources.append(chips,decorated('Add',()=>sourceForm(s.kind),'plus','chip add-chip'));
    box.append(group('Connection',sources,button('Connections & defaults',()=>widgetSettings(s.kind),'quiet')));
  }
  const options=[];
  if(slackWidgets[s.kind]?.field){
    const spec=slackWidgets[s.kind],control=input(s.slackTarget||'');control.placeholder=spec.hint;control.maxLength=512;
    options.push(field(spec.field,control),button('Apply',()=>{
      if(!slackTarget(s.kind,control.value))return notice('Enter a valid '+spec.field.toLowerCase()+'.');
      change(()=>s.slackTarget=control.value.trim());
    }));
  }
  if(s.kind==='markets')options.push(field('Featured symbol',marketPicker(s,marketSymbol=>change(()=>s.marketSymbol=marketSymbol))),button('Edit watchlist',()=>editWatchlist(s,props=>change(()=>Object.assign(s,props)))));
  if(s.kind==='photos')options.push(button('Configure photos',()=>configureSection(p,i,'photos')));
  if(s.kind==='shortcuts'){
    const items=shortcutPins(s);
    options.push(el('p','sub',items.length?items.map(v=>v.name).join(' · '):'No shortcuts selected.'),button('Choose shortcuts',()=>configureSection(p,i)));
  }
  if(slackWidgets[s.kind]||['spotify','applemusic','googledesk'].includes(s.kind))options.push(button('Widget settings',()=>widgetSettings(s.kind)));
  if(systemKinds.includes(s.kind))options.push(lookPicker(styleOf(s),x=>change(()=>s.systemStyle=x)));
  if(systemKinds.includes(s.kind))options.push(refreshPicker(refreshOf(s),x=>change(()=>s.refresh=x)));
  if(s.kind==='disk'){
    const choice=select([['','Startup volume']],s.volume,x=>change(()=>s.volume=x));options.push(field('Volume',choice));
    invoke('read_metrics').then(m=>{for(const d of m?.disks||[])choice.add(new Option(d.mount,d.mount));choice.value=s.volume}).catch(()=>{});
  }
  if(options.length)box.append(group('Options',...options));
  const edits=row(decorated('Split',()=>change(()=>split(p,i,vertical?'row':'column')),'split'),decorated('Stack',()=>change(()=>split(p,i,vertical?'column':'row')),'stack'));
  if(s.kind!=='empty')edits.append(button('Pin to desktop…',()=>pinFrom({page:p.id,slot:s.id})));
  box.append(group('Section',edits));

  // A draft that previews on the Edge.
  const colors=followsColors(s.kind,{slack:!!slackWidgets[s.kind],custom,bundled:packageInfo.get(s.kind)});
  const own=custom?.apiVersion===2?custom:packageInfo.get(s.kind),pkg=own?.settings?.length?own:null;
  if(!colors&&!pkg){discardDraft();return box}
  // What the slot holds now; the draft keeps the snapshot it started from as its base.
  const savedValues=slot=>({colors:{theme:isTheme(slot.colors?.theme)?slot.colors.theme:null,primary:slot.colors?.primary||null,accent:slot.colors?.accent||null},
    packageSettings:pkg?settingValues(pkg.settings,slot.packageSettings):null});
  if(placementDraft?.slot!==s.id||placementDraft.kind!==s.kind){
    discardDraft();
    const base=savedValues(s);
    placementDraft={slot:s.id,kind:s.kind,base:structuredClone(base),...base};
  }else rebaseDraft(placementDraft,savedValues(s)); // Saved elsewhere since, such as from the Edge's gear.
  const draft=placementDraft,gen=general(),pickers={},last={};
  const values=v=>JSON.stringify([placementOverride(v.colors,gen),pkg?settingValues(pkg.settings,v.packageSettings):null]);
  const dirty=()=>values(draft)!==values(s);
  const drafted=el('div','placement-draft'),bar=el('div','placement-bar'),paints=[];
  bar.setAttribute('role','status');
  const update=()=>{
    for(const paint of paints)paint();
    if(dirty())writePreview(s.id,{colors:draft.colors,packageSettings:pkg?settingValues(pkg.settings,draft.packageSettings):undefined});
    else clearPreview();
    drawBar();
  };
  // Save to the latest stored layout, as long as this section still holds this widget.
  const persist=next=>{
    const fresh=state(),target=fresh.pages.find(v=>v.id===p.id),position=target?.slots.findIndex(v=>v.id===s.id)??-1;
    if(position<0||target.slots[position].kind!==s.kind){notice('This section changed. Select it again.');discardDraft();syncEditor();return}
    // Write the layout before dropping the preview, so the Edge never flashes the old
    // values: the panel that change() redraws finds no difference and clears it.
    config=fresh;placementDraft=null;
    const saved=change(()=>{
      const slot={...target.slots[position]};
      if('colors' in next){if(next.colors)slot.colors=next.colors;else delete slot.colors}
      if('packageSettings' in next)slot.packageSettings=next.packageSettings;
      target.slots[position]=slot;chosen=p.id;index=position;activate(target);
    });
    if(!saved){clearPreview();render()}
  };
  const save=()=>{
    // The Mac's color panel may not have reported the last choice yet.
    for(const [key,picker] of Object.entries(pickers))if(last[key]==='custom'&&HEX.test(picker.value))draft.colors[key]=picker.value.toLowerCase();
    // Keep only this draft's own changes on top of what's stored now.
    const stored=state().pages.find(v=>v.id===p.id)?.slots.find(v=>v.id===s.id);
    if(stored?.kind===s.kind)rebaseDraft(draft,savedValues(stored));
    const next={};
    if(colors)next.colors=placementOverride(draft.colors,gen);
    if(pkg)next.packageSettings=settingValues(pkg.settings,draft.packageSettings);
    persist(next);
  };
  function drawBar(){
    const changed=dirty();bar.classList.toggle('dirty',changed);bar.replaceChildren();
    if(changed)bar.append(el('span','bar-note','Previewing on the Edge · not saved'),button('Discard',()=>{discardDraft();render()}),button('Save',save,'primary'));
    else if(colors&&placementOverride(s.colors,gen))bar.append(el('span','bar-note','This placement has its own look.'),button('Use app theme',()=>persist({colors:null})));
    else bar.append(el('span','bar-note',colors?'Follows the app theme in Appearance. Changes preview on the Edge.':'Changes preview on the Edge.'));
  }
  if(colors){
    const swatches=(title,key,choices)=>{
      const list=el('div','swatches '+(key==='accent'?'highlight':'text'));
      list.setAttribute('role','radiogroup');list.setAttribute('aria-label',title+' color');
      const pick=value=>{draft.colors[key]=value;update()};
      for(const [choice,value] of [['App color',null],...choices]){
        const b=button('',()=>{last[key]='swatch';pick(value)},'swatch-choice');
        b.setAttribute('role','radio');
        // The first swatch follows the app, or this placement's own theme while it has one.
        paints.push(()=>{
          const follow=placementColors({colors:{theme:draft.colors.theme}},gen)[key];
          b.style.setProperty('--swatch',value||follow);
          b.setAttribute('aria-label',value?choice+' '+value:(draft.colors.theme?'Theme color ':'App color ')+follow);b.title=b.getAttribute('aria-label');
        });
        if(key==='accent'){if(!value)b.append(el('span','auto','AUTO'))}
        else b.append(el('span','aa','Aa'),el('span','',choice));
        paints.push(()=>b.setAttribute('aria-checked',String((draft.colors[key]||null)===value)));
        list.append(b);
      }
      const own=el('label','swatch-choice custom'),picker=el('input');
      picker.type='color';picker.setAttribute('aria-label','Custom '+title.toLowerCase()+' color');
      // The Mac's color panel may report a choice with input or only with change.
      picker.onclick=()=>{last[key]='custom'};
      picker.oninput=picker.onchange=()=>{last[key]='custom';if(HEX.test(picker.value))pick(picker.value.toLowerCase())};
      pickers[key]=picker;
      own.append(picker,el('span','',key==='accent'?'+':'Custom'));
      paints.push(()=>{
        const value=draft.colors[key],mine=!!value&&!choices.some(([,c])=>c===value);
        own.classList.toggle('checked',mine);
        if(mine)own.style.setProperty('--swatch',value);else own.style.removeProperty('--swatch');
        if(document.activeElement!==picker)picker.value=value||placementColors({colors:{theme:draft.colors.theme}},gen)[key];
      });
      list.append(own);
      return list;
    };
    // Only the colors this widget shows: a text-only tile has no Highlight to choose.
    const keys=colorKeys(s.kind,{slack:!!slackWidgets[s.kind],custom,bundled:packageInfo.get(s.kind)}),rows=[];
    // A theme of its own, or the app's. It resets this placement's colors to the theme's.
    const themed=select([['','App theme · '+themeOf(gen.theme).name],...THEMES.map(t=>[t.id,t.name])],draft.colors.theme||'',id=>{
      Object.assign(draft.colors,{theme:id||null,primary:null,accent:null});update();
    });
    themed.setAttribute('aria-label','Theme');paints.push(()=>{themed.value=draft.colors.theme||''});
    rows.push(el('span','placement-label','Theme'),themed);
    if(keys.includes('accent'))rows.push(el('span','placement-label','Highlight'),swatches('Highlight','accent',HIGHLIGHTS));
    if(keys.includes('primary'))rows.push(el('span','placement-label','Text'),swatches('Text','primary',TEXTS));
    drafted.append(group('Color',...rows));
  }
  if(pkg){
    // This placement's values, and how far they are from the widget's defaults.
    const defaults=defaultValues(config,s.kind,pkg.settings),scope=el('div','settings-scope'),delta=el('small','sub');
    const reset=button('Use widget defaults',()=>persist({packageSettings:defaultValues(config,s.kind,pkg.settings)}),'quiet');
    scope.append(el('span','scope-tag here','This placement'),delta,reset);
    paints.push(()=>{const n=differences(pkg.settings,settingValues(pkg.settings,draft.packageSettings),defaults);delta.textContent=n?n+' '+(n===1?'setting differs':'settings differ')+' from the widget’s defaults':'Same as the widget’s defaults';reset.hidden=!n||dirty()});
    drafted.append(group('Widget settings',scope,settingsForm({schema:pkg.settings,languages:languagesOf(s.kind),draft:draft.packageSettings,webview:pkg.webview?.address||'',brand:pkg.title,icon:'/widget-icon/'+encodeURIComponent(pkg.id),choices:{kind:s.kind,source:s.source||''},onChange:update})));
  }
  drafted.append(bar);box.append(drafted);
  update();
  return box;
}
// The live stage: the dashboard itself, scaled into Pages & layouts, under a click
// target for each section. It renders a full-screen widget at the Edge's real size, as
// the display does, and shows a placement's draft colors and settings with it.
const EDGE=[2560,720];
let stage=null;
function liveStage(){
  if(stage?.panel.isConnected)return stage;
  const panel=el('section','panel editor-stage'),bar=el('div','stage-bar'),screen=el('div','live-screen'),caption=el('div','row stage-caption');
  const frame=el('iframe','live-frame'),hits=el('div','stage-hits'),cuts=el('div','stage-cuts');
  frame.title='Live page';frame.src='index.html';frame.tabIndex=-1;frame.setAttribute('aria-hidden','true');
  // The Edge is showing another page (swiped there): offer to bring this one back.
  const note=el('div','stage-note');
  note.append(el('span','','The Edge is showing another page.'),button('Show this page',()=>{const target=config.pages.find(v=>v.id===st.page);if(target)activate(target)},'primary'));
  screen.append(frame,hits,cuts,note);panel.append(bar,screen,caption);
  const st={panel,bar,screen,caption,frame,hits,cuts,page:null};
  const fit=()=>{
    const vertical=general().vertical,native=frame.hasAttribute('data-native-viewport');
    const [w,h]=native?(vertical?[EDGE[1],EDGE[0]]:EDGE):dimensions(vertical);
    screen.dataset.vertical=String(vertical);
    frame.style.width=w+'px';frame.style.height=h+'px';
    frame.style.transform='translate(-50%,-50%) scale('+(Math.min(screen.clientWidth/w,screen.clientHeight/h)||0)+')';
    st.place();
  };
  st.grid=()=>frame.contentDocument?.querySelector('.tile-grid[data-page="'+CSS.escape(st.page||'')+'"]:not([hidden])');
  // Lay each click target over its section as the dashboard drew it, and each cut's line in the gap.
  st.place=()=>{
    const doc=frame.contentDocument,grid=st.grid();
    const tiles=grid?[...grid.children].filter(n=>n.classList.contains('tile')):[];
    const fr=frame.getBoundingClientRect(),sr=screen.getBoundingClientRect(),scale=fr.width/(frame.offsetWidth||1);
    for(const hit of hits.children){
      const r=tiles[+hit.dataset.index]?.getBoundingClientRect();
      hit.hidden=!r?.width;if(hit.hidden)continue;
      Object.assign(hit.style,{left:fr.left-sr.left+r.left*scale+'px',top:fr.top-sr.top+r.top*scale+'px',width:r.width*scale+'px',height:r.height*scale+'px'});
    }
    const boxOf=ids=>[...hits.children].filter(h=>!h.hidden&&ids.includes(h.dataset.id)).map(h=>({l:h.offsetLeft,t:h.offsetTop,r:h.offsetLeft+h.offsetWidth,b:h.offsetTop+h.offsetHeight}));
    for(const line of cuts.children){
      const a=boxOf(line.cut.before),b=boxOf(line.cut.after),all=[...a,...b];
      line.hidden=!a.length||!b.length;if(line.hidden)continue;
      const span=(from,to)=>[Math.min(...all.map(v=>v[from])),Math.max(...all.map(v=>v[to]))];
      const middle=(from,to)=>(Math.max(...a.map(v=>v[to]))+Math.min(...b.map(v=>v[from])))/2;
      if(line.across){const [t,e]=span('t','b');Object.assign(line.style,{left:middle('l','r')+'px',top:t+'px',height:e-t+'px'})}
      else{const [l,e]=span('l','r');Object.assign(line.style,{top:middle('t','b')+'px',left:l+'px',width:e-l+'px'})}
    }
    const elsewhere=!tiles.length&&!!doc?.querySelector('.tile-grid[data-page="'+CSS.escape(st.page||'')+'"]');
    screen.dataset.state=tiles.length?'ready':elsewhere?'elsewhere':'loading';
  };
  frame.addEventListener('dashboardfit',fit);
  const resize=new ResizeObserver(fit);resize.observe(screen);
  const off=onGeneral(fit);
  // The dashboard redraws as data arrives and pages switch; follow it while the stage is shown.
  const timer=setInterval(()=>{if(panel.isConnected)st.place();else{clearInterval(timer);resize.disconnect();off();if(stage===st)stage=null}},400);
  frame.addEventListener('load',fit);
  stage=st;
  return st;
}
// A preset with room for every widget applies at once. A smaller one first shows where
// each widget goes and asks where the ones that don't fit should go.
function choosePreset(p,key){
  const plan=resizePlan(p,key);
  if(!plan.overflow.length)return change(()=>resize(p,key));
  const name=kind=>widgetInfo(config,kind)?.title||titles[kind]||'Widget';
  const sections=count=>count+' '+(count===1?'section':'sections');
  const line=(s,where)=>{const r=el('div','preset-move');r.append(tag(s.kind),el('span','',name(s.kind)),el('span','preset-arrow','→'),where);return r};
  const kept=plan.kept.map((s,i)=>line(s,el('span','sub','Section '+(i+1))));
  // Pages with room, then a new page, then off this page.
  const others=config.pages.filter(v=>v.id!==p.id&&freeSections(v));
  const choices=s=>[...others.map(v=>['page:'+v.id,v.name+' · '+sections(freeSections(v))+' free']),['new','A new page'],['remove','Remove from '+p.name]];
  const picks=new Map();
  const moved=plan.overflow.map(s=>{
    const choice=select(choices(s),others.length?'page:'+others[0].id:'new',()=>{});
    choice.setAttribute('aria-label','Where '+name(s.kind)+' goes');picks.set(s.id,choice);
    return line(s,choice);
  });
  const intro=el('p','',plan.kept.length+' of '+(plan.kept.length+plan.overflow.length)+' widgets keep a section on '+p.name+'. Choose where the '+(plan.overflow.length===1?'other one goes.':'other '+plan.overflow.length+' go.'));
  const dialog=formDialog(p.name+': '+key+' layout',[intro,...kept,el('h3','','Doesn’t fit'),...moved,el('p','sub','Moved widgets keep their settings and connections. Undo puts everything back.')],()=>{
    const moves={};
    for(const s of plan.overflow){
      const value=picks.get(s.id).value;
      moves[s.id]=value==='remove'?{remove:true}:value==='new'?{newPage:name(s.kind)}:{page:value.slice(5)};
    }
    let failure;
    const live=()=>config.pages.find(v=>v.id===p.id);
    if(!change(()=>{try{resizeMoving(config,live(),key,moves)}catch(e){failure=e;throw e}}))throw failure||Error('This page changed. Choose the layout again.');
  },'Apply layout');
  dialog.classList.add('preset-dialog');
}
// Pages & layouts' page picker: one row with the current page, a menu of every page, and Add page.
// The menu stays open across redraws (reordering, renaming) until a page is chosen or it is dismissed.
let pageMenuOpen=false,pageQuery='';
let trayQuery='',trayScroll=0;
function pageStrip(p){
  const strip=el('div','page-strip'),position=config.pages.indexOf(p);
  const choose=item=>{pageMenuOpen=false;pageQuery='';chosen=item.id;index=0;activate(item);render()};
  const kinds=item=>[...new Set(item.slots.map(s=>s.kind).filter(k=>k!=='empty'))];
  const widgetIcons=item=>{const box=el('span','page-widgets');box.setAttribute('aria-hidden','true');const list=kinds(item);for(const k of list.slice(0,5))box.append(tag(k));if(list.length>5)box.append(el('span','page-more','+'+(list.length-5)));return box};
  const widgetNames=item=>kinds(item).map(k=>titles[k]||widgetInfo(config,k)?.title||k);
  const picker=el('div','page-picker'+(pageMenuOpen?' open':''));
  const toggle=button('',()=>{pageMenuOpen=!pageMenuOpen;if(!pageMenuOpen)pageQuery='';render()},'page-picker-toggle');
  toggle.append(el('span','page-number',String(position+1)),el('span','page-name',p.name),widgetIcons(p),icon('chevron'));
  toggle.setAttribute('aria-haspopup','listbox');toggle.setAttribute('aria-expanded',String(pageMenuOpen));
  toggle.setAttribute('aria-label','Page '+(position+1)+' of '+config.pages.length+': '+p.name+'. Choose page');
  const step=delta=>{const next=config.pages[(position+delta+config.pages.length)%config.pages.length];choose(next)};
  const prev=button('‹',()=>step(-1),'page-step'),next=button('›',()=>step(1),'page-step');
  prev.setAttribute('aria-label','Previous page');next.setAttribute('aria-label','Next page');prev.title='Previous page';next.title='Next page';
  const count=el('span','page-count','page '+(position+1)+' of '+config.pages.length);
  picker.append(toggle);
  if(pageMenuOpen){
    const menu=el('div','page-menu'),search=input(pageQuery),list=el('div','page-menu-list');
    search.type='search';search.placeholder='Filter pages or widgets';search.setAttribute('aria-label','Filter pages');
    const searchBox=el('div','search-box');searchBox.append(icon('find'),search);
    list.setAttribute('role','listbox');list.setAttribute('aria-label','Pages');
    // The click that follows a drag isn't a choice, and a double-click's first one waits for
    // the second: choosing closes the menu.
    let dragged=false,choosing=0;
    const pick=(item,e)=>{clearTimeout(choosing);if(dragged||e.detail>1)return;if(e.detail===1)choosing=setTimeout(()=>choose(item),250);else choose(item)};
    const fill=()=>{
      const query=pageQuery.trim().toLowerCase();
      const rows=[];
      config.pages.forEach((item,at)=>{
        const names=widgetNames(item);
        if(query&&!item.name.toLowerCase().includes(query)&&!names.some(n=>n.toLowerCase().includes(query)))return;
        const active=item.id===p.id,option=button('',e=>pick(item,e),'page-option'+(active?' selected':''));
        option.setAttribute('role','option');option.setAttribute('aria-selected',String(active));
        if(active)option.setAttribute('aria-current','page');
        option.append(el('span','page-number',String(at+1)),el('span','page-name',item.name),widgetIcons(item));
        option.title=(names.length?names.join(', '):'No widgets')+'\nDouble-click to rename'+(query?'':'. Drag to reorder.');
        option.ondblclick=e=>{e.preventDefault();clearTimeout(choosing);nameDialog('Rename page',item.name,name=>renamePage(item.id,name))};
        option.ondblclick=e=>{e.preventDefault();clearTimeout(choosing);nameDialog('Rename page',item.name,name=>change(()=>{item.name=name}))};
        // Reordering a filtered list would be ambiguous, so only the full list drags.
        if(!query){
          option.addEventListener('pointerdown',e=>reorderDrag(e,option,list,options,to=>change(()=>movePage(config,item.id,to)),
            ()=>{dragged=true;setTimeout(()=>dragged=false,0)}));
        }
        rows.push(option);
      });
      list.replaceChildren(...(rows.length?rows:[el('p','sub page-empty','No pages match')]));
    };
    search.oninput=()=>{pageQuery=search.value;fill()};
    const options=()=>[...list.querySelectorAll('.page-option')];
    menu.onkeydown=e=>{
      const all=options(),at=all.indexOf(document.activeElement);
      if(e.key==='Escape'){e.preventDefault();pageMenuOpen=false;pageQuery='';render();main.querySelector('.page-picker-toggle')?.focus();return}
      // Option (Alt) with an arrow moves the page itself.
      if(e.altKey&&(e.key==='ArrowDown'||e.key==='ArrowUp')&&at>=0&&!pageQuery.trim()){
        e.preventDefault();const to=at+(e.key==='ArrowDown'?1:-1);
        if(to>=0&&to<all.length){change(()=>movePage(config,config.pages[at].id,to));main.querySelectorAll('.page-option')[to]?.focus()}
        return;
      }
      if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();const n=e.key==='ArrowDown'?(at<0?0:Math.min(at+1,all.length-1)):(at<=0?-1:at-1);if(n<0)search.focus();else all[n]?.focus();return}
      if(e.key==='Enter'&&document.activeElement===search){e.preventDefault();all[0]?.click()}
    };
    fill();
    menu.append(searchBox,list,el('p','sub page-menu-hint','Double-click to rename · drag to reorder'));
    picker.append(menu);
    // A click anywhere else closes the menu.
    const outside=e=>{if(!picker.isConnected){document.removeEventListener('pointerdown',outside,true);return}if(!picker.contains(e.target)){document.removeEventListener('pointerdown',outside,true);if(pageMenuOpen){pageMenuOpen=false;pageQuery='';render()}}};
    document.addEventListener('pointerdown',outside,true);
  }
  const add=button('+ Add page',()=>{pageMenuOpen=false;pageQuery='';change(()=>{const next=appendPage(config);chosen=next.id;index=0;activate(next)})},'primary');
  const tools=el('div','page-tools');tools.append(add);
  strip.append(prev,picker,next,count,tools);
  return strip;
}
function layouts(){
  const p=page();index=Math.min(index,p.slots.length-1);
  const strip=pageStrip(p);
  // Edit the page as it is now: the layout may have been reloaded since this was drawn.
  const live=()=>config.pages.find(v=>v.id===p.id)||p;
  const assign=(i,kind)=>{
    if(!['photos','shortcuts'].includes(kind))return change(()=>{const page=live();page.slots[i]=assignWidget(config,kind,page.slots[i]);index=i});
    configureSection(live(),i,kind);
  };
  const vertical=general().vertical,st=liveStage();st.page=p.id;
  // Arranging: a drag of a section, or Option (Alt) with an arrow key, moves its widget.
  const nameOf=s=>s.kind==='empty'?'Empty section':titles[s.kind]||config.plugins.find(x=>x.id===s.kind)?.title||handoffTitle(config,s.kind)||'Missing plugin';
  const sections=()=>[...st.hits.children].filter(h=>!h.hidden).map(h=>({id:h.dataset.id,name:h.dataset.name,empty:h.classList.contains('empty'),rect:h.getBoundingClientRect()}));
  const place=(page,moved,target,side)=>side==='center'?swapSections(page,moved,target):dockSection(page,moved,target,pageSide(side,vertical));
  // A drop that would leave the page as it is, or a section too small, isn't offered.
  const can=(moved,target,side)=>{
    const was=live(),next=structuredClone(was),shape=v=>JSON.stringify(regions(v).map((r,i)=>[v.slots[i].id,...[r.x,r.y,r.w,r.h].map(n=>n.toFixed(4))]).sort());
    try{place(next,moved,target,side)}catch{return false}
    return shape(next)!==shape(was);
  };
  const arrange=(moved,target,side)=>change(()=>{const page=live();place(page,moved,target,side);index=page.slots.findIndex(v=>v.id===moved)});
  const nudge=(e,moved)=>{
    const dir={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
    if(!dir||!e.altKey)return;
    e.preventDefault();
    const all=sections(),middle=r=>[r.left+r.width/2,r.top+r.height/2],[x,y]=middle(all.find(v=>v.id===moved).rect);
    const far=v=>{const [a,b]=middle(v.rect),along=(a-x)*dir[0]+(b-y)*dir[1],aside=Math.abs((a-x)*dir[1])+Math.abs((b-y)*dir[0]);return along>1&&aside<=along*2?along+aside:Infinity};
    const next=all.filter(v=>v.id!==moved&&far(v)<Infinity).sort((a,b)=>far(a)-far(b))[0];
    if(next&&arrange(moved,next.id,'center'))st.hits.querySelector('[data-id="'+CSS.escape(moved)+'"]>.stage-select')?.focus();
  };
  // The click that follows a drag doesn't select.
  let dragged=false;
  // A click target over each section of the live page: select, add, remove, or drop a widget.
  st.hits.replaceChildren(...p.slots.map((s,i)=>{
    const empty=s.kind==='empty';
    const name=nameOf(s);
    const hit=el('div','stage-hit'+(i===index?' selected':'')+(empty?' empty':''));Object.assign(hit.dataset,{index:i,id:s.id,name});hit.hidden=true;
    const b=button('',()=>{if(dragged)return;index=i;render();if(empty)pickWidget(config,kind=>assign(i,kind),{stateOf})},'stage-select');
    b.setAttribute('aria-pressed',String(i===index));b.setAttribute('aria-label',(empty?'Add a widget to':name+',')+' section '+(i+1));
    // A widget dragged from the tray: the section under it lights up and says what a drop does.
    hit.dataset.drop=empty?'Drop to place here':'Drop to replace '+name;
    const label=el('span','stage-label');label.append(empty?icon('plus'):tag(s.kind),el('span','',empty?'Add widget':name));
    hit.append(b,label);
    if(!empty&&p.slots.length>1){
      b.title='Drag onto another widget to swap them, or to a side of it or of the page to place it there. '+(onMac?'Option':'Alt')+' with an arrow key swaps too.';
      b.onkeydown=e=>nudge(e,s.id);
      b.addEventListener('pointerdown',e=>sectionDrag(e,hit,{id:s.id,label,screen:st.screen,sections,can:(target,side)=>can(s.id,target,side),
        drop:(target,side)=>arrange(s.id,target,side),done:()=>{dragged=true;setTimeout(()=>dragged=false,0)}}));
    }
    if(i===index){
      const handle=(cls,symbol,text,dir,before)=>{const h=button('',()=>change(()=>{split(live(),i,dir,before);if(before)index=i+1}),'stage-handle '+cls);h.append(icon(symbol));h.title=text;h.setAttribute('aria-label',text+' section '+(i+1));return h};
      const across=vertical?'row':'column',down=vertical?'column':'row';
      hit.append(handle('split before','split','Add a section on the left of',across,true),handle('split','split','Add a section on the right of',across),
        handle('stack before','stack','Add a section above',down,true),handle('stack','stack','Add a section below',down));
    }
    if(!empty||p.slots.length>1){
      const text=empty?'Remove empty section '+(i+1):'Remove '+name+' from section '+(i+1);
      const remove=button('✕',()=>{if(empty)change(()=>{const page=live();removeSection(page,i);index=Math.min(i,page.slots.length-1)});else assign(i,'empty')},'cell-remove');
      remove.title=text;remove.setAttribute('aria-label',text);hit.append(remove);
    }
    return hit;
  }));
  // The lines between sections: drag one, or focus it and use the arrow keys, to resize what is beside it.
  const lines=dividers(p),percent=v=>Math.round(v*100)+' %';
  st.cuts.replaceChildren(...lines.map((cut,n)=>{
    const across=(cut.axis==='x')!==vertical,line=el('div','stage-cut '+(across?'across':'down')),share=el('span','cut-share');
    Object.assign(line,{cut,across,tabIndex:0,hidden:true,title:'Drag to resize. Double-click to make both sides equal.'});
    line.append(share);line.setAttribute('role','separator');line.setAttribute('aria-orientation',across?'vertical':'horizontal');
    const names=ids=>ids.map(v=>nameOf(p.slots.find(q=>q.id===v))).join(', ');
    line.setAttribute('aria-label','Between '+names(cut.before)+' and '+names(cut.after));
    for(const [key,v] of [['now',cut.at],['min',cut.min],['max',cut.max]])line.setAttribute('aria-value'+key,String(Math.round(v*100)));
    const show=boxes=>{const grid=st.grid();if(grid)layout(grid,p.preset,boxes,vertical);st.place()};
    const keep=at=>{if(change(()=>moveDivider(live(),cut,at)))st.cuts.children[n]?.focus({preventScroll:true})};
    line.ondblclick=()=>keep((cut.start+cut.end)/2);
    line.onkeydown=e=>{
      const step={ArrowLeft:-1,ArrowUp:-1,ArrowRight:1,ArrowDown:1}[e.key];
      if(step&&(e.key==='ArrowLeft'||e.key==='ArrowRight')===across){e.preventDefault();keep(cut.at+step*.02)}
    };
    line.addEventListener('pointerdown',e=>{
      const grid=st.grid()?.getBoundingClientRect(),fr=st.frame.getBoundingClientRect(),scale=fr.width/(st.frame.offsetWidth||1);
      if(grid)cutDrag(e,line,{cut,across,length:(across?grid.width:grid.height)*scale,others:lines.filter(v=>v!==cut&&v.axis===cut.axis).map(v=>v.at),
        preview:at=>{const next=structuredClone(p);moveDivider(next,cut,at);show(next.regions);share.textContent=percent(at-cut.start)+' · '+percent(cut.end-at)},
        drop:keep,cancel:()=>show(p.regions)});
    });
    return line;
  }));
  st.place();
  const presetGrid=el('div','preset-grid');
  for(const key of Object.keys(presets)){
    const visual=el('span','preset-diagram');visual.setAttribute('aria-hidden','true');
    const cells=presets[key].reduce((a,b)=>a+b,0);
    for(let n=0;n<cells;n++)visual.append(el('i'));
    layout(visual,key,undefined,vertical);
    const control=button(key,()=>choosePreset(p,key),p.preset===key&&!p.regions?'selected':'');
    control.prepend(visual);control.setAttribute('aria-pressed',String(p.preset===key&&!p.regions));presetGrid.append(control);
  }
  const work=el('div','layout-work'),left=el('div','layout-stage');
  // The page's tools sit with the pager: its shape, its options and Undo, then Add page.
  const shape=el('details','shape-menu');shape.dataset.menu='';
  const shapeName=p.regions?'Custom':p.preset;
  const shapeToggle=el('summary','shape-toggle');shapeToggle.append(el('span','','Shape · '+shapeName),icon('chevron'));
  shapeToggle.setAttribute('aria-label','Layout shape: '+shapeName);
  presetGrid.setAttribute('role','group');presetGrid.setAttribute('aria-label','Layout presets');
  presetGrid.append(el('p','sub shape-hint','Or arrange it yourself: drag a widget onto another to swap them, or to a side to place it there. Drag the line between two to resize them.'));
  shape.append(shapeToggle,presetGrid);
  strip.querySelector('.page-tools').prepend(shape,pageControls(p));
  const preview=previewButton();preview.classList.remove('primary');strip.querySelector('.page-tools').append(preview);
  st.bar.replaceChildren();
  // The shelf under the Edge: a dot for each page, as the Edge's own page indicator.
  const dots=el('div','shelf-dots');dots.setAttribute('role','group');dots.setAttribute('aria-label','Pages');
  config.pages.forEach((item,at)=>{
    const dot=button('',()=>{pageMenuOpen=false;chosen=item.id;index=0;activate(item);render()},'shelf-dot'+(item.id===p.id?' active':''));
    dot.setAttribute('aria-label','Page '+(at+1)+': '+item.name);dot.title=item.name;
    if(item.id===p.id)dot.setAttribute('aria-current','page');
    dots.append(dot);
  });
  st.caption.replaceChildren(dots);
  const s=p.slots[index],inspector=placementPanel(p,index,s,assign,vertical);
  left.append(inspector);
  // The tray: every widget as a tile to drop on a section or click into the selected one,
  // filtered by category chips and search.
  const groups=catalogGroups(config).map(([group,kinds])=>[group,kinds.filter(k=>widgetInfo(config,k)?.title).map(k=>{
    const label=widgetInfo(config,k).title,st=stateOf(k),trust=trustOf(k);
    return {key:k,label,match:k,icon:tag(k),selected:s.kind===k,aria:'Place '+label+' in section '+(index+1),
      note:ATTENTION.has(st.key)?{text:st.label,tone:st.tone}:{text:trust.key==='builtin'?group:trust.label}};
  })]);
  const {section:library,onQuery}=widgetTray({title:'Add to '+p.name,groups,category:()=>trayCategory,setCategory:c=>trayCategory=c,
    onPick:item=>assign(index,item.key),query:trayQuery,hint:'Drag a widget onto a section of the Edge, or click it to put it in the selected section.',
    drop:{at:(x,y)=>document.elementFromPoint(x,y)?.closest?.('.stage-hit[data-index]')||null,
      place:(item,hit)=>{const i=+hit.dataset.index;if(installed(config,item.key)&&live().slots[i])assign(i,item.key)}}});
  onQuery(q=>trayQuery=q);
  // Picking a widget redraws the tray: keep its search and place.
  const tiles=library.querySelector('.library-list');
  tiles.addEventListener('scroll',()=>{trayScroll=tiles.scrollTop},{passive:true});
  work.append(left,library);
  // The stage may have survived the redraw (see render()); keep it in place, never move it.
  if(st.panel.isConnected)main.insertBefore(strip,st.panel);else main.append(strip,st.panel);
  main.append(work);
  tiles.scrollTop=trayScroll;
  strip.querySelector('.page-menu [aria-current]')?.scrollIntoView?.({block:'nearest'});
  if(pageMenuOpen)strip.querySelector('.page-menu input')?.focus();
}
const sourceHelp={
  json:['JSON endpoint','https://service.example/status','Optional bearer token']
};
// The connection types a package widget declares ([{id,label,…labels}]), by kind.
const sourceTypes={};
// Package widgets describe their own connections in widget.json: bundled ones
// through the package list, installed ones through their layout entry.
function syncSourceTables(){
  const describe=(kind,title,sources)=>{
    sourceNames[kind]=title;
    sourceHelp[kind]=[sources.addressLabel||'Server URL',sources.addressPlaceholder||'https://server.local',sources.credentialLabel||'Credential',sources.usernameLabel||''];
    sourceTypes[kind]=sources.types?.length?sources.types:null;
  };
  for(const [kind,info] of packageInfo)if(info.sources)describe(kind,info.title,info.sources);
  for(const entry of config.plugins)if(entry.apiVersion===2&&entry.sources)describe(entry.id,entry.title,entry.sources);
}
syncSourceTables();
// The connection form for each connection type, as Rust resolves it from the live
// manifest: its instructions, link, field texts, and the fields its auth uses. Then the
// copy in the layout entry, and for an entry without either (the JSON endpoint, a
// package recorded before forms existed) one made from its labels.
function connectionForms(kind){
  const live=packageInfo.get(kind)||installedPackages.get(kind);
  if(live?.connectionForms?.length)return live.connectionForms;
  const recorded=config.plugins.find(p=>p.id===kind)?.connectionForms;
  if(recorded?.length)return recorded;
  const [label,placeholder,credential,user]=sourceHelp[kind]||['Server URL','http://server.local','Credential',''];
  const legacy=type=>({type:type?.id,typeLabel:type?.label,name:{},
    address:{label:type?.addressLabel||label,placeholder:type?.addressPlaceholder||placeholder},
    username:(type?.usernameLabel||user)?{label:type?.usernameLabel||user}:null,
    credential:{label:type?.credentialLabel||credential,optional:true}});
  return sourceTypes[kind]?sourceTypes[kind].map(legacy):[legacy(null)];
}
function hostOf(address){try{return new URL(address).hostname}catch{return ''}}
// A form field with a hint line under the control, read with it by screen readers.
let hintCount=0;
function hintedField(control){
  const f=field('',control),hint=el('small','sub field-hint');
  hint.id='field-hint-'+(++hintCount);control.setAttribute('aria-describedby',hint.id);f.append(hint);
  return {field:f,set(text,label){f.firstChild.textContent=label;hint.textContent=text?.hint||'';hint.hidden=!text?.hint}};
}
function sourceForm(widget,existing,{step=null,onSaved=null}={}){
  const info=widgetInfo(config,widget),kind=info.feed,forms=connectionForms(kind);
  const live=packageInfo.get(kind)||installedPackages.get(kind),serverField=live?.displayName?.serverField||info.serverField;
  const name=input(existing?.name),address=input(existing?.address,'url'),secret=input('','password'),username=input('');
  address.required=true;name.maxLength=60;secret.autocomplete='new-password';username.autocomplete='off';username.maxLength=256;
  const nameRow=hintedField(name),addressRow=hintedField(address),usernameRow=hintedField(username),secretRow=hintedField(secret);
  // A widget with connection types (SABnzbd, NZBGet…) asks which one first; the rest follows it.
  const typed=forms.some(f=>f.type),typePicker=el('select');
  for(const f of typed?forms:[]){const option=el('option','',f.typeLabel||f.type);option.value=f.type;typePicker.append(option)}
  typePicker.value=forms.some(f=>f.type&&f.type===existing?.type)?existing.type:forms[0]?.type||'';
  const typeField=field('Server type',typePicker);typeField.hidden=!typed;
  // The widget's own instructions: what connecting gives, where to find the address and key.
  const guide=el('div','connection-guide');
  // Commands the user copies to set the server side up, under the package's tier. This
  // Mac's addresses fill `{thisMac}`; they're asked for once, only if a block uses them.
  const commands=el('div','setup-commands-slot');
  const macAddresses=forms.some(f=>usesThisMac(f.commands))?invoke('this_mac_addresses').catch(()=>[]):Promise.resolve([]);
  const form=()=>forms.find(f=>f.type===typePicker.value)||forms[0];
  const paintCommands=()=>{
    const blocks=commandBlocks(form().commands,{addresses:macAddresses,trust:trustOf(kind),badge});
    commands.replaceChildren(...(blocks?[blocks]:[]));commands.hidden=!blocks;
  };
  // Right after a Marketplace install the list of Marketplace IDs may still be loading:
  // ask again, so the blocks don't show a Dashledge plugin as Unverified.
  if(forms.some(f=>f.commands?.length)&&trustOf(kind).key==='unverified')invoke('marketplace_installed').then(ids=>{
    marketIds=new Set(ids);if(trustOf(kind).key!=='unverified')paintCommands();
  }).catch(()=>{});
  const nameHint=()=>{name.placeholder=serverField?'From the server':hostOf((form().snmp?'snmp://':'')+address.value)||'From the address'};
  // SNMP devices: a host[:port] address, and for SNMPv3 the security level, protocols
  // and privacy passphrase, which Rust keeps beside the username and key.
  if(forms.some(f=>f.snmp)&&existing?.address?.startsWith('snmp://'))address.value=typedSnmpAddress(existing.address);
  const choices=(options,value)=>{const select=el('select');for(const [v,l] of options){const o=el('option','',l);o.value=v;select.append(o)}select.value=value;return select};
  const level=choices(SNMP_LEVELS,'authPriv'),authProtocol=choices(SNMP_AUTH,'SHA-256'),privProtocol=choices(SNMP_PRIVACY,'AES-128'),privacy=input('','password');
  privacy.autocomplete='new-password';privacy.maxLength=256;
  const levelRow=field('Security level',level),authRow=field('Authentication protocol',authProtocol),privRow=field('Privacy protocol',privProtocol),privacyRow=hintedField(privacy);
  let privacySaved=false;
  const describe=()=>{
    const f=form(),v3=f.snmp?.version==='v3',need=snmpFields(level.value);
    address.type=f.snmp?'text':'url';
    levelRow.hidden=!v3;authRow.hidden=!(v3&&need.auth);privRow.hidden=!(v3&&need.privacy);privacyRow.field.hidden=!(v3&&need.privacy);
    if(v3&&need.privacy){privacyRow.set(f.snmp.privacy,(f.snmp.privacy?.label||'Privacy passphrase'));privacy.placeholder=privacySaved?'Leave blank to keep the saved one':f.snmp.privacy?.placeholder||'8 or more characters';privacy.required=!privacySaved}
    else privacy.required=false;
    guide.replaceChildren();
    if(f.intro)guide.append(el('p','guide-intro',f.intro));
    if(f.steps?.length){const steps=el('ol','guide-steps');for(const step of f.steps)steps.append(el('li','',step));guide.append(steps)}
    if(f.link){
      const open=button('',()=>invoke('open_setup_link',{id:kind,sourceType:f.type||null}).catch(e=>notice(e.message||String(e))),'guide-link');
      const arrow=el('span','guide-arrow','↗');arrow.setAttribute('aria-hidden','true');
      open.append(el('span','',f.link.label),el('small','',f.link.host),arrow);
      open.setAttribute('aria-label',f.link.label+', opens '+f.link.host+' in your browser');guide.append(open);
    }
    guide.hidden=!guide.childElementCount;
    paintCommands();
    addressRow.set(f.address,f.address.label||'Server URL');address.placeholder=f.address.placeholder||'';
    usernameRow.field.hidden=!f.username;
    if(f.username){usernameRow.set(f.username,f.username.label||'Username');username.placeholder=existing?'Leave blank to keep the saved username':f.username.placeholder||'';username.required=!existing}
    else username.required=false;
    secretRow.field.hidden=!f.credential;
    if(f.credential){
      const optional=f.credential.optional;
      secretRow.set(f.credential,(f.credential.label||'Credential')+(optional?' (optional)':''));
      secret.placeholder=existing?'Leave blank to keep the saved one':f.credential.placeholder||'';secret.required=!existing&&!optional;
    }else secret.required=false;
    // noAuthNoPriv sends no passphrase at all.
    if(v3&&!need.auth){secretRow.field.hidden=true;secret.required=false}
    nameRow.field.hidden=!f.name;
    if(f.name){nameRow.set(f.name,(f.name.label||'Name')+' (optional)');nameHint();if(f.name.placeholder)name.placeholder=f.name.placeholder}
  };
  typePicker.onchange=describe;level.onchange=describe;address.addEventListener('input',()=>{if(!form().name?.placeholder)nameHint()});
  describe();
  if(existing&&forms.some(f=>f.snmp?.version==='v3'))invoke('snmp_usm_info',{kind:existing.kind,address:existing.address}).then(info=>{
    if(!info)return;
    level.value=info.level;if(info.authProtocol)authProtocol.value=info.authProtocol;if(info.privProtocol)privProtocol.value=info.privProtocol;
    privacySaved=!!info.privacySaved;describe();
  }).catch(()=>{});
  const extra=[];
  // A CA certificate, for a package whose requests Dashledge makes itself (no collector,
  // so data, actions, connector, streams and images all trust it) or whose collector says
  // it trusts one. Offered for an https:// address on a form that signs in.
  // A device that pairs instead of taking a key: Rust waits for its button and keeps what
  // it gives.
  const pairing=pairingField(kind,existing,address,form);
  if(pairing){
    extra.push(pairing.node);
    const offer=()=>{const pairs=!!form().pairing;pairing.node.hidden=!pairs;if(pairs){address.type='text';address.value=pairing.kit.shown(address.value)}};
    address.addEventListener('input',()=>pairing.moved());typePicker.addEventListener('change',offer);offer();
  }
  const certificate=live&&(!live.collector||live.collector.certificate)?certificateField(kind,existing):null;
  if(certificate){
    extra.push(certificate.node);
    const offer=()=>{const f=form();certificate.node.hidden=!(f.credential||f.username)||!/^https:/i.test(address.value.trim())};
    address.addEventListener('input',offer);typePicker.addEventListener('change',offer);offer();
  }
  // Host Helper's pairing code fills the address, the token and the CA certificate, then
  // the form saves as if they were typed. The code itself is cleared and never kept.
  const code=forms.some(f=>f.pairingCode)?pairingCodeField(text=>{
    if(!certificate)throw Error(pairingCodeText.noCertificate);
    const read=readPairingCode(text);
    address.value=read.address;address.dispatchEvent(new Event('input'));
    secret.value=read.token;certificate.fill(read.caPem);
  }):null;
  if(code){const offer=()=>{code.node.hidden=!form().pairingCode};typePicker.addEventListener('change',offer);offer()}
  const title=existing?'Edit '+connectionLabel(existing):'Connect '+(info.title||sourceNames[kind]||'a server');
  const dialog=formDialog(title,[...(step?[step]:[]),typeField,guide,commands,...(code?[code.node]:[]),addressRow.field,usernameRow.field,levelRow,authRow,secretRow.field,privRow,privacyRow.field,nameRow.field,...extra],async()=>{
    const f=form();
    let saved;
    if(f.pairing){saved=pairing.kit.read(address.value);if(!pairing.paired(saved))throw Error(pairing.kit.first)}
    else if(f.snmp)saved=snmpAddress(address.value);
    else{const u=new URL(address.value);if(!['http:','https:'].includes(u.protocol)||u.username||u.password||u.search||u.hash)throw Error('Use an HTTP(S) URL without embedded credentials or query');saved=u.href}
    const obj={id:existing?.id||id(),name:f.name?name.value.trim():existing?.name||'',kind,address:saved};
    if(typed)obj.type=typePicker.value;
    if(existing?.widgets)obj.widgets=existing.widgets;
    if(existing?.owner||(!existing&&kind==='json'))obj.owner=existing?.owner||widget;
    const user=f.username?username.value.trim():'',key=f.credential&&!secretRow.field.hidden?secret.value:'';
    // SNMPv3 settings first: Rust refuses an incomplete set before anything is saved.
    if(f.snmp?.version==='v3'){
      const need=snmpFields(level.value);
      await invoke('set_snmp_usm',{kind:obj.kind,address:obj.address,level:level.value,authProtocol:need.auth?authProtocol.value:null,privProtocol:need.privacy?privProtocol.value:null,privPassphrase:need.privacy&&privacy.value?privacy.value:null});
    }else if(f.snmp)await invoke('set_snmp_usm',{kind:obj.kind,address:obj.address,level:null});
    // Credentials are kept per address, so a new address has none yet.
    const moved=existing&&obj.address.replace(/\/+$/,'')!==existing.address.replace(/\/+$/,'');
    if(moved&&f.credential&&!f.credential.optional&&!secretRow.field.hidden&&!key){secret.focus();throw Error('The address changed. Enter the '+(f.credential.label||'credential').toLowerCase()+' again: the saved one belongs to the old address.')}
    if(moved&&f.username&&!user){username.focus();throw Error('The address changed. Enter the username again: the saved one belongs to the old address.')}
    if(key||user)await invoke('set_secret',{kind:obj.kind,address:obj.address,secret:key,...(user?{user}:{})});
    if(certificate&&!certificate.node.hidden)await certificate.save(obj.address);
    // What the last test said was about the old address or key.
    if(existing)forgetTest(existing);forgetTest(obj);
    change(()=>{if(existing)config.sources[config.sources.findIndex(item=>item.id===existing.id)]=obj;else config.sources.push(obj);
      if(connectionsFor(config,widget).length===1)useDefault(config,widget,obj.id);
    },false);
    if(onSaved)setTimeout(onSaved);
  },existing?'Save':'Connect',step?'Skip for now':'Cancel');
  dialog.classList.add('connection-dialog');
  // Closing the form stops a pairing that is still waiting for the button.
  if(pairing)dialog.addEventListener('close',()=>pairing.stop());
}
// A pairing code field: pasting fills the form through `fill`, which throws a message to
// show. A code that worked is cleared, so the token stays only in the key field.
function pairingCodeField(fill){
  const code=el('textarea');code.rows=2;code.spellcheck=false;code.autocomplete='off';code.placeholder='dlh1.…';
  code.setAttribute('autocapitalize','off');code.setAttribute('aria-label',pairingCodeText.label);
  const status=el('small','sub pairing-code-status');status.setAttribute('role','status');status.hidden=true;
  const say=(text,state='')=>{status.textContent=text;status.hidden=!text;status.dataset.state=state};
  code.addEventListener('input',()=>{
    if(!code.value.trim()){say('');return}
    try{fill(code.value);code.value='';say(pairingCodeText.filled,'filled')}
    catch(e){say(e.message||String(e),'error')}
  });
  const node=el('div','field pairing-code-field');
  node.append(el('span','',pairingCodeText.label),el('small','sub',pairingCodeText.hint),code,status);
  return {node};
}
// Pairing with a Lutron bridge or another device: Pair waits for its button,
// Cancel stops the wait, and a failure keeps the rest of the form as typed. A saved
// connection counts as paired until its address changes.
function pairingField(kind,existing,address,form){
  const first=[form(),...connectionForms(kind)].find(f=>f.pairing);
  if(!first)return null;
  const {scheme,address:read,label,found:findText,buttons,text:pairingText,calls}=first.pairing==='button'?devicePairing:leapPairing;
  const typed=()=>address.value;
  const status=el('small','sub pairing-status');status.setAttribute('role','status');
  let pairedAt=existing&&scheme.test(existing.address)?existing.address:null,waiting=false;
  const paint=(text,state='')=>{status.textContent=text;status.dataset.state=state};
  paint(pairedAt?pairingText.saved:pairingText.unpaired,pairedAt?'paired':'');
  const pair=button(pairedAt?'Pair again':buttons.pair,async()=>{
    let href;try{href=read(typed())}catch(e){paint(e.message,'error');return}
    waiting=true;pair.disabled=true;cancel.hidden=false;paint(pairingText.waiting(form().pairingPrompt),'waiting');
    try{const result=await invoke(calls.pair,{kind,address:href,sourceType:form().type||null});pairedAt=href;paint(pairingText.paired(result),'paired');pair.textContent='Pair again'}
    catch(e){paint(e.message||String(e),'error');pair.textContent='Try again'}
    finally{waiting=false;pair.disabled=false;cancel.hidden=true}
  },'primary');
  const cancel=button('Cancel pairing',()=>{let href;try{href=read(typed())}catch{return}invoke(calls.cancel,{kind,address:href}).catch(()=>{})});
  cancel.hidden=true;
  // An address whose bridge is already paired (a removed connection added again) needs
  // no button press: the vault still holds its certificate.
  let asked=0;
  const recall=async()=>{
    let href;try{href=read(typed())}catch{return}
    if(waiting||pairedAt===href)return;
    const mine=++asked;
    const known=await invoke(calls.paired,{kind,address:href}).catch(()=>false);
    if(known&&mine===asked&&!waiting&&read(typed())===href){pairedAt=href;paint(pairingText.already,'paired');pair.textContent='Pair again'}
  };
  // Find bridge: browse Bonjour for Lutron bridges and fill in the one chosen.
  const found=el('div','bridge-list');found.setAttribute('role','group');found.setAttribute('aria-label','Devices found');
  const findStatus=el('small','sub');findStatus.setAttribute('role','status');
  const find=button(buttons.find,async()=>{
    find.disabled=true;findStatus.textContent=pairingText.looking;found.replaceChildren();
    try{
      const bridges=await invoke(calls.find,{kind,sourceType:form().type||null});
      findStatus.textContent=findText(bridges);
      found.replaceChildren(...bridges.map(b=>{const choose=button(label(b),()=>{address.value=b.host;address.dispatchEvent(new Event('input',{bubbles:true}));for(const x of found.children)x.setAttribute('aria-pressed',String(x===choose))},'bridge-choice');choose.setAttribute('aria-pressed','false');return choose}));
      if(bridges.length===1&&!typed().trim())found.firstChild.click();
    }catch(e){findStatus.textContent=e.message||String(e)}
    finally{find.disabled=false}
  });
  const node=el('div','field pairing-field');
  node.append(el('span','','Pairing'),row(find),findStatus,found,status,row(pair,cancel));
  if(first.pairing==='button'&&!first.pairingFinds)find.hidden=true;
  else if(!existing&&!typed().trim())setTimeout(()=>{if(!node.hidden)find.click()});
  setTimeout(recall);
  return {
    node,kit:{read,shown:address=>scheme.test(address)?(first.pairing==='button'?devicePairing:leapPairing).shown(address):address,first:pairingText.first},
    paired:href=>!waiting&&pairedAt===href,
    stop(){if(waiting)cancel.click()},
    moved(){if(waiting)return;let href=null;try{href=read(typed())}catch{}
      if(pairedAt&&href!==pairedAt){pairedAt=null;paint(pairingText.moved,'');pair.textContent=buttons.pair}
      else if(pairedAt)paint(pairingText.saved,'paired');
      recall()},
  };
}
// A connection's CA certificate, for a server whose certificate this Mac doesn't trust
// (self-signed, or from a private CA): paste PEM text or choose a file. It is kept with
// the connection's credential under its own kind and address, and applies when the form
// is saved; saving an empty field keeps the saved one.
function certificateField(kind,existing){
  const pem=el('textarea');pem.rows=4;pem.placeholder='-----BEGIN CERTIFICATE-----';pem.spellcheck=false;
  const status=el('small','sub certificate-status',existing?'Checking for a saved certificate…':'No certificate. The server must use one '+thisComputerLower+' trusts.');
  const file=input('','file');file.accept='.pem,.crt,.cer';file.hidden=true;
  file.onchange=async()=>{const f=file.files[0];if(f&&f.size<=65536){pem.value=await f.text();remove=false;status.textContent='Selected '+f.name+'. Save to use it.'}else if(f)notice('Certificate files must be 64 KiB or smaller.');file.value=''};
  let remove=false,saved=null;
  const expiry=text=>{const date=new Date(text);return Number.isNaN(date.getTime())?text:date.toLocaleDateString()};
  const describe=info=>info?.subject?'Saved: '+info.subject+(info.expires?' · expires '+expiry(info.expires):''):'No certificate saved.';
  const removeButton=button('Remove certificate',()=>{remove=true;pem.value='';status.textContent='The saved certificate will be removed when you save.';removeButton.hidden=true});
  removeButton.hidden=true;
  if(existing)invoke('certificate_info',{kind:existing.kind,address:existing.address}).then(info=>{saved=info;status.textContent=describe(info);removeButton.hidden=!info}).catch(e=>status.textContent=String(e));
  const node=el('div','field');
  node.append(el('span','','CA certificate'),el('small','sub','Only for a server with a self-signed or private certificate.'),status,pem,row(button('Choose file…',()=>file.click()),removeButton,file));
  return {
    node,
    fill(text){pem.value=text;remove=false;removeButton.hidden=true;status.textContent='From the pairing code. It’s saved with the connection.'},
    async save(address){
      if(pem.value.trim())await invoke('set_certificate',{kind,address,pem:pem.value});
      else if(remove)await invoke('set_certificate',{kind,address,pem:null});
      else if(existing&&saved&&address!==existing.address)notice('The CA certificate stays with the old address. Choose it again for the new one.');
    },
  };
}
// Connections: everything Dashledge can reach, each with the widgets that use it. Servers
// group the saved connections by host; each keeps its own credential and Test. Shared
// accounts are the same editors as on their widget pages. Mac access reads what macOS
// allows without asking it, and opens the pane where each answer changes.
// Remove a saved connection, from Connections or the widget's page. Its credential leaves
// the Keychain unless another saved connection reaches the same server; placements that
// used it move to the widget's default connection, or none.
function removeConnection(s){
  const uses=config.pages.reduce((n,p)=>n+p.slots.filter(w=>w.source===s.id).length,0);
  const what=uses?(uses===1?'1 placement uses it. It switches':uses+' placements use it. They switch')+' to the widget’s default connection, or show “Connect” until you choose one.':'No placement uses it.';
  formDialog('Remove '+connectionLabel(s)+'?',[el('p','',what),el('p','sub','Its saved credential is deleted from '+thisComputerLower+'.')],async()=>{
    // rules-allow: per-kind-case 'json' is the legacy JSON endpoint type, not a widget; moved unchanged from the widget page
    const same=x=>x.kind==='json'?x.address:x.address.replace(/\/+$/,'');
    if(!config.sources.some(other=>other.id!==s.id&&other.kind===s.kind&&same(other)===same(s)))await invoke('set_secret',{kind:s.kind,address:s.address,secret:''});
    change(()=>{config.sources=config.sources.filter(x=>x.id!==s.id);
      for(const [kind,id] of Object.entries(config.widgetDefaults||{}))if(id===s.id)delete config.widgetDefaults[kind];
      for(const p of config.pages)for(const w of p.slots)if(w.source===s.id)w.source=defaultSource(config,w.kind);
    },false);
    forgetTest(s);
  },'Remove');
}
function connectionsTab(){
  const tests=[];sourcePaints.clear();
  const testAll=button('Test all',async()=>{testAll.disabled=true;try{await Promise.all(tests.map(t=>t.test()))}finally{testAll.disabled=false}});
  testAll.disabled=!config.sources.length;
  main.append(heading('Connections',row(testAll,decorated('Add connection',addConnection,'plus','primary'))));
  main.append(el('p','detail-description',onMac?'Everything Campo-Deck can reach: your servers, shared accounts, and what macOS lets it read. Credentials stay in Campo-Deck’s encrypted store on this Mac.'
    :'Everything Campo-Deck can reach: your servers and shared accounts. Credentials stay in Campo-Deck’s encrypted store on this computer.'));
  const titleOf=kind=>widgetInfo(config,kind)?.title||titles[kind]||kind;
  // Servers.
  const servers=panel('Servers'),groups=serverGroups(config,titleOf);
  const finders=(config.plugins||[]).filter(e=>e.discover&&installed(config,e.id)).map(e=>e.id);
  const searchers=(config.plugins||[]).filter(e=>e.musicServices?.length&&installed(config,e.id)).map(e=>e.id);
  const helper=helperMachines((config.plugins||[]).filter(e=>installed(config,e.id)).map(e=>e.id),config.sources,connectionForms);
  if(!groups.length&&!finders.length&&!searchers.length&&!helper.widgets.length)servers.append(el('p','empty-info','No servers yet. Add a connection to show a server on the Edge.'));
  const healthText={connected:['Connected','ok'],attention:['Needs attention','danger'],checking:['Checking…','muted'],untested:['Not tested','muted']};
  const local=host=>['127.0.0.1','localhost','::1'].includes(host);
  for(const group of groups){
    const box=el('section','server-group'),head=el('div','server-head'),badge=el('span','market-badge');
    head.append(el('strong','',local(group.host)?thisComputer:group.host),badge);box.append(head);
    const paint=()=>{const [text,tone]=healthText[serverHealth(group.connections.map(c=>sourcesStatus.get(c.source.kind+'|'+c.source.address)))];badge.textContent=text;badge.className='market-badge '+tone};
    for(const c of group.connections){
      const s=c.source,kind=c.users[0]||s.kind,key=s.kind+'|'+s.address,known=!!widgetInfo(config,kind);
      const line=el('div','service-row'),details=el('div','service-identity'),health=el('small','service-health'),actions=el('div','service-actions');
      // The host's badge already says Connected; a row speaks up only while testing or failing.
      const said=result=>{health.classList.toggle('bad',!!result&&result!=='Connected'&&result!=='Testing…');return result==='Connected'?'':result||''};
      health.textContent=said(sourcesStatus.get(key));
      const use=[connectionLabel(s),c.placements?c.placements+' '+(c.placements===1?'placement':'placements'):'Not on a page',c.isDefault?'Default connection':null].filter(Boolean).join(' · ');
      // The widget's name opens its widget page, as a card's title does in Widgets.
      const name=c.users.map(titleOf).join(', ')||'No widget';
      const title=known?button(name,()=>widgetSettings(kind),'market-open service-name'):el('strong','',name);
      if(known)title.setAttribute('aria-label',titleOf(kind)+' widget page');
      details.append(title,el('small','sub',use),el('code','endpoint',s.address),health);
      const test=async()=>{
        const running={};sourceTests.set(key,running);
        sourcesStatus.set(key,'Testing…');sourcePaints.get(key)?.();
        let result='Connected';
        try{await invoke('source_read',{kind:s.kind,address:s.address,sourceType:s.type||null})}
        catch(e){result=String(e)}
        // The screen may have been redrawn, or the connection edited, since this began.
        if(sourceTests.get(key)!==running)return;
        sourceTests.delete(key);sourcesStatus.set(key,result);sourcePaints.get(key)?.();
      };
      sourcePaints.set(key,()=>{health.textContent=said(sourcesStatus.get(key));paint()});
      tests.push({key,test});
      const testButton=button('Test',async()=>{testButton.disabled=true;try{await test()}finally{testButton.disabled=false}});
      testButton.setAttribute('aria-label','Test '+connectionLabel(s));actions.append(testButton);
      if(known){
        const edit=button('Edit',()=>sourceForm(kind,s));edit.setAttribute('aria-label','Edit '+connectionLabel(s));
        actions.append(edit);
      }
      const remove=button('Remove',()=>removeConnection(s),'quiet');remove.setAttribute('aria-label','Remove '+connectionLabel(s));
      actions.append(remove);
      line.append(known?tag(kind):el('span','kind-icon'),details,actions);box.append(line);
    }
    paint();servers.append(box);
  }
  // Devices widgets find on the network themselves, with no connection to add: each
  // discovering widget's systems, what it found and who uses it. Read-only.
  for(const kind of finders){
    const d=widgetInfo(config,kind).discover,box=el('section','server-group'),head=el('div','server-head'),badge=el('span','market-badge muted'),body=el('div');
    head.append(el('strong','','On this network'),badge);box.append(head,body);
    badge.textContent='Looking…';
    const show=list=>{
      const groups=networkGroups(list);
      badge.textContent=groups.length?'Found':'None found';badge.className='market-badge '+(groups.length?'ok':'muted');
      body.replaceChildren(...(groups.length?groups.map(g=>{
        const line=el('div','service-row'),details=el('div','service-identity');
        const what=g.count+' '+(g.count===1?'device':'devices')+(groups.length>1?' · system '+g.household.slice(-6):'');
        details.append(button(titleOf(kind),()=>widgetSettings(kind),'market-open service-name'),el('small','sub',what+' · found automatically, no connection to add'),el('small','sub',g.names.join(', ')));
        line.append(tag(kind),details);return line;
      }):[el('p','sub',onMac?'Nothing found yet. This Mac must be on the same network, and macOS must allow Campo-Deck to find devices on your local network.':'Nothing found yet. This computer must be on the same network.')]));
    };
    const load=(again)=>invoke('discovered_devices',{service:d.bonjour,household:d.household||null}).then(list=>{if(!box.isConnected)return;show(list);if(!list.length&&again)setTimeout(()=>load(false),3000)}).catch(e=>{badge.textContent='Couldn’t look';body.replaceChildren(el('p','sub',String(e)))});
    load(true);servers.append(box);
  }
  // Music services a widget searches once the user signs in there: each sign-in, by system,
  // with Disconnect. Signing in starts from the widget's own Search.
  for(const kind of searchers){
    const services=widgetInfo(config,kind).musicServices||[],box=el('section','server-group'),head=el('div','server-head'),badge=el('span','market-badge muted'),body=el('div');
    head.append(el('strong','','Music services'),badge);box.append(head,body);
    const nameOf=id=>services.find(m=>m.id===id)?.name||'Service '+id;
    const show=list=>{
      badge.textContent=list.length?'Signed in':'Not signed in';badge.className='market-badge '+(list.length?'ok':'muted');
      const systems=new Set(list.map(s=>s.household)).size;
      body.replaceChildren(...(list.length?list.map(s=>{
        const line=el('div','service-row'),details=el('div','service-identity'),actions=el('div','service-actions'),health=el('small','service-health');
        details.append(button(titleOf(kind),()=>widgetSettings(kind),'market-open service-name'),
          el('small','sub',nameOf(s.service)+' · signed in'+(systems>1?' · system '+s.household.slice(-6):'')),
          el('small','sub','Search only. Campo-Deck keeps the sign-in; the widget never sees it.'),health);
        const out=button('Disconnect',async()=>{
          out.disabled=true;health.textContent='';
          try{await invoke('music_sign_out',{kind,service:s.service,household:s.household});load()}
          catch(e){out.disabled=false;health.textContent=String(e);health.classList.add('bad')}
        },'quiet');
        out.setAttribute('aria-label','Disconnect '+nameOf(s.service)+' from '+titleOf(kind));
        actions.append(out);line.append(tag(kind),details,actions);return line;
      }):[el('p','sub',`Sign in to ${services.map(m=>m.name).join(' or ')} from ${titleOf(kind)}’s Search to search it there.`)]));
    };
    const load=()=>invoke('music_sign_ins',{kind}).then(list=>{if(box.isConnected||!box.parentNode)show(list)}).catch(e=>{badge.textContent='Couldn’t check';body.replaceChildren(el('p','sub',String(e)))});
    load();servers.append(box);
  }
  // Dashledge Host Helper: what it is, where to get it, the machines it pairs and Add a
  // machine, which opens the reading widget's own connection form with its pairing code.
  if(helper.widgets.length){
    const box=el('section','server-group helper-group'),head=el('div','server-head'),badge=el('span','market-badge muted'),n=helper.machines.length;
    badge.textContent=n?n+' '+(n===1?'machine':'machines'):'No machines';
    head.append(el('strong','','Host Helper'),badge);box.append(head);
    const names=helper.widgets.map(titleOf);
    box.append(el('p','sub','A small read-only service for a Mac, Windows or Linux machine. It shows that machine to '+names.join(', ')+'. Install it there, run dashledge-helper pair, then add the machine with the pairing code it prints.'));
    for(const m of helper.machines){
      const line=el('div','service-row'),details=el('div','service-identity');
      details.append(el('strong','',local(m.host)?thisComputer:m.host),el('small','sub',m.kinds.map(titleOf).join(', ')));
      line.append(tag(m.kinds[0]),details);box.append(line);
    }
    const get=button('Get Host Helper',()=>invoke('open_project_link',{url:HOST_HELPER_RELEASES}).catch(e=>notice(String(e))));
    const arrow=el('span','guide-arrow','↗');arrow.setAttribute('aria-hidden','true');get.append(' ',arrow);
    get.setAttribute('aria-label','Get Host Helper, opens github.com in your browser');
    const adds=helper.widgets.map(kind=>decorated(helper.widgets.length>1?'Add a machine to '+titleOf(kind):'Add a machine',()=>sourceForm(kind),'plus','primary'));
    box.append(row(get,...adds));servers.append(box);
  }
  // Test what hasn't been tested while Settings has been open, so every host says how it is.
  for(const t of tests)if(!sourcesStatus.has(t.key))t.test();
  // Accounts several widgets share.
  // Accounts several widgets share: a row of cards under Servers and Mac access, side by side.
  const accountGrid=[],accountPaints=[];
  // Each account is one row: its brand, who uses it and whether it's connected. Its
  // form waits behind Connect or Manage, so the page shows state, not instructions.
  const account=(title,uses,node,kind,status)=>{
    const card=el('details','panel account-card'),head=el('summary','account-row'),text=el('div','account-text'),state=el('span','market-badge'),action=el('span','account-action');
    text.append(el('strong','',title),el('small','sub','Used by '+uses));
    head.append(tag(kind),text,state,action);card.append(head,el('div','account-body'));card.lastChild.append(node);
    const paint=async()=>{
      const [label,tone,ok]=await Promise.resolve(status()).catch(()=>['Couldn’t check','danger',false]);
      state.textContent=label;state.className='market-badge '+tone;action.textContent=card.open?'Done':ok?'Manage':'Connect';
      card.classList.toggle('connected',!!ok);
    };
    card.addEventListener('toggle',paint);card.addEventListener('click',e=>{if(!head.contains(e.target))setTimeout(paint,900)});
    accountPaints.push(paint);
    paint();accountGrid.push(card);return card;
  };
  if(Object.keys(slackWidgets).some(k=>installed(config,k)))account('Slack workspace','every Slack widget',slackSettings(),Object.keys(slackWidgets).find(k=>installed(config,k)),()=>slackAccount()?['Connected','ok',true]:['Not connected','',false]);
  if(installed(config,'markets'))account('Alpaca market data','Market Watch',marketConnection(),'markets',()=>invoke('markets_status').then(s=>s==='connected'?['Connected','ok',true]:['Not connected','',false]));
  if(installed(config,'googledesk'))account('Mail & Calendar','Mail & Calendar',googleSettings(),'googledesk',()=>[mailSummary(),'',true]);
  if(!accountGrid.length)accountGrid.push(el('p','sub','No installed widget uses a shared account.'));
  // Mac access: what macOS refused comes first, each with its fix; then what's allowed,
  // in one line; then what macOS hasn't answered for yet. A permission for a setting
  // that's off isn't needed, and says so.
  const access=el('section','panel access-panel'),accessHead=el('div','access-head'),accessBadge=el('span','market-badge'),list=el('div','access-body');
  accessBadge.setAttribute('role','status');
  accessHead.append(el('h2','','Mac access'),accessBadge);
  list.append(el('p','sub','Checking with macOS…'));
  access.append(accessHead,list,el('small','sub access-foot','Open goes to that pane of Privacy & Security. Campo-Deck checks again when you come back to this window.'));
  const items=MAC_ACCESS.filter(item=>!item.kinds||item.kinds.some(k=>installed(config,k)));
  const featureNames={directTouch:'Direct touch',dockLock:'Keep the Dock off the Edge'};
  const who=item=>item.kinds?tag(item.kinds.find(k=>installed(config,k))||item.kinds[0]):(()=>{const t=el('span','kind-icon');t.append(icon('display'));return t})();
  const nameOf=(item,answer)=>item.titleKey&&answer?.[item.titleKey]||item.title;
  const openButton=(item,answer,primary)=>{const b=button('Open',()=>invoke('open_privacy',{pane:item.pane}).catch(e=>notice(String(e))),primary?'primary':'');b.setAttribute('aria-label','Open '+nameOf(item,answer)+' in System Settings');return b};
  const draw=answer=>{
    const g=accessGroups(items,answer,general()),parts=[];
    accessBadge.textContent=g.off.length?g.off.length+' off':g.waiting.length?'Nothing refused':'All allowed';
    accessBadge.className='market-badge '+(g.off.length?'danger':'ok');
    if(g.off.length){
      const needs=el('div','access-needs');
      for(const {item} of g.off){
        const r=el('div','access-need'),text=el('div','access-text');
        text.append(el('strong','',item.use+' can’t work'),el('small','',nameOf(item,answer)+' is off for Campo-Deck in System Settings.'));
        r.append(who(item),text,openButton(item,answer,true));needs.append(r);
      }
      parts.push(needs);
    }
    if(g.allowed.length){
      const ok=el('div','access-allowed');ok.append(el('h3','','Allowed'));
      const chips=el('div','access-chips');
      for(const {item} of g.allowed){const c=el('span','access-chip');c.title=item.use;c.append(el('i','chip-dot'),el('span','',nameOf(item,answer)));chips.append(c)}
      ok.append(chips);parts.push(ok);
    }
    if(g.waiting.length){
      const wait=el('div','access-waiting');wait.append(el('h3','','Not answered yet'));
      for(const {item,state} of g.waiting){
        const r=el('div','access-row'),text=el('div');
        text.append(el('strong','',nameOf(item,answer)),el('small','sub',item.use+' · '+state.label));
        r.append(text,openButton(item,answer,false));wait.append(r);
      }
      parts.push(wait);
    }
    if(g.unused.length)parts.push(el('p','sub access-unused','Not needed now: '+g.unused.map(item=>nameOf(item,answer)+' ('+(featureNames[item.feature]||item.use)+' is off)').join(', ')+'.'));
    if(!parts.length)parts.push(el('p','sub','No installed widget needs anything from macOS.'));
    list.replaceChildren(...parts);
  };
  const load=()=>invoke('mac_access').then(answer=>{if(list.isConnected)draw(answer)}).catch(e=>list.replaceChildren(el('p','sub',String(e))));
  const refocus=()=>{if(onMac)load();for(const paint of accountPaints)paint()};
  window.addEventListener('focus',refocus);cleanupTab=()=>window.removeEventListener('focus',refocus);
  // Servers and the shared accounts on the left, Mac access on the right. Other systems have
  // no Privacy & Security to read, so the servers and accounts take the whole width.
  const shared=el('section','shared-accounts');shared.append(el('h2','shared-title','Shared accounts'),...accountGrid);
  const grid=el('div','connections-grid'),left=el('div','connections-column');
  left.append(servers,shared);grid.append(left);if(onMac)grid.append(access);main.append(grid);
  if(onMac)load();
}
// Add a connection from the Connections tab: first which widget it's for, since each
// widget's form says where to find its address and credential.
function addConnection(){
  const kinds=catalogGroups(config).flatMap(([,list])=>list).filter(k=>Object.hasOwn(sourceNames,widgetInfo(config,k)?.feed||''));
  if(!kinds.length)return notice('Install a widget that connects to a server first.');
  const choice=select(kinds.map(k=>[k,widgetInfo(config,k).title]),kinds[0],()=>{});
  formDialog('Add a connection',[el('p','sub','Choose the widget this server is for. Its form says where to find the address and credential.'),field('Widget',choice)],
    ()=>{const kind=choice.value;setTimeout(()=>sourceForm(kind))},'Continue');
}
function connections(widget){
  const matching=connectionsFor(config,widget);
  const sources=el('section','panel service-panel');
  sources.append(row(el('h2','','Connections'),row(button('All connections',()=>go('Connections'),'quiet'),decorated('Add connection',()=>sourceForm(widget),'plus','primary'))));
  const tools=el('div','connection-tools');
  const actions=row(button('Unlock connections',async()=>{
    try{await invoke('unlock_connections');notice('Connections unlocked')}catch(e){notice(String(e))}
  }));
  actions.id='connection-tool-actions';actions.hidden=true;
  const toggle=decorated('Connection tools',()=>{
    actions.hidden=!actions.hidden;
    toggle.setAttribute('aria-expanded',String(!actions.hidden));
  },'connections','connection-tools-toggle');
  toggle.setAttribute('aria-expanded','false');toggle.setAttribute('aria-controls',actions.id);
  tools.append(toggle,actions);
  if(widgetInfo(config,widget).feed==='json'){
    const legacy=config.sources.filter(s=>s.kind==='json'&&!s.owner&&!matching.some(m=>m.id===s.id));
    if(legacy.length)sources.append(field('Link a saved endpoint',select([['','Choose an endpoint'],...legacy.map(s=>[s.id,connectionLabel(s)])],'',id=>{
      const source=legacy.find(s=>s.id===id);if(!source)return;
      change(()=>{source.widgets=[...new Set([...(source.widgets||[]),widget])];if(!matching.length)useDefault(config,widget,id)},false);
    })));
  }
  if(!matching.length)sources.append(el('p','empty-info','Add a server to connect this widget.'));
  // One line per connection: name, type, address, then Test and the menu. With several,
  // the default wears a tag and the menu makes another one the default.
  const fallback=matching.length>1?defaultSource(config,widget):'';
  const types=sourceTypes[widget],title=widgetInfo(config,widget)?.title;
  for(const s of matching){
    const line=el('div','service-row connection-line'),details=el('div','service-identity'),health=el('small','service-health'),actions=el('div','service-actions');
    // Test's result shows on a line of its own under the row, red unless it connected.
    const endpointKey=s.kind+'|'+s.address,said=text=>{health.textContent=text||'';health.classList.toggle('bad',!!text&&!['Connected','Testing…'].includes(text))};
    said(sourcesStatus.get(endpointKey));
    const named=!!s.name?.trim(),name=el('strong','service-label',connectionLabel(s));
    // An unnamed connection shows its host until the widget reads the server's own name.
    if(!named){name.classList.add('auto');name.title='Named by the server once the widget connects. Edit to choose a name.'}
    details.append(name);
    // The connection's type from sources.types, else the feed's name when it isn't just the widget's title.
    // A missing or unknown type is the first one, as Rust reads it (Sources::type_of).
    const kindLabel=types?(types.find(t=>t.id===s.type)||types[0]).label:sourceNames[s.kind]!==title?sourceNames[s.kind]:'';
    const tags=el('span','service-tags');
    if(kindLabel)tags.append(el('span','service-type',kindLabel));
    if(s.id===fallback)tags.append(el('span','service-default','Default'));
    details.append(tags);
    details.append(el('code','endpoint',s.address));
    const test=button('Test',async()=>{
      test.disabled=true;said('Testing…');
      try{await invoke('source_read',{kind:s.kind,address:s.address,sourceType:s.type||null});said('Connected')}
      catch(e){said(String(e))}finally{sourcesStatus.set(endpointKey,health.textContent);test.disabled=false}
    });
    test.setAttribute('aria-label','Test '+connectionLabel(s));
    const menu=el('details','service-menu'),summary=el('summary','','•••');
    menu.dataset.menu='';
    summary.setAttribute('aria-label','Options for '+connectionLabel(s));
    // The menu sizes to its longest item and opens leftward from its button, unless that
    // would cross the panel's left edge, as it does when a narrow window wraps the row.
    menu.addEventListener('toggle',()=>{
      const list=menu.lastElementChild,box=menu.closest('.panel');if(!menu.open||!list||!box)return;
      list.classList.remove('open-right');
      if(list.getBoundingClientRect().left<box.getBoundingClientRect().left)list.classList.add('open-right');
    });
    const recover=button('Recover previous credential',async()=>{
      try{await invoke('recover_credential',{kind:s.kind,address:s.address});notice('Previous credential recovered')}catch(e){notice(String(e))}
      menu.open=false;
    });
    const makeDefault=fallback&&s.id!==fallback?[button('Make default',()=>change(()=>useDefault(config,widget,s.id),false))]:[];
    menu.append(summary,row(button('Edit',()=>sourceForm(widget,s)),...makeDefault,recover,button('Remove',()=>removeConnection(s))));
    actions.append(test,menu);line.append(tag(s.kind),details,actions,health);sources.append(line);
  }
  sources.append(tools);main.append(sources);
}
// A widget's defaults for new placements, on its widget page. Save keeps them for the
// next placement; Apply to every placement also overwrites existing ones, after asking.
function defaultsPanel(kind,pkg){
  const schema=pkg.settings,draft=defaultValues(config,kind,schema),saved=savedDefaults(config,kind);
  const box=panel('Defaults for new placements');box.classList.add('defaults-panel');
  box.querySelector('h2').append(el('span','scope-tag','Every new placement'));
  const uses=placements(config,kind).length,status=el('small','sub');
  const save=button('Save defaults',()=>{
    change(()=>setDefaults(config,kind,settingValues(schema,draft)),false);
    notice('New '+pkg.title+' placements start with these settings.');
  },'primary');
  const reset=button('Use the widget’s own defaults',()=>change(()=>setDefaults(config,kind,null),false),'quiet');reset.hidden=!saved;
  const apply=button('Apply to every placement…',()=>{
    const values=settingValues(schema,draft);
    formDialog('Use these settings on every '+pkg.title+' placement?',[el('p','',uses+' '+(uses===1?'placement':'placements')+' will use them. Undo puts their own values back.')],
      ()=>{change(()=>{setDefaults(config,kind,values);applyEverywhere(config,kind,values)})},'Apply to all');
  });
  apply.hidden=!uses;
  const changed=()=>JSON.stringify(settingValues(schema,draft))!==JSON.stringify(defaultValues(config,kind,schema));
  const paint=()=>{save.disabled=!changed();status.textContent=changed()?'Not saved yet.':saved?'Saved for this widget.':'The widget’s own defaults.'};
  box.append(el('p','sub','New placements start with these. Each placement can still change its own; existing placements keep theirs.'),
    settingsForm({schema,languages:languagesOf(kind),draft,webview:pkg.webview?.address||'',brand:pkg.title,icon:'/widget-icon/'+encodeURIComponent(pkg.id),choices:{kind,source:defaultSource(config,kind)},onChange:paint}),
    row(save,apply,reset,status));
  paint();
  return box;
}
// An unpacked package's author tools, under its Unpacked badge at the top of its page:
// the folder it loads from, Reload for widget.json edits, its connector log and Submit.
function authorBar(kind,info){
  const bar=el('div','author-bar'),where=el('div','author-folder');
  bar.setAttribute('role','group');bar.setAttribute('aria-label','Author tools');
  const path=el('code','endpoint',info.path||'');path.title=info.path||'';
  where.append(path,el('small','sub','Views and the connector reload when you save. Reload after editing widget.json.'));
  const reload=button('Reload',async()=>{
    reload.disabled=true;reload.textContent='Reloading…';
    try{
      const next=localizedPackage(await invoke('reload_unpacked_package',{id:kind}));
      installedPackages.set(next.id,next);
      // Refresh the connection tables before the page redraws, so new types show at once.
      if(change(()=>{recordPackage(config,next);syncSourceTables()},false)){notice(next.title+' reloaded.');return}
    }catch(e){notice(e.message||String(e))}
    reload.disabled=false;reload.textContent='Reload';
  },'primary');
  const tools=row(reload);
  if(info.tier==='connector')tools.append(button('Connector log',()=>connectorLog(kind,info.title)));
  tools.append(button('Submit to Plugin Directory…',async()=>{
    try{
      const prepared=await invoke('marketplace_prepare_submission',{id:kind});
      if(!prepared)return;
      formDialog('Submit '+info.title,submissionFields(el,prepared),()=>invoke('open_registry_page',{url:prepared.newFileUrl}),'Open GitHub');
    }catch(e){notice(e.message||String(e))}
  },'quiet'));
  tools.append(button('Remove…',()=>removeUnpackedFolder(info.path,kind,()=>go('Studio')),'quiet'));
  bar.append(where,tools);
  return bar;
}
function widgetDetail(kind){
  const info=widgetInfo(config,kind),uses=placements(config,kind);
  main.append(button('‹ Widgets',()=>go('Widget Studio'),'back-link'));
  // One page for a widget, from wherever it was opened: who it's from, what it needs,
  // its connections and defaults, where it is, and what it can do.
  const state=stateOf(kind),market=marketEntry(kind),title=heading(info.title,row(button(uses.length?'Add to another page…':'Add to page…',()=>placeDialog(kind)),
    ...(market?[button('Directory listing',()=>openInMarketplace(kind),'quiet')]:[])));
  title.prepend(tag(kind));main.append(title);
  const facts=el('div','card-badges widget-facts');facts.append(badge(trustOf(kind)));
  for(const fact of [info.version?'v'+info.version:null,info.category,market?.license||null])if(fact)facts.append(el('small','card-meta',fact));
  facts.append(badge(state));main.append(facts);
  if(info.apiVersion===2&&info.unpacked)main.append(authorBar(kind,info));
  if(info.description)main.append(el('p','detail-description',info.description));
  // What it needs now, with the action that fixes it.
  const needs={pulled:'The Plugin Directory pulled this version: '+(info.disabled||'')+' It stays off until you update or remove it.',
    approve:'Version '+(market?.update||'')+' asks for more access. Review it before it installs.',update:'Version '+(market?.update||'')+' is ready.',
    connect:'Connect a server to show '+info.title+' on the Edge.',place:info.title+' isn’t on a page yet.'}[state.key];
  if(needs){
    const banner=el('div','widget-needs '+state.tone);
    banner.append(el('p','',needs),button(state.action,()=>fixState(kind,state),'primary'));
    main.append(banner);
  }
  if(Object.hasOwn(sourceNames,info.feed))connections(kind);
  if(['spotify','applemusic'].includes(kind)){
    const disc=select([['record','Vinyl record'],['cd','Compact disc'],['none','None']],
      localStorage.getItem('edge.'+kind+'.disc')||'record',value=>localStorage.setItem('edge.'+kind+'.disc',value));
    const spectrum=select([['off','Off'],['on','On']],localStorage.getItem('edge.'+kind+'.spectrum')||(kind==='applemusic'?'on':'off'),
      value=>localStorage.setItem('edge.'+kind+'.spectrum',value));
    main.append(panel('Appearance',field('Disc behind the album cover',disc),field('Playback bar spectrum',spectrum),el('small','sub','Applies to every '+info.title+' placement.')));
  }
  // Shared accounts are edited in Connections; the widget page says which one it uses.
  const account=(title,text)=>panel(title,el('p','sub',text),button('Manage in Connections',()=>go('Connections')));
  if(kind==='markets')main.append(account('Alpaca market data','Market Watch reads quotes with your Alpaca account.'));
  if(slackWidgets[kind])main.append(account('Slack workspace','Every Slack widget shares one workspace.'));
  if(kind==='googledesk')main.append(account('Mail and calendar accounts','Mail & Calendar shows the mail and calendar accounts on this Mac.'));
  if(info.apiVersion===2&&info.tier==='connector'&&!info.unpacked)main.append(panel('Connector log',
    el('p','sub','The last 50 lines its connector wrote with console, and any error that stopped it.'),
    button('Show log',()=>connectorLog(kind,info.title))));
  if(kind==='rundmd'){
    const preview=el('div','dmd-studio-preview');
    main.append(panel('Player',preview,button('Open Run-DMD menu',()=>preview.querySelector('button').click())));
    cleanupTab=mountDmd(preview);
  }
  if(kind==='clock'||kind==='world')main.append(panel('Clock settings',settingRow('Show seconds',preference('showSeconds','checkbox')),el('small','sub','Applies to every Clock and World Clock placement.')));
  if(kind==='focus')main.append(panel('Timer settings',settingRow('Focus length (minutes)',preference('focusMinutes','number'))));
  const own=info.apiVersion===2?info:packageInfo.get(kind);
  if(own?.settings?.length)main.append(defaultsPanel(kind,own));
  // What it can do, in the install sheet's words.
  const manifest=installedPackages.get(kind)||packageInfo.get(kind);
  if(manifest?.apiVersion===2){
    const can=el('ul','package-permissions');for(const line of permissionSummary(manifest))can.append(el('li','',line));
    main.append(panel('What it can do',can));
  }
  const locations=panel('Used on pages');
  for(const {page,index:i} of uses){
    const link=button(page.name+' · Section '+(i+1)+'  ›',()=>{chosen=page.id;index=i;go('Layouts')},'placement-link');
    locations.append(link);
  }
  if(!uses.length)locations.append(el('p','sub','This widget hasn’t been placed on a page.'));
  main.append(locations);
}
// Remove a widget after confirming. `done` runs after it's gone, for example to redraw
// the Marketplace.
function removePackage(info,done,{hide=false}={}){
  // An unpacked folder is only unlinked, and an installed copy may take its place.
  // Rust's list says which copy runs; the layout's entry can lag behind it.
  const live=installedPackages.get(info.kind);
  if(live?.origin==='unpacked'&&live.path)return removeUnpackedFolder(live.path,info.kind,done);
  const uses=placements(config,info.kind),count=uses.length;
  const message=(count?(hide?'Hiding':'Removing')+' this widget will clear '+count+' '+(count===1?'section':'sections')+' across your pages.':'This widget isn’t used on any pages.')
    +(hide?' Bring it back with Restore bundled widgets, at the top of Widgets.':'');
  // A package's files go too. `info.package` says so even when the layout lost its entry.
  const v2=info.package||config.plugins.find(p=>p.id===info.kind)?.apiVersion===2;
  formDialog((hide?'Hide ':'Remove ')+info.title+'?',[el('p','',message+' Saved connections are kept.')],async()=>{
    if(v2)await invoke('remove_widget_package',{id:info.kind});
    change(()=>removeWidget(config,info.kind),false);
    loadMarketIds();
    await done?.();
  },hide?'Hide widget':'Remove widget');
}
// Stop loading a package from a folder Studio loaded. The folder stays on disk. An
// installed copy with the same ID runs again in the same sections; with none, the
// sections keep the widget and show it as missing until the folder is loaded again.
async function removeUnpackedFolder(path,kind,done){
  let folder;
  try{folder=(await invoke('list_unpacked_packages')).find(f=>f.path===path)}catch(e){return notice(e.message||String(e))}
  if(!folder)return notice('That folder isn’t loaded in Studio.');
  const id=folder.id||kind,title=folder.title||widgetInfo(config,id)?.title||id||'This package';
  const count=id?placements(config,id).length:0,sections=count+' '+(count===1?'section':'sections');
  const what=folder.installed?'The installed version of '+title+' runs again'+(count?' in its '+sections+'.':'.')
    :count?'Its '+sections+' stay on your pages and show it as missing until you load the folder again or install '+title+'.'
    :title+' isn’t used on any pages.';
  formDialog('Remove '+title+' from Studio?',[el('p','',what),el('p','sub','Campo-Deck stops loading and watching this folder. The folder and its files stay on disk:'),el('code','endpoint',path)],async()=>{
    const result=await invoke('remove_unpacked_package',{path});
    const gone=result.id||id;
    if(result.active)result.active=localizedPackage(result.active);
    if(result.active)installedPackages.set(result.active.id,result.active);else if(gone)installedPackages.delete(gone);
    if(gone)change(()=>{unlinkUnpacked(config,gone,result.active);syncSourceTables()},false);else render();
    notice(title+' removed from Studio. The folder is still on disk.');
    loadMarketIds();
    await done?.();
  },'Remove folder');
}
// API version 2: show what the package may do, then install its files on confirm.
function installV2(info,bytes){
  installSheet(info,()=>invoke('install_widget_package',bytes));
}
// The install sheet for a checked package from a file or the Marketplace. `install`
// installs it and returns the installed package's info.
// `after` runs once the package is recorded in the layout, for example to redraw the Marketplace.
// Setting a widget up after a fresh install: review its access, connect it if it needs a
// server, then place it. Each step is its own sheet with Skip for now; a skipped step
// stays on the widget's card as Needs connection or Not placed.
const SETUP=['Review access','Connect','Place'];
function setupSteps(current,steps){
  const list=el('ol','setup-steps');list.setAttribute('aria-label','Step '+(steps.indexOf(current)+1)+' of '+steps.length);
  for(const name of steps){
    const item=el('li',steps.indexOf(name)<steps.indexOf(current)?'done':name===current?'current':'',name);
    if(name===current)item.setAttribute('aria-current','step');
    list.append(item);
  }
  return list;
}
function continueSetup(kind,steps){
  const state=stateOf(kind),title=widgetInfo(config,kind)?.title||kind;
  // The install sheet guessed from the manifest; the layout entry now knows.
  if(state.key==='connect'&&!steps.includes('Connect'))steps=SETUP;
  if(state.key==='connect'&&steps.includes('Connect'))return sourceForm(kind,undefined,{step:setupSteps('Connect',steps),onSaved:()=>continueSetup(kind,steps)});
  if(state.key==='place')return placeDialog(kind,{step:setupSteps('Place',steps)});
  if(state.key==='ready')notice(title+' is set up.');
}
function recordInstalled(info){
  info=localizedPackage(info);
  installedPackages.set(info.id,info);
  if(!change(()=>recordPackage(config,info),false))throw Error('Could not save this package.');
  syncSourceTables();
  return info;
}
const MAX_PACKAGE=8388608,MAX_LEGACY=65536;
const usesBuiltinId=info=>info.origin==='bundled'||Object.hasOwn(titles,info.id);
// Several package ZIPs at once: one sheet lists them all with what each may do, and installs
// the ticked ones. Updates keep their sections. New widgets wait in Widgets to be set up.
async function installMany(files){
  const checked=[];
  for(const file of files){
    try{
      if(!file.name.toLowerCase().endsWith('.zip'))throw Error('Install this one by itself.');
      if(file.size>MAX_PACKAGE)throw Error('Package exceeds 8 MiB');
      const bytes=new Uint8Array(await file.arrayBuffer()),info=await invoke('inspect_widget_package',bytes);
      if(info.apiVersion!==2)throw Error('Install this one by itself.');
      if(usesBuiltinId(info))throw Error('A built-in widget already uses this ID.');
      checked.push({file:file.name,info:localizedPackage(info),bytes});
    }catch(e){checked.push({file:file.name,error:e.message||String(e)})}
  }
  const {packages,skipped,failed}=planBatch(checked,id=>{const old=config.plugins.find(p=>p.id===id);return old?installedPackages.get(id)?.version||old.version||null:undefined});
  const list=el('ul','package-batch'),lines=new Map();
  for(const entry of packages){
    const item=el('li'),box=input('','checkbox'),label=el('label','package-batch-name'),status=el('small','sub',batchLabel(entry));
    box.checked=entry.selected;box.onchange=()=>{entry.selected=box.checked;count()};
    label.append(box,el('strong','',entry.info.title),status);
    const can=el('ul','package-permissions');
    for(const line of permissionSummary(entry.info,config.plugins.find(p=>p.id===entry.info.id)))can.append(el('li','',line));
    item.append(label,can);list.append(item);lines.set(entry,{box,status});
  }
  const fields=[list];
  if(failed.length){
    const bad=el('ul','package-batch-failed');for(const {file,error} of failed)bad.append(el('li','',file+': '+error));
    fields.push(el('h3','','Can’t be installed'),bad);
  }
  if(skipped.length)fields.push(el('p','sub',skipped.length===1?'1 older file of the same widget is left out.':skipped.length+' older files of the same widgets are left out.'));
  const dialog=formDialog('Install widgets',fields,async()=>{
    if(!packages.some(p=>p.selected&&!p.done))throw Error('Choose a widget to install.');
    const result=await installBatch(packages,async({bytes})=>recordInstalled(await invoke('install_widget_package',bytes)),(entry,error)=>{
      const {box,status}=lines.get(entry);
      status.textContent=error?'Not installed: '+error:'Installed · '+(entry.info.version||'');
      if(!error)box.disabled=true;
    });
    loadMarketIds();
    if(result.done.length)await completeHandoffs();
    count();
    if(result.failed.length)throw Error(result.failed.length===1?'1 widget wasn’t installed.':result.failed.length+' widgets weren’t installed.');
    notice(result.done.length===1?result.done[0].info.title+' installed.':result.done.length+' widgets installed.');
  },'Install');
  const submit=dialog.querySelector('button.primary');
  function count(){const n=packages.filter(p=>p.selected&&!p.done).length;submit.textContent=n?'Install '+n+(n===1?' widget':' widgets'):'Install'}
  count();
}
function installSheet(info,install,after){
  info=localizedPackage(info);
  const old=config.plugins.find(p=>p.id===info.id);
  const steps=old?null:SETUP.filter(step=>step!=='Connect'||(info.sources?.min||0)>0);
  if(usesBuiltinId(info))throw Error('A built-in widget already uses this ID.');
  const permissions=el('ul','package-permissions');
  for(const line of permissionSummary(info,old))permissions.append(el('li','',line));
  const fields=[...(steps?[setupSteps('Review access',steps)]:[]),el('p','',info.description||'')];
  const facts=packageFacts(info);
  if(facts)fields.push(el('p','package-facts',facts));
  fields.push(el('h3','','This widget'));
  fields.push(permissions);
  formDialog((old?'Update ':'Install ')+info.title,fields,async()=>{
    const installedInfo=recordInstalled(await install());
    loadMarketIds();
    await completeHandoffs();
    try{await after?.()}catch{}
    if(steps)setTimeout(()=>continueSetup(installedInfo.id,steps));
  },old?'Update widget':'Install widget');
}
// A package connector's recent console output, refreshed while the dialog is open.
function connectorLog(kind,title){
  const dialog=el('dialog','connector-log'),list=el('ol','connector-log-lines');
  list.setAttribute('aria-live','polite');
  let timer;
  async function draw(){
    try{
      const lines=await invoke('package_logs',{id:kind});
      const atEnd=list.scrollTop+list.clientHeight>=list.scrollHeight-4;
      list.replaceChildren(...(lines.length?lines.map(line=>{
        const item=el('li','log-'+line.level);
        item.append(el('time','',new Date(line.at).toLocaleTimeString()),el('span','',line.text));
        return item;
      }):[el('li','sub','No output yet. Place the widget on a page to start its connector.')]));
      if(atEnd)list.scrollTop=list.scrollHeight;
    }catch(e){list.replaceChildren(el('li','log-error',String(e)))}
    timer=setTimeout(draw,2000);
  }
  const footer=el('footer');footer.append(button('Close',()=>dialog.close()));
  dialog.append(el('h2','',title+' · Connector log'),list,footer);
  dialog.onclose=()=>{clearTimeout(timer);dialog.remove()};
  document.body.append(dialog);dialog.showModal();draw();
}
// A widget's card in Widgets: who it's from, what it needs, and the action that fixes it.
function studioCard(kind){
  const info=widgetInfo(config,kind),card=el('article','panel studio-card'),state=stateOf(kind),trust=trustOf(kind);
  // The title opens the widget page, as a Marketplace card's title opens its listing.
  const open=button(info.title,()=>widgetSettings(kind),'market-open');open.setAttribute('aria-label',info.title+' settings');
  const name=el('h3');name.append(open);
  const title=el('div','card-title');title.append(tag(kind),name);
  const badges=el('div','card-badges');badges.append(badge(trust));
  // Built-in widgets update with Dashledge, so their own version means nothing here.
  if(info.version&&trust.key!=='builtin')badges.append(el('small','card-meta','v'+info.version));
  badges.append(badge(state));
  const description=info.description||(info.apiVersion===2?'':info.feed==='json'?'Reads '+info.field+' from a JSON connection.':'Reads '+info.field+' from '+thisComputerLower+'.');
  card.append(title,el('p','card-description',description),badges);
  const primary=button(state.action,()=>fixState(kind,state),state.key==='ready'?'':'primary');
  primary.setAttribute('aria-label',state.action+': '+info.title);
  const actions=row(primary);
  // A built-in widget can't be uninstalled, only hidden until Restore bundled widgets.
  const hide=trust.key==='builtin',verb=hide?'Hide':'Remove';
  const remove=button(verb,()=>removePackage(info,null,{hide}),'quiet');remove.setAttribute('aria-label',verb+' '+info.title);
  actions.append(remove);card.append(actions);
  return card;
}
// Author tools: the example package, an unpacked folder that reloads as it changes, and a
// package file. Studio shows them; Widgets keeps what's installed.
function authorTools(){
  const upload=input('','file');upload.accept='.zip,.json';upload.multiple=true;upload.hidden=true;
  upload.onchange=async()=>{
    try{
      if(upload.files.length>1)return await installMany([...upload.files]);
      const f=upload.files[0];if(!f)return;
      const legacy=f.name.toLowerCase().endsWith('.json');
      if(f.size>(legacy?MAX_LEGACY:MAX_PACKAGE))throw Error('Package exceeds '+(legacy?'64 KiB':'8 MiB'));
      const bytes=legacy?null:new Uint8Array(await f.arrayBuffer());
      const manifest=legacy?JSON.parse(await f.text()):await invoke('inspect_widget_package',bytes);
      if(manifest.apiVersion===2)return installV2(manifest,bytes);
      const pkg=plugin(manifest),old=config.plugins.find(p=>p.id===pkg.id);
      if(pkg.iconData){const image=new Image();image.src=pkg.iconData;await image.decode()}
      formDialog((old?'Update ':'Install ')+pkg.title,[el('p','',pkg.description||(pkg.feed==='mac'?(onMac?'Reads local Mac metrics.':'Reads this computer’s metrics.'):'Reads from a JSON endpoint.'))],()=>{
        const saved=change(()=>{
          if(old){
            config.plugins[config.plugins.findIndex(p=>p.id===pkg.id)]=pkg;
            if(old.feed!==pkg.feed)for(const {page,index} of placements(config,pkg.id))page.slots[index].source=defaultSource(config,pkg.id);
          }else config.plugins.push(pkg);
        },false);
        if(!saved)throw Error('Could not save this package.');
      },old?'Update widget':'Install widget');
    }catch(e){notice(e.message||String(e))}finally{upload.value=''}
  };
  const sample=button('Download example',async()=>{
    sample.disabled=true;
    try{if(await invoke('save_widget_example'))notice('Example package saved.')}catch(e){notice(String(e))}finally{sample.disabled=false}
  });
  // Authors: load a package folder in place; it reloads when its files change.
  const unpacked=button('Load unpacked package',async()=>{
    unpacked.disabled=true;
    try{
      const chosen=await invoke('choose_unpacked_package');
      if(!chosen)return;
      const info=localizedPackage(chosen);
      installedPackages.set(info.id,info);
      if(!change(()=>recordPackage(config,info),false))throw Error('Could not save this package.');
      syncSourceTables();notice(info.title+' loaded from its folder. Edits reload it.');
    }catch(e){notice(e.message||String(e))}finally{unpacked.disabled=false}
  });
  return {upload,sample,unpacked,install:decorated('Install packages…',()=>upload.click(),'plus','primary')};
}
function plugins(){
  main.append(widgetsHeading('Widget Studio',row(button('Build a widget',()=>go('Studio'),'quiet'))));
  const removed=(config.removedWidgets||[]).filter(kind=>!leftOut.has(kind));
  if(removed.length){
    const restore=el('details','restore-widgets');restore.append(el('summary','','Restore bundled widgets'));
    const choices=row();for(const k of removed)choices.append(button('Restore '+titles[k],()=>change(()=>{config.removedWidgets=config.removedWidgets.filter(v=>v!==k)},false)));
    restore.append(choices);main.append(restore);
  }
  const groups=catalogGroups(config);
  if(!groups.length)return;
  loadCatalogQuietly();
  // Widgets that need you come first, in a cream band, each with the action that fixes it.
  const needs=groups.flatMap(([,kinds])=>kinds).filter(kind=>NEEDS_YOU.has(stateOf(kind).key));
  if(needs.length){
    const band=el('section','needs-band'),count=el('div','needs-band-count'),list=el('div','needs-band-list');
    band.setAttribute('aria-label','Needs you');
    count.append(el('strong','',String(needs.length)),el('span','',needs.length===1?'needs you':'need you'));
    for(const kind of needs){
      const state=stateOf(kind),info=widgetInfo(config,kind),item=el('div','needs-band-item'),text=el('div','needs-band-text');
      const open=button(info.title,()=>widgetSettings(kind),'market-open');open.setAttribute('aria-label',info.title+' settings');
      text.append(open,el('small','',state.label));
      const fix=button(state.action,()=>fixState(kind,state),'ink');fix.setAttribute('aria-label',state.action+': '+info.title);
      item.append(tag(kind),text,fix);list.append(item);
    }
    band.append(count,list);main.append(band);
  }
  // Every widget as a card, filtered by category and search.
  if(studioCategory!==null&&!groups.some(([name])=>name===studioCategory))studioCategory=null;
  const filters=el('div','studio-filters'),chips=el('div','tray-chips'),grid=el('div','studio-grid'),search=input(studioQuery);
  search.type='search';search.placeholder='Find a widget';search.setAttribute('aria-label','Find a widget');
  const searchBox=el('div','search-box');searchBox.append(icon('find'),search);
  chips.setAttribute('role','group');chips.setAttribute('aria-label','Categories');
  const total=groups.reduce((n,[,kinds])=>n+kinds.length,0);
  for(const [name,label] of [[null,'All '+total],...groups.map(([g,kinds])=>[g,g+' '+kinds.length])]){
    const chip=button(label,()=>{studioCategory=name;for(const c of chips.children){const on=c===chip;c.classList.toggle('selected',on);c.setAttribute('aria-pressed',String(on))}fill()},name===studioCategory?'selected':'');
    chip.setAttribute('aria-pressed',String(name===studioCategory));chips.append(chip);
  }
  const fill=()=>{
    const query=studioQuery.trim().toLowerCase();
    const kinds=groups.filter(([g])=>studioCategory===null||g===studioCategory||query).flatMap(([,k])=>k)
      .filter(k=>{const t=widgetInfo(config,k)?.title||k;return !query||t.toLowerCase().includes(query)||k.toLowerCase().includes(query)});
    grid.replaceChildren(...(kinds.length?kinds.map(studioCard):[el('p','sub','No matching widgets')]));
  };
  search.oninput=()=>{studioQuery=search.value;fill()};
  filters.append(chips,searchBox);main.append(filters,grid);fill();
}

function previewButton(){
  return decorated('Show Window Preview',()=>invoke('open_preview').catch(e=>notice(String(e))),'preview','primary');
}
function settingRow(label,control,extra){
  const line=el('div','setting-row'),title=el('label','',label);
  if(control.id)title.htmlFor=control.id;
  line.append(title,control);if(extra)line.append(extra);return line;
}
function preference(key,type){
  const p=general(),control=el('input');control.type=type;control.id='pref-'+key;
  if(type==='checkbox')control.checked=p[key];else control.value=p[key];
  if(type==='number'){control.min=1;control.max=240;control.step=1;}
  const write=()=>{if(!control.reportValidity()||type==='number'&&!control.value)return;
    const value=type==='checkbox'?control.checked:type==='number'?control.valueAsNumber:control.value;
    updateGeneral({[key]:value}).catch(e=>notice(String(e)));
  };
  if(type==='color')control.oninput=write;else control.onchange=write;
  return control;
}
// Overview: is the Edge working, and what needs you. Settings opens here. Mac access and
// the display arrive after the first paint; refreshSignals repaints when they change.
// updateRunning: a check Settings started. Until it returns, an older status can't replace its progress,
// even after the Updates tab is drawn again.
let appVersion='',updateState=null,updateRunning=false,signalsSeen='';
const signals={access:null,display:null};
const bundledNeedsSource=slot=>!!packageInfo.get(slot.kind)?.sources&&!config.sources.some(s=>s.kind===slot.kind&&s.id===slot.source);
const kindTitle=kind=>widgetInfo(config,kind)?.title||titles[kind]||handoffTitle(config,kind)||kind;
function needsList(){
  return needsYou(config,{stateOf,titleOf:kindTitle,bundledNeedsSource,access:signals.access,display:signals.display,directTouch:general().directTouch,dockLock:general().dockLock});
}
async function refreshSignals(){
  const [access,display]=await Promise.all([(onMac?invoke('mac_access').catch(()=>signals.access):null),invoke('display_info')]);
  Object.assign(signals,{access,display});
  paintDevice(display);
  const seen=JSON.stringify([needsList().map(item=>item.id),display.enabled,display.connected,display.size,display.touch?.state]);
  if(seen===signalsSeen)return;
  signalsSeen=seen;
  if(tab==='Overview'&&!document.querySelector('dialog[open]'))render();else paintNav();
}
// One set of words for the Edge wherever Settings shows it (the tray uses the same).
const edgeWords=d=>!d?'Checking…':d.enabled?(d.connected?'On the Edge':'Waiting for the Edge'):'Edge off';
function paintDevice(d){
  document.querySelector('#device-status').textContent=edgeWords(d);
  document.querySelector('.hardware-status').classList.toggle('online',!!d?.enabled&&!!d.connected);
}
function touchState(d,prefs){
  if(!d)return ['Checking touch','muted'];
  if(d.touch?.state==='unsupported')return ['System touch','muted'];
  if(!d.enabled)return ['Touch released while the Edge is off','muted'];
  // Windows keeps the panel, so there is no direct touch to turn off; it has to map it to the Edge.
  if(system==='windows')return {on:['Touch on','ok'],needsMapping:['Touch on another display','warning'],failed:['No touchscreen','muted'],off:['Waiting for the Edge','muted']}[d.touch?.state]||['Checking touch','muted'];
  if(!prefs.directTouch)return ['Direct touch off','muted'];
  return {on:['Touch on','ok'],starting:['Connecting touch','muted'],needsPermission:[onMac?'Touch needs Input Monitoring':'Touch needs access','warning'],failed:['Touch unavailable','danger']}[d.touch?.state]||['Touch off','muted'];
}
function overviewTab(){
  main.append(heading('Overview'));
  loadCatalogQuietly();
  const d=signals.display,prefs=general(),counts=overviewCounts(config,bundledNeedsSource),showing=current(config);
  const card=(key,value,detail,[text,tone],open)=>{
    const b=button('',open,'overview-card');
    b.append(el('span','overview-key',key),el('strong','overview-value',value),detail,el('span','market-badge '+tone,text));
    return b;
  };
  const orientation=prefs.vertical?'vertical':'horizontal';
  const edge=card('Edge',edgeWords(d),
    el('small','sub',d?.size?d.size+' · '+orientation:orientation[0].toUpperCase()+orientation.slice(1)),touchState(d,prefs),()=>go('Display'));
  const fixes=counts.fixes;
  const pages=card('Pages',counts.pages+(counts.pages===1?' page · ':' pages · ')+counts.widgets+(counts.widgets===1?' widget':' widgets'),
    el('small','sub','The Edge is showing '+showing.name),fixes?[fixes+(fixes===1?' tile needs':' tiles need')+' a fix','warning']:['Every tile ready','ok'],
    ()=>{chosen=showing.id;index=0;go('Layouts')});
  const waiting=marketState.view?marketState.view.plugins.filter(p=>p.update).length:null;
  const updateLine=el('small','sub',updateSummary(updateState));updateLine.setAttribute('role','status');
  const app=card('Campo-Deck',appVersion?'Version '+appVersion:'Campo-Deck',updateLine,
    waiting===null?['Checking widgets','muted']:waiting?[waiting+(waiting===1?' widget update':' widget updates')+' waiting','accent']:['Widgets up to date','ok'],()=>go('Updates'));
  invoke('update_status').then(status=>{updateState=status;if(updateLine.isConnected)updateLine.textContent=updateSummary(status)}).catch(()=>{});
  const cards=el('div','overview-cards');cards.append(edge,pages,app);main.append(cards);
  // Needs you: one fix per row, the same routes the Edge's tiles use.
  const items=needsList(),needs=el('section','panel needs-panel'),title=el('h2','','Needs you');
  if(items.length)title.append(el('span','needs-count',String(items.length)));
  needs.append(title);
  if(!items.length)needs.append(el('p','empty-info',signals.display?'Nothing needs you. Every widget on the Edge has what it needs.':'Checking…'));
  const symbols={display:'display',touch:'display',access:'connections',tile:'pages'};
  for(const item of items){
    const line=el('div','needs-row'),text=el('div','needs-text');
    text.append(el('strong','',item.title),el('small','sub',item.detail));
    const fix=button(item.action.label,()=>{
      if(item.action.privacy)invoke('open_privacy',{pane:item.action.privacy}).catch(e=>notice(String(e)));
      else followTarget(settingsTarget(config,item.action.route));
    },'primary');
    fix.setAttribute('aria-label',item.action.label+': '+item.title);
    const mark=item.kind?tag(item.kind):el('span','kind-icon');
    if(!item.kind)mark.append(icon(symbols[item.id.split(':')[0]]||'info'));
    line.append(mark,text,el('span','needs-why',item.why),fix);needs.append(line);
  }
  main.append(needs);
  // Quick actions and a summary of Connections.
  const actions=panel('Quick actions',row(button('Edit the '+showing.name+' page',()=>{chosen=showing.id;index=0;go('Layouts')}),
    button('Add a widget',()=>go('Widget Studio')),button('Browse plugins',()=>go('Marketplace'))));
  // What Connections holds, counted the way that page shows it: hosts and their
  // connections, accounts that are actually connected, and Mac access by answer.
  const hosts=serverGroups(config),links=hosts.reduce((n,g)=>n+g.connections.length,0);
  const permissions=MAC_ACCESS.filter(item=>!item.kinds||item.kinds.some(k=>installed(config,k)));
  const reachLines=el('div','reach-lines');
  // `alpaca` is true, false, or null while it can't be checked (a locked vault).
  const drawReach=alpaca=>{
    const accounts=[];
    if(Object.keys(slackWidgets).some(k=>installed(config,k)))accounts.push(!!slackAccount());
    if(installed(config,'markets'))accounts.push(alpaca);
    if(installed(config,'googledesk'))accounts.push(true);
    const linked=accounts.filter(a=>a===true).length,unknown=accounts.filter(a=>a===null).length;
    const answers=permissions.map(item=>signals.access?accessValue(signals.access,item.key):undefined);
    const allowed=answers.filter(a=>a==='allowed').length,off=answers.filter(a=>a==='denied').length,later=answers.length-allowed-off;
    const access=!signals.access?'Checking Mac access':[allowed+' allowed',off?off+' off':'',later?later+' not checked yet':''].filter(Boolean).join(' · ');
    reachLines.replaceChildren(
      el('p','sub',hosts.length+(hosts.length===1?' server':' servers')+' · '+links+(links===1?' connection':' connections')),
      el('p','sub',accounts.length?linked+' of '+accounts.length+' shared accounts connected'+(unknown?' · '+unknown+' not checked':''):'No shared accounts'),
      ...(onMac?[el('p','sub','Mac access: '+access)]:[]));
  };
  drawReach(installed(config,'markets')?null:false);
  if(installed(config,'markets'))invoke('markets_status').then(state=>{if(reachLines.isConnected)drawReach(state==='connected')},()=>{});
  const reach=panel('Connections',reachLines,button('Open Connections',()=>go('Connections')));
  const grid=el('div','general-grid');grid.append(actions,reach);main.append(grid);
  const poll=setInterval(()=>refreshSignals().catch(()=>{}),5000);
  cleanupTab=()=>clearInterval(poll);
}
// The touch test's last answer, kept while Settings is open.
let touchTestState={pending:null,result:null,line:null};
window.addEventListener('storage',e=>{
  if(e.key!==TOUCH_RESULT_KEY||!e.newValue)return;
  try{
    const result=JSON.parse(e.newValue);if(result.id!==touchTestState.pending)return;
    touchTestState.result=result;
    if(touchTestState.line?.isConnected)touchTestState.line.textContent=describeTap(result);
  }catch{}
});
// Display & touch: whether Dashledge uses the Edge, which display, its orientation, and
// direct touch with its macOS permission. The floating window preview works either way.
// Display & touch: a map of the user's displays with the Edge's state beside it, then
// Touch, Dock and Window preview cards. Each card leads with one status badge.
// Display & touch › On the desktop: pages and widgets pinned to the Mac's desktop, one
// column per Desktop (desktop-pins-view.js, src-tauri/src/desktop_pins.rs).
let desktopPins={pins:[],spaces:null};
// What this system lets a pin's window do (desktop_layer.rs). Off the Mac there are no
// Spaces: every pin is on the desktop, and Wayland can't keep one behind windows or in a spot.
const MAC_ABILITIES={layers:true,position:true,everyDesktop:true,grip:false,ownMoves:false};
const pinAbilities=()=>desktopPins.abilities||MAC_ABILITIES;
const everyWhere=onMac?'every Space':'the desktop';
// The Desktop tab's chosen column, tray category and search, kept across redraws.
let deskTarget='',deskCategory='All',deskQuery='';
const edgeDisplay=d=>d?.enabled&&d.edgeAt?(d.displays||[]).find(x=>x.x===d.edgeAt[0]&&x.y===d.edgeAt[1])?.id||null:null;
function pinDesktops(){const d=signals.display;return desktops(desktopPins.spaces,d?.displays||[],edgeDisplay(d))}
async function reloadPins(){desktopPins=await invoke('desktop_pins');return desktopPins}
// The pin sheet: what to pin, on which Spaces, behind or above windows, and how big to start.
// `preset` is {page, slot} from Pages & layouts, or an existing pin to change its Spaces.
function openPinSheet(preset={},after=()=>{}){
  const editing=preset.id?preset:null,list=pinDesktops(),readable=!!desktopPins.spaces;
  const choices=pinChoices(config,kindTitle);
  let pinning=preset.slot===''||(editing&&!editing.slot)?'page':'widget';
  const what=el('div','segments'),which=el('select'),size=el('select'),layer=el('div','segments');
  let above=editing?.layer==='above';
  const paintWhich=()=>{
    const items=pinning==='page'?choices.pages:choices.widgets;
    which.replaceChildren(...items.map(c=>new Option(c.label,c.page+'|'+c.slot)));
    const want=(preset.page||'')+'|'+(preset.slot||'');
    if(items.some(c=>c.page+'|'+c.slot===want))which.value=want;
  };
  for(const [value,label] of [['widget','A widget'],['page','A whole page']]){
    const b=button(label,()=>{pinning=value;for(const x of what.children)x.classList.toggle('selected',x===b);paintWhich()},value===pinning?'selected':'');
    what.append(b);
  }
  if(!pinAbilities().layers)above=false;
  for(const [value,label] of [[false,'Behind windows'],[true,'Above windows']]){
    const b=button(label,()=>{above=value;for(const x of layer.children)x.classList.toggle('selected',x===b)},value===above?'selected':'');
    layer.append(b);
  }
  paintWhich();
  for(const [key,,label] of SIZES)size.add(new Option(label,key));size.value='medium';
  // Spaces: Every Space, or any of the Desktops. Every Space turns the others off.
  const spaces=el('div','pin-spaces'),boxes=new Map();
  const every=Object.assign(el('input'),{type:'checkbox',checked:editing?editing.spaces==='every':!readable});
  const choice=(input,title,small,cls='')=>{const l=el('label','pin-space'+cls),t=el('span');t.append(title,el('small','',small));l.append(input,t);return l};
  spaces.append(choice(every,'Every Space','Follows you to each Space and stays in one spot.',' every'));
  for(const d of list){
    const on=editing?editing.spaces!=='every'&&editing.spaces.only.includes(d.key):d.current;
    const box=Object.assign(el('input'),{type:'checkbox',checked:on});boxes.set(d.key,box);
    spaces.append(choice(box,d.label+(d.current?' · this Space':''),d.displayName));
  }
  const ok=()=>dialog.querySelector('.form-actions button.primary');
  const count=()=>[...boxes.values()].filter(b=>b.checked).length;
  const paintSpaces=()=>{
    for(const b of boxes.values())b.disabled=every.checked;
    const n=count();
    if(ok())ok().textContent=editing?'Save':!onMac?'Pin':every.checked?'Pin to every Space':'Pin to '+n+(n===1?' Space':' Spaces');
  };
  spaces.addEventListener('change',paintSpaces);
  const note=el('p','pin-note',readable?'It starts in the same spot on each Space. Move it with ⌥ Option-drag on any Space, and only that Space changes. Full-screen apps’ Spaces can’t show it.'
    :'This Mac doesn’t let Campo-Deck read its Spaces, so a pin shows on every Space.');
  const spacesField=el('div','field');spacesField.append(el('span','','Spaces'),spaces,note);
  // Button groups sit in a plain container: inside a <label>, a click on one button
  // would also click the first.
  const group=(title,control)=>{const g=el('div','field');g.append(el('span','',title),control);return g};
  const fields=[];
  if(!editing)fields.push(group('What',what),field('Which',which));
  else fields.push(el('p','sub',pinName(editing,config,kindTitle).title+' · '+subtitle(editing,config,kindTitle,list)));
  // Off the Mac there are no Spaces to choose; Wayland has no layers.
  if(onMac)fields.push(spacesField);
  if(pinAbilities().layers)fields.push(group('Layer',layer));
  if(!editing)fields.push(field('Size to start',size));
  const dialog=formDialog(editing?'Choose Desktops':'Pin to the desktop',fields,async()=>{
    const keys=[...boxes].filter(([,b])=>b.checked).map(([k])=>k);
    if(!every.checked&&!keys.length)throw Error('Choose at least one Space, or Every Space.');
    const [page,slot]=editing?[editing.page,editing.slot||'']:which.value.split('|');
    if(!page)throw Error('Choose what to pin.');
    const share=SIZES.find(([k])=>k===size.value)?.[1]||.5;
    const pinSize=editing?editing.size:startSize(config,{page,slot},share,general().vertical);
    await invoke('desktop_pin_save',{pin:pinEdit({id:editing?.id,page,slot,every:every.checked,keys,above,size:pinSize})});
    await reloadPins();after();
  },'Pin');
  dialog.classList.add('pin-sheet');
  paintSpaces();
}
// The Desktop tab: everything pinned to the Mac's desktop, one column per Desktop. Each
// column adds to and removes from its own Desktop, so nothing is out of reach.
function desktopCard(){
  const section=el('section','panel desk-pins'),badge=el('span','market-badge'),traySlot=el('div','desk-tray');
  let trayItems=new Map();
  const actions=el('div','desk-end');actions.append(badge);
  const grid=el('div','desk-spaces'),unreadable=el('p','sub');
  section.append(unreadable,grid);
  // A slim strip on top: what this is, and the move gesture, large.
  const hero=el('section','pins-strip'),about=el('div','pins-about'),move=el('div','pins-move');
  // The abilities arrive with the pins, after the tab is built, so draw() repaints this.
  const aboutText=el('span');
  const paintAbout=()=>aboutText.textContent=' Live and clickable '+(pinAbilities().layers?'behind your windows, ':'')+'even with the Edge off.'+(onMac?' Each Desktop keeps its own set.':'');
  about.append(el('strong','',onMac?'Your Edge widgets, on your Mac’s desktop.':'Your Edge widgets, on your desktop.'),aboutText);
  paintAbout();
  if(onMac){
    const keys=el('div','pins-keys');keys.setAttribute('aria-label','Hold Option and drag to move');
    keys.append(el('kbd','pins-key','⌥ Option'),el('span','pins-plus','+'),el('span','pins-drag','drag'));
    move.append(keys,el('span','pins-move-text','to move. Drag an edge to resize.'));
  }else{
    // Each pinned window has a grip at its top that shows while the pointer is over it.
    const keys=el('div','pins-keys');keys.setAttribute('aria-label','Drag the bar at the top to move');
    keys.append(el('span','pins-drag','Drag the bar at the top'));
    move.append(keys,el('span','pins-move-text','to move. Drag an edge to resize.'));
  }
  hero.append(about,move);
  let signature='';
  const act=async(work)=>{try{await work();await reloadPins();draw(true)}catch(e){notice(String(e.message||e))}};
  const save=edit=>invoke('desktop_pin_save',{pin:edit});
  const unpin=(pin,key)=>act(()=>invoke('desktop_pin_remove',{id:pin.id,space:removeFromSpace(pin,key).space||null}));
  const rowFor=(pin,column,list)=>{
    const r=el('div','desk-pin'),label=el('div','desk-label'),name=pinName(pin,config,kindTitle);
    label.append(el('strong','',name.title),el('small','sub',subtitle(pin,config,kindTitle,list)));
    const glyph=el('span','desk-pin-icon'+(name.widget?'':' page'),name.title.slice(0,1).toUpperCase());glyph.setAttribute('aria-hidden','true');
    const remove=button('×',()=>unpin(pin,column.key),'desk-pin-remove');
    const where=column.key==='every'?everyWhere:column.label||'the desktop';
    remove.setAttribute('aria-label','Remove '+name.title+' from '+where);remove.title='Remove from '+where;
    const menu=el('details','desk-pin-menu');menu.dataset.menu='';
    const summary=el('summary','','⋯');summary.setAttribute('aria-label','More for '+name.title);
    const items=el('div','pin-menu');
    if(!name.missing)items.append(
      ...(onMac?[button('Choose Desktops…',()=>openPinSheet(pin,()=>draw(true)))]:[]),
      ...(pinAbilities().layers?[button(pin.layer==='above'?'Show behind windows':'Show above windows',()=>act(()=>save(pinEdit({id:pin.id,page:pin.page,slot:pin.slot,every:pin.spaces==='every',keys:pin.spaces==='every'?[]:pin.spaces.only,above:pin.layer!=='above',size:pin.size}))))]:[]),
      button(pinAbilities().position?'Reset position':'Reset size',()=>act(()=>invoke('desktop_pin_reset',{id:pin.id}))),
      button('Edit in Pages & layouts',()=>{const p=config.pages.find(x=>x.id===pin.page);if(!p)return;chosen=p.id;index=Math.max(0,p.slots.findIndex(s=>s.id===pin.slot));activate(p);go('Layouts')}));
    if(pin.spaces!=='every'&&pin.spaces.only.length>1){if(items.childElementCount)items.append(el('hr'));items.append(button('Remove from every Desktop',()=>act(()=>invoke('desktop_pin_remove',{id:pin.id}))))}
    menu.append(summary,items);
    r.append(glyph,label,remove);
    if(items.childElementCount)r.append(menu);
    return r;
  };
  // A Desktop's preview: its display at its real shape, each pin a box carrying its widget's
  // icon. Dragging a box (or arrow keys on it) moves the real window on that Desktop.
  let dragging=false;
  const kindOf=pin=>pin.slot?config.pages.find(p=>p.id===pin.page)?.slots.find(x=>x.id===pin.slot)?.kind
    :config.pages.find(p=>p.id===pin.page)?.slots.find(x=>x.kind!=='empty')?.kind;
  const thumb=(column,monitors)=>{
    const monitor=monitors.find(m=>m.id===column.display)||monitors.find(m=>m.main)||monitors[0];
    const wrap=el('div','desk-thumb-wrap'),t=el('div','desk-thumb'+(column.key==='every'?' every':''));
    if(monitor)t.style.setProperty('--ar',String(monitor.width/monitor.height));
    wrap.append(t);
    // Where the system places windows itself (Wayland), a spot here would mean nothing.
    if(!monitor||column.key===''||!pinAbilities().position)return wrap;
    for(const b of thumbBoxes(column.pins,column.key,monitor)){
      const pin=column.pins.find(p=>p.id===b.id),name=pinName(pin,config,kindTitle).title,kind=kindOf(pin);
      const box=button('',()=>{},'desk-box'+(b.page?' page':''));
      box.dataset.pin=pin.id;box.dataset.space=column.key;
      box.append(kind?tag(kind):icon('pages'));
      box.title=name+' · drag to move it on '+(column.key==='every'?everyWhere:column.label);
      box.setAttribute('aria-label','Move '+name+' on '+(column.key==='every'?everyWhere:column.label)+'. Drag, or use the arrow keys.');
      let fx=b.x,fy=b.y;
      const place=()=>Object.assign(box.style,{left:fx*100+'%',top:fy*100+'%',width:b.w*100+'%',height:b.h*100+'%'});
      place();
      const clamp=()=>{fx=Math.max(0,Math.min(1-b.w,fx));fy=Math.max(0,Math.min(1-b.h,fy))};
      let sent=0;
      const send=done=>{
        const now=Date.now();if(!done&&now-sent<40)return;sent=now;
        invoke('desktop_pin_move',{id:pin.id,space:column.key,x:monitor.x+fx*monitor.width,y:monitor.y+fy*monitor.height,done})
          .then(()=>done&&reloadPins().then(()=>{
            // The redraw replaces this box: arrow keys go on from the new one.
            const focused=document.activeElement===box;draw(true);
            if(focused)[...document.querySelectorAll('.desk-box')].find(b=>b.dataset.pin===pin.id&&b.dataset.space===column.key)?.focus({preventScroll:true});
          })).catch(e=>notice(String(e.message||e)));
      };
      box.addEventListener('pointerdown',e=>{
        if(e.button!==0)return;e.preventDefault();e.stopPropagation();
        const rect=t.getBoundingClientRect(),startX=e.clientX,startY=e.clientY,ox=fx,oy=fy;let moved=false;
        dragging=true;box.setPointerCapture(e.pointerId);box.classList.add('dragging');document.body.classList.add('box-moving');
        const move=ev=>{fx=ox+(ev.clientX-startX)/rect.width;fy=oy+(ev.clientY-startY)/rect.height;clamp();place();moved=true;send(false)};
        const up=()=>{box.removeEventListener('pointermove',move);box.removeEventListener('pointerup',up);box.removeEventListener('pointercancel',up);
          box.classList.remove('dragging');document.body.classList.remove('box-moving');dragging=false;if(moved)send(true)};
        box.addEventListener('pointermove',move);box.addEventListener('pointerup',up);box.addEventListener('pointercancel',up);
      });
      box.addEventListener('click',e=>e.stopPropagation());
      box.addEventListener('keydown',e=>{
        const step=e.shiftKey?.05:.01,d={ArrowLeft:[-step,0],ArrowRight:[step,0],ArrowUp:[0,-step],ArrowDown:[0,step]}[e.key];
        if(!d)return;e.preventDefault();fx+=d[0];fy+=d[1];clamp();place();send(true);
      });
      t.append(box);
    }
    return wrap;
  };
  function draw(force=false){
    if(!section.isConnected&&!force)return;
    // A poll mid-drag would replace the box under the pointer.
    if(dragging&&!force)return;
    const list=pinDesktops(),pins=desktopPins.pins||[],monitors=signals.display?.displays||[];
    const next=JSON.stringify([pins,list,monitors.map(m=>[m.id,m.x,m.y,m.width,m.height]),config.pages.map(p=>[p.id,p.name,p.slots.map(s=>s.kind)])]);
    if(next===signature&&!force)return;
    signature=next;
    paintAbout();
    badge.textContent=badgeText(pins,list);badge.className='market-badge'+(pins.length?' ok':'');
    unreadable.textContent=onMac?(desktopPins.spaces?'':'This Mac doesn’t let Campo-Deck read its Spaces, so pins show on every Space.')
      :pinAbilities().position?'':'Your desktop runs on Wayland, which places every window itself: pins sit among your other windows, and each opens where Wayland puts it. On KDE Plasma, Sway, Hyprland and other desktops with layer shell, install gtk-layer-shell and reopen Campo-Deck to keep pins on the desktop.';
    const cols=columns(pins,list).filter(c=>(desktopPins.spaces||c.key==='every'||c.pins.length)&&(c.key!==''||c.pins.length));
    // The Desktop the tray adds to: the one chosen, else the one in front.
    if(!cols.some(c=>c.key===deskTarget&&c.key!==''))deskTarget=(cols.find(c=>c.current)||cols.find(c=>c.key!==''))?.key||'every';
    const target=cols.find(c=>c.key===deskTarget);
    grid.replaceChildren(...cols.map(column=>{
      const chosen=column.key===deskTarget;
      const col=el('div','desk-space'+(column.current?' current':'')+(chosen?' selected':'')),name=el('div','desk-space-name'),title=el('div','desk-space-title');
      title.append(el('strong','',column.label),el('small',column.current?'here':'sub',column.sub));
      name.append(title);
      if(column.key!==''){
        // Choosing a Desktop is like selecting a section on the Edge: the tray adds there.
        const pick=button(chosen?'Adding here':'Add here',()=>{deskTarget=column.key;draw(true)},'desk-space-pick'+(chosen?' selected':''));
        pick.setAttribute('aria-pressed',String(chosen));
        pick.setAttribute('aria-label',(chosen?'Adding to ':'Add to ')+(column.key==='every'?everyWhere:column.label));
        name.append(pick);
        col.addEventListener('click',e=>{if(!e.target.closest('button,summary,details')&&deskTarget!==column.key){deskTarget=column.key;draw(true)}});
        // A drop target for tray tiles (trayDrag).
        col.dataset.key=column.key;
      }
      const rows=el('div','desk-pin-list');
      rows.append(...(column.pins.length?column.pins.map(p=>rowFor(p,column,list)):[el('p','desk-pins-empty',column.key===''?'':'Nothing here yet. Drag a widget here, or click one in the list.')]));
      col.append(name,thumb(column,monitors),rows);return col;
    }));
    // The tray: the same one as Pages & layouts, adding to the chosen Desktop.
    const where=deskTarget==='every'?everyWhere:target?.label||'the desktop';
    trayItems=new Map();
    const iconOf=item=>{if(item.slot)return tag(item.kind);const first=config.pages.find(p=>p.id===item.page)?.slots.find(x=>x.kind!=='empty');return first?tag(first.kind):icon('pages')};
    const noteOf=item=>{
      if(item.state==='added')return {text:'On '+where,tone:'ok'};
      if(item.state==='everywhere')return {text:'On '+everyWhere,tone:'ok'};
      if(item.state==='elsewhere')return {text:'Also on '+whereText(item.pin,list)};
      return {text:item.slot?item.pageName+' page':'Whole page'};
    };
    const groups=addChoices(config,pins,deskTarget,kindTitle).map(g=>[g.title.replace(/ page$/,''),g.items.map(item=>{
      const key=item.page+'|'+item.slot,done=item.state==='added'||item.state==='everywhere';
      const entry={...item,pageName:config.pages.find(p=>p.id===item.page)?.name||''};
      trayItems.set(key,entry);
      return {key,label:item.label,match:g.title+' '+(item.kind||''),icon:iconOf(entry),note:noteOf(entry),selected:done,
        aria:done?item.label+', '+noteOf(entry).text:'Add '+item.label+' to '+where};
    })]);
    const t=widgetTray({title:'Add to '+where,groups,category:()=>deskCategory,setCategory:c=>deskCategory=c,query:deskQuery,
      onPick:item=>{const entry=trayItems.get(item.key);if(entry&&!item.selected)addItem(entry,deskTarget)},
      // Dragged onto any Desktop's column, the tile adds there.
      drop:{at:(x,y)=>document.elementFromPoint(x,y)?.closest?.('.desk-space[data-key]')||null,
        place:(item,col)=>{const entry=trayItems.get(item.key);if(entry){deskTarget=col.dataset.key;addItem(entry,col.dataset.key)}},
        start:()=>dragging=true,end:()=>dragging=false},
      hint:onMac?'Click a widget to add it to the chosen Desktop, or drag it onto any Desktop.':'Click a widget, or drag it onto your desktop, to pin it.'});
    t.onQuery(q=>deskQuery=q);
    // Keep the user's place in the list across a redraw.
    const scrolled=traySlot.querySelector('.library-list')?.scrollTop||0;
    traySlot.replaceChildren(t.section);
    t.section.querySelector('.library-list').scrollTop=scrolled;
  }
  const addItem=async(item,key)=>{
    if((item.state==='added'&&key===deskTarget)||item.state==='everywhere')return;
    try{await save(addToSpace(item,key,startSize(config,item,.5,general().vertical)));await reloadPins();draw(true)}
    catch(e){notice(String(e.message||e))}
  };
  return {hero,section,traySlot,actions,draw};
}
// Outlines on Display & touch's map: what's pinned to the Space in front.
function outlinePins(box,shown){
  const list=pinDesktops(),here=list.find(d=>d.current);
  for(const pin of desktopPins.pins||[]){
    if(pin.orphaned)continue;
    const key=pin.spaces==='every'?'every':here&&pin.spaces.only.includes(here.key)?here.key:null;
    const f=key&&pin.frames?.[key];if(!f)continue;
    const display=shown.find(x=>x.id===f.display);
    const target=display&&box.querySelector('.desk-display[data-display="'+CSS.escape(display.id)+'"]');if(!target)continue;
    const i=el('i','pinned');
    Object.assign(i.style,{left:(f.x-display.x)/display.width*100+'%',top:(f.y-display.y)/display.height*100+'%',width:f.w/display.width*100+'%',height:f.h/display.height*100+'%'});
    target.append(i);
  }
}
function desktopTab(){
  const card=desktopCard();
  const work=el('div','layout-work desk-work');work.append(card.section,card.traySlot);
  main.append(heading('Desktop',card.actions),card.hero,work);
  const refresh=()=>Promise.all([invoke('display_info').catch(()=>signals.display),reloadPins().catch(()=>desktopPins)])
    .then(([d])=>{signals.display=d;card.draw()}).catch(e=>notice(String(e.message||e)));
  if(signals.display)card.draw();
  refresh();
  // The Space in front and the windows' spots change from outside Settings.
  const poll=setInterval(()=>{if(!card.section.isConnected){clearInterval(poll);return}refresh()},3000);
  cleanupTab=()=>clearInterval(poll);
}
function displayTab(){
  main.append(macHeading('Display'));
  const systemName=onMac?'macOS':system==='windows'?'Windows':'your desktop';
  const hero=el('section','panel desk-hero'),map=el('div','desk-map'),state=el('div','desk-state');
  map.setAttribute('role','group');map.setAttribute('aria-label','Your displays');
  hero.append(map,state);
  const touch=el('section','panel desk-card'),dock=el('section','panel desk-card'),preview=el('section','panel desk-card');
  const cardHead=(title,badge)=>{const h=el('div','desk-card-head');h.append(el('h2','',title),badge);return h};
  const badge=()=>{const b=el('span','market-badge');b.setAttribute('role','status');return b};
  const paintBadge=(b,text,tone)=>{b.className='market-badge '+(tone==='bad'?'danger':tone||'');b.textContent=text};
  const permissionRow=(name,why,pane,value)=>{
    const st=accessState(value,pane),line=el('div','desk-line desk-permission'),label=el('div','desk-label');
    label.append(el('strong','',name),el('small','sub',why));
    const open=button('Open',()=>invoke('open_privacy',{pane}).catch(e=>notice(String(e))),st.fix?'primary':'');
    open.setAttribute('aria-label','Open '+name+' in System Settings');
    const end=el('div','desk-end');end.append(el('span','market-badge '+(st.tone==='bad'?'danger':st.tone),st.label),open);
    line.append(label,end);return line;
  };
  const line=(label,control,why)=>{const r=el('div','desk-line'),l=el('label','desk-label');l.append(el('strong','',label));if(why)l.append(el('small','sub',why));if(control.id)l.htmlFor=control.id;r.append(l,control);return r};

  // Linux: reading the panel needs access to its input nodes. The .deb's and .rpm's udev rule gives
  // the Edge's; otherwise show the one command that adds it for the chosen panel.
  let linuxAccess='';
  const drawLinuxAccess=(d,prefs)=>{
    const need=d.touch?.state==='needsPermission'&&d.enabled&&prefs.directTouch;
    const command=linuxTouchCommand(prefs.touchVendor,prefs.touchProduct),next=need?command:'';
    if(next===linuxAccess)return;
    linuxAccess=next;
    if(!need){permission.replaceChildren();return}
    const code=el('code','endpoint touch-rule',command);
    const copy=button('Copy command',()=>navigator.clipboard.writeText(command).then(()=>{copy.textContent='Copied'},()=>{
      getSelection()?.selectAllChildren(code);notice('Select the command and copy it.')}));
    const block=el('div','desk-access');
    block.append(el('strong','','Touch panel access'),
      el('small','sub','Linux lets only some programs read a touchscreen directly. The .deb and .rpm packages allow it for the Edge. With the AppImage, or another panel, run this once in a terminal. Campo-Deck picks the panel up within a few seconds:'),
      code,copy);
    permission.replaceChildren(block);
  };
  // Windows: the panel stays Windows' own touchscreen, so its taps reach the Edge only once
  // Windows maps it to the Edge's display. Say where they go now and offer Windows' setup.
  let windowsMapping='';
  const drawWindowsMapping=d=>{
    const state=d.enabled&&d.connected?d.touch?.state:'',next=JSON.stringify([state,d.touch?.detail]);
    if(next===windowsMapping)return;
    windowsMapping=next;
    if(state!=='needsMapping'&&state!=='failed'){permission.replaceChildren();return}
    const block=el('div','desk-access');
    // The badge already says No touchscreen; the block says why.
    if(state==='failed'){block.append(el('small','sub',d.touch.detail||'Windows doesn’t see the Edge’s touchscreen.'));permission.replaceChildren(block);return}
    const setup=button('Set up touch',async()=>{try{await invoke('open_touch_setup')}catch(e){notice(String(e))}});
    block.append(el('strong','','Taps go to '+(d.touch.detail==='no display'?'no display':d.touch.detail)),
      el('small','sub','Windows sends the Edge’s taps to another display. Set up touch opens Windows’ own setup, which may ask for an administrator. When a screen turns white, press Enter until the Edge shows it, then tap the Edge.'),
      setup);
    permission.replaceChildren(block);
  };
  // Touch: direct touch, the touchscreen, its permission, and a test tap.
  const touchBadge=badge(),status=el('small','sub desk-status'),retry=button('Retry',async()=>{try{await invoke('retry_touch');refresh()}catch(e){notice(String(e))}});
  status.setAttribute('role','status');
  const tapLine=el('small','sub tap-result',describeTap(touchTestState.result));tapLine.setAttribute('role','status');
  const tryTouch=button('Test touch',()=>{
    const request=requestTest();touchTestState={pending:request.id,result:null,line:tapLine};
    localStorage.setItem(TOUCH_TEST_KEY,JSON.stringify(request));tapLine.textContent='Tap the circle on the Edge.';
  },'primary');
  touchTestState.line=tapLine;
  const touchPick=el('div','desk-slot'),permission=el('div','desk-slot');let touchSignature='';
  // Which touchscreen to take over. Automatic is the Edge's own panel and never another one.
  const drawTouchPick=d=>{
    const prefs=general(),next=JSON.stringify([d.touchscreens,prefs.touchVendor,prefs.touchProduct]);
    if(next===touchSignature)return;
    touchSignature=next;
    const options=touchscreenOptions(d.touchscreens||[],prefs.touchVendor,prefs.touchProduct);
    const chosen=prefs.touchVendor&&prefs.touchProduct?prefs.touchVendor+':'+prefs.touchProduct:'';
    const pick=select(options,chosen,async v=>{
      const [vendor,product]=v?v.split(':').map(Number):[0,0];
      try{await updateGeneral({touchVendor:vendor,touchProduct:product})}catch(e){notice(String(e))}
      refresh();
    });pick.id='touch-device';
    touchPick.replaceChildren(line('Touchscreen',pick,'Automatic is the Edge’s own panel, never another one.'));
  };
  const another=el('details','desk-more');another.append(el('summary','','Using another touch monitor?'),
    el('p','sub','Choose its screen under Display above and its panel under Touchscreen. Campo-Deck’s pages are laid out for the Edge’s wide 32:9 shape, so on another shape they show smaller, with empty bands; full-screen widgets fill the display.'));
  const testRow=el('div','desk-line desk-test');testRow.append(tapLine,tryTouch);
  const stuck=el('div','desk-stuck');stuck.append(status,retry);
  // Direct touch takes the panel over: through macOS on the Mac, with an evdev grab on Linux.
  if(onMac||system==='linux')touch.append(cardHead('Touch',touchBadge),
    line('Direct touch',preference('directTouch','checkbox'),onMac?'Taps go to Campo-Deck; your Mac’s pointer stays where it is.':'Taps go to Campo-Deck; your pointer stays where it is, and no other window sees them.'),
    touchPick,permission,stuck,testRow,another);
  // On Windows the panel stays the system's touchscreen: the card checks that Windows maps it
  // to the Edge and offers Windows' own setup when it doesn't.
  else if(system==='windows')touch.append(cardHead('Touch',touchBadge),
    el('p','sub','The Edge’s panel stays Windows’ own touchscreen. A tap on the Edge goes to Campo-Deck without taking the keyboard from the app you’re typing in.'),
    permission,touchPick,testRow,another);
  else touch.append(cardHead('Touch',touchBadge),el('p','sub','Here the Edge’s panel works as an ordinary touchscreen, so a tap goes to whatever is under it.'),
    el('p','sub','If taps land on the wrong display, map the touchscreen to the Edge in your desktop’s display or touchscreen settings.'));

  // Dock: keep the macOS Dock off the Edge. One status line; the details sit behind About.
  const dockBadge=badge(),dockStatus=el('p','desk-status-line'),dockLayout=el('div','dock-layout'),dockPermission=el('div','desk-slot'),dockWhy=el('p','sub');
  dockStatus.setAttribute('role','status');
  const limits=el('details','desk-more dock-about'),limitList=el('ul','dock-limits');
  limits.append(el('summary','','About Dock lock'),el('p','sub',DOCK_LOCK_ABOUT),dockWhy,limitList);
  const lockBox=preference('dockLock','checkbox');lockBox.addEventListener('change',()=>setTimeout(()=>refresh(),400));
  const tip=el('p','sub desk-tip');tip.append('Hold ',el('kbd','','⌥ Option'),' while moving the pointer to cross onto the Edge on purpose.');tip.title=DOCK_LOCK_OPTION;
  dock.append(cardHead('Dock',dockBadge),line('Keep the Dock off the Edge',lockBox,'Stops the Dock jumping onto the Edge when the pointer brushes its edge.'),
    dockStatus,dockLayout,dockPermission,tip,limits);
  const pane=name=>()=>invoke('open_system_pane',{pane:name}).catch(e=>notice(String(e)));
  let dockView=null;
  const drawDock=d=>{
    const v=dockLockView(d.dockLock,general().dockLock);dockView=v;
    dock.dataset.state=v.state;
    paintBadge(dockBadge,v.badge,v.tone);dockStatus.textContent=v.status;
    const parts=[];
    if(v.layout)parts.push(el('p','sub',v.layout));
    if(v.autohide)parts.push(el('p','sub',v.autohide));
    if(v.stale)parts.push(el('p','sub',v.stale));
    if(v.fixes.length)parts.push(row(...v.fixes.map(f=>button(f==='displays'?'Open Displays':'Open Desktop & Dock',pane(f),'primary'))));
    dockLayout.replaceChildren(...parts);
    dockPermission.replaceChildren(permissionRow(v.permission,'Lets Campo-Deck hold the pointer back from the Edge’s edge.','dockControl',accessValue(signals.access||{},'dockControl')));
    dockWhy.textContent=permissionText(v.permission);
    const items=dockLockLimits(v.permission);
    if(limitList.childElementCount!==items.length||limitList.firstChild?.textContent!==items[0])limitList.replaceChildren(...items.map(t=>el('li','',t)));
  };

  preview.append(cardHead('Window preview',el('span')),el('p','sub','A floating 32:9 window on '+thisComputerLower+'. It works whether the Edge is on or off, so you can try pages without the display.'),previewButton());

  const pages=el('section','panel desk-card');
  pages.append(cardHead('Pages',el('span')),line('Pause pages that aren’t showing',preference('pauseHidden','checkbox'),'They stop drawing until you swipe to them. Readings and history carry on.'),
    el('p','sub','Each page can differ: Edge → Page options → When not showing…'));

  // The map: every display where the system places it. The one Dashledge shows on is dark;
  // clicking another moves Dashledge there.
  const output=async on=>{try{await invoke('set_edge_output',{enabled:on});refresh()}catch(e){notice(String(e))}};
  // Off the Mac the Edge window fills its display above every window, so Dashledge never
  // takes the main display, where the taskbar or panel is, or a computer's only one
  // (touch::pick_edge). The map and the picker still show them, greyed out.
  const covers=(x,d)=>!onMac&&(x.main||d.displays.length<2);
  const choose=async(id,d)=>{try{await updateGeneral({display:id});if(d.enabled)await invoke('move_to_display')}catch(e){notice(String(e))}refresh()};
  const drawMap=d=>{
    const shown=(d.displays||[]).filter(x=>Number.isFinite(x.x)&&Number.isFinite(x.y)&&x.width>0&&x.height>0);
    if(!shown.length){map.hidden=true;hero.classList.add('no-map');return}
    map.hidden=false;hero.classList.remove('no-map');
    const minX=Math.min(...shown.map(x=>x.x)),minY=Math.min(...shown.map(x=>x.y));
    const w=Math.max(...shown.map(x=>x.x+x.width))-minX,h=Math.max(...shown.map(x=>x.y+x.height))-minY;
    const box=el('div','desk-arrangement');box.style.aspectRatio=w+' / '+h;
    const pct=(v,of)=>(v/of*100)+'%';
    const at=d.edgeAt||null,isEdge=x=>at?x.x===at[0]&&x.y===at[1]:false;
    const v=dockView;
    for(const x of shown){
      const edge=isEdge(x),off=covers(x,d),b=button('',()=>{if(!edge&&!off)choose(x.id,d)},'desk-display'+(edge?' edge':'')+(x.main?' main':''));
      if(off)b.disabled=true;
      Object.assign(b.style,{left:pct(x.x-minX,w),top:pct(x.y-minY,h),width:pct(x.width,w),height:pct(x.height,h)});
      const name=el('span','desk-display-name',edge&&d.enabled?'Campo-Deck':x.name),meta=el('small','',x.width+' × '+x.height+(x.main?' · main':''));
      b.append(name,meta);b.dataset.display=x.id;
      b.setAttribute('aria-label',x.name+(x.main?', main display':'')+(edge?', Campo-Deck shows here':off?', Campo-Deck doesn’t fill it':', show Campo-Deck here'));
      if(edge)b.setAttribute('aria-current','true');
      // The Dock on the main display, and the line Dashledge holds the pointer back from.
      if(x.main&&v)b.append(el('i','desk-dock '+v.side));
      if(edge&&v?.state==='active')b.classList.add('held');
      box.append(b);
    }
    const caption=el('p','sub desk-map-caption','Your displays, as '+systemName+' arranges them. '+(shown.some(x=>!covers(x,d))?'Click one to show Campo-Deck there.':'Connect the Edge to show Campo-Deck on it.'));
    const held=v?.state==='active'&&shown.some(isEdge),mainName=shown.find(x=>x.main)?.name||'your main display';
    const legend=el('p','sub desk-map-legend',held?'The dashed line is where Campo-Deck holds the pointer back, so the Dock stays on '+mainName+'.':'');
    map.replaceChildren(caption,box,legend);
    outlinePins(box,shown);
  };
  const p=general(),orient=el('div','segments');
  for(const [name,v] of [['Horizontal',false],['Vertical',true]]){
    const b=button(name,()=>{updateGeneral({vertical:v}).catch(e=>notice(String(e)));render()},p.vertical===v?'selected':'');
    b.setAttribute('aria-pressed',String(p.vertical===v));orient.append(b);
  }
  let signature='';
  const draw=d=>{
    if(!hero.isConnected)return;
    const prefs=general();
    const [text,tone]=touchState(d,prefs);paintBadge(touchBadge,text,tone==='muted'?'':tone);
    status.textContent=d.touch?.state==='failed'&&d.enabled&&prefs.directTouch?d.touch.detail||text:text;
    // Retry only when touch is stuck; while it works, there is nothing to retry.
    retry.hidden=!['failed','needsPermission','starting'].includes(d.touch?.state)||!d.enabled||!prefs.directTouch;
    stuck.hidden=retry.hidden;
    tryTouch.disabled=!d.enabled||!d.connected||(!prefs.directTouch&&system!=='windows');
    tryTouch.title=tryTouch.disabled?(system==='windows'?'Turn on Show on the Edge first.':'Turn on Show on the Edge and direct touch first.'):'';
    paintDevice(d);
    drawTouchPick(d);
    if(onMac){
      drawDock(d);
      permission.replaceChildren(permissionRow('Input Monitoring','How macOS lets Campo-Deck read the touch panel.','inputMonitoring',accessValue(signals.access||{},'inputMonitoring')));
    }else if(system==='linux')drawLinuxAccess(d,prefs);
    else if(system==='windows')drawWindowsMapping(d);
    const next=JSON.stringify([d.displays,d.edgeAt,d.enabled,d.connected,d.size,prefs.display,dockView?.state,dockView?.side,desktopPins.pins,desktopPins.spaces?.active]);
    if(next===signature)return;
    signature=next;
    drawMap(d);
    const toggle=button('',()=>output(!d.enabled),'desk-switch'+(d.enabled?' on':''));
    toggle.setAttribute('role','switch');toggle.setAttribute('aria-checked',String(d.enabled));toggle.setAttribute('aria-label','Show on the Edge');
    const title=!d.enabled?'Edge off':d.connected?'On the Edge':'Waiting for the Edge';
    const where=el('p','desk-where',!d.enabled?'Campo-Deck isn’t using the Edge. The display and its touch are free for '+systemName+'. Settings and the window preview keep working.'
      :d.connected?'Campo-Deck fills the Edge'+(d.size?' at '+d.size:'')+'.':'Waiting for the display. Connect it, or choose another below.');
    where.setAttribute('role','status');
    const head=el('div','desk-title');const words=el('div');words.append(el('h2','',title),where);head.append(words,toggle);
    const options=[['','Automatic · XENEON EDGE'],...d.displays.map(x=>[x.id,x.name+' · '+x.width+' × '+x.height+(covers(x,d)?' · '+(x.main?'main display':'only display'):'')])];
    const selected=general().display;
    if(selected&&!options.some(([id])=>id===selected))options.push([selected,'Disconnected display']);
    // Choosing another display while Dashledge is on it moves there.
    const target=select(options,selected,v=>choose(v,d));target.id='output-screen';
    for(const option of target.options){const x=d.displays.find(m=>m.id===option.value);if(x&&covers(x,d)&&option.value!==selected)option.disabled=true}
    const chosen=d.displays.find(m=>m.id===selected);
    if(d.enabled&&chosen&&covers(chosen,d))where.textContent='Campo-Deck doesn’t fill '+(chosen.main?'your main display':'your only display')+', so you can always get back to '+systemName+'. Choose the Edge, or Automatic.';
    state.replaceChildren(head,line('Display',target),line('Orientation',orient),el('small','sub','Rotated the Edge? Also set its rotation in '+(onMac?'macOS Displays settings':system==='windows'?'Windows display settings':systemName+'’s display settings')+'.'));
  };
  const refresh=()=>Promise.all([invoke('display_info'),(onMac?invoke('mac_access').catch(()=>signals.access):null),reloadPins().catch(()=>desktopPins)])
    .then(([d,access])=>{signals.display=d;signals.access=access;draw(d)}).catch(e=>{status.textContent=String(e)});
  // The Dock card is the macOS Dock's; other systems have none to hold back.
  const cards=el('div','desk-cards');cards.append(touch,...(onMac?[dock]:[]),pages,preview);
  main.append(hero,cards);
  if(signals.display)draw(signals.display);
  refresh();
  const poll=setInterval(()=>{if(!hero.isConnected){clearInterval(poll);return}refresh()},3000);
  cleanupTab=()=>clearInterval(poll);
}
// The theme cards: each draws a small page in its theme. Choosing one also takes its text
// and highlight colors, which the panels below can then change.
function themeCards(current){
  const list=el('div','theme-cards');
  list.setAttribute('role','radiogroup');list.setAttribute('aria-label','Theme');
  for(const theme of THEMES){
    const b=button('',()=>{updateGeneral({theme:theme.id,primary:theme.primary,accent:theme.accent}).catch(e=>notice(String(e)));render()},'theme-card');
    b.setAttribute('role','radio');b.setAttribute('aria-checked',String(theme.id===current));b.dataset.theme=theme.id;
    for(const [name,value] of [['bg',theme.background],['surface',theme.surface],['line',theme.line],['track',theme.track],['text',theme.primary],['accent',theme.accent],['radius',Math.round(theme.radius/2.5)+'px'],['font',theme.font]])
      b.style.setProperty('--card-'+name,value);
    const sample=el('span','theme-sample');sample.setAttribute('aria-hidden','true');
    for(const [number,fill] of [['42',42],['7',70]]){
      const tile=el('span','theme-tile'),bar=el('span','theme-bar'),lit=el('i');lit.style.width=fill+'%';bar.append(lit);
      tile.append(el('b','',number),bar);sample.append(tile);
    }
    b.append(sample,el('span','theme-name',theme.name));list.append(b);
  }
  return list;
}
function clockField(label,key,p,set){
  const time=el('input');time.type='time';time.required=true;time.value=p[key];
  // It changes with each digit, and saving redraws it: save once it's left.
  const keep=()=>{const v=time.value.slice(0,5);if(v&&v!==p[key])set({[key]:v})};
  time.onblur=keep;time.onkeydown=e=>{if(e.key==='Enter')keep()};return field(label,time);
}
// The Edge's own brightness and white by the clock (edge_power.rs), whatever the theme does.
function edgeLightPanel(p){
  const set=patch=>{updateGeneral(patch).catch(e=>notice(String(e)));render()};
  const box=panel('Edge light'),modes=el('div','segments'),on=!!p.dimEvenings;
  modes.setAttribute('role','radiogroup');modes.setAttribute('aria-label','Edge light');
  for(const [value,label] of [[false,'The same all day'],[true,'Change in the evening']]){
    const b=button(label,()=>set({dimEvenings:value}),on===value?'selected':'');
    b.setAttribute('role','radio');b.setAttribute('aria-checked',String(on===value));modes.append(b);
  }
  const slider=(label,key,min,max,step,show)=>{
    const range=el('input'),value=el('output','',show(p[key])),line=el('div','light-level');
    range.type='range';range.min=min;range.max=max;range.step=step;range.value=p[key];range.setAttribute('aria-valuetext',show(p[key]));
    range.oninput=()=>{value.textContent=show(Number(range.value));range.setAttribute('aria-valuetext',value.textContent)};
    range.onchange=()=>set({[key]:Number(range.value)});
    line.append(range,value);return field(label,line);
  };
  const level=key=>slider('Brightness',key,0,100,5,v=>v+' %');
  const white=key=>slider('Color temperature',key,2700,6500,100,v=>v===6500?'Neutral':v+' K');
  box.append(modes);
  if(on)for(const [time,from,brightness,kelvin] of [['Evening from','dimFrom','dimLevel','dimKelvin'],['Day from','dimTo','dayLevel','dayKelvin']]){
    const row=el('div','night-row light-row');row.append(clockField(time,from,p,set),level(brightness),white(kelvin));box.append(row);
  }else{const row=el('div','night-row light-row');row.append(white('dayKelvin'));box.append(row)}
  box.append(el('p','sub',on
    ?'Each change takes half an hour. If you move Edge Brightness in the menu bar, that stays until the next change.'
    :'Set the brightness with Edge Brightness in the menu bar. A lower color temperature is warmer, with less blue.'));
  box.classList.add('theme-panel');return box;
}
// Night: another theme while the system is dark, or between two times.
function nightPanel(p){
  const set=patch=>{updateGeneral(patch).catch(e=>notice(String(e)));render()};
  const modes=el('div','segments'),box=panel('Night'),row=el('div','night-row');
  modes.setAttribute('role','radiogroup');modes.setAttribute('aria-label','Night theme');
  for(const [id,label] of [['off','Off'],['system','Follow '+(onMac?'macOS':'the system')],['schedule','On a schedule']]){
    const b=button(label,()=>set({nightMode:id}),p.nightMode===id?'selected':'');
    b.setAttribute('role','radio');b.setAttribute('aria-checked',String(p.nightMode===id));modes.append(b);
  }
  row.append(modes);
  if(p.nightMode!=='off'){
    row.append(field('Theme at night',select(THEMES.map(t=>[t.id,t.name]),themeOf(p.nightTheme).id,id=>set({nightTheme:id}))));
    if(p.nightMode==='schedule')row.append(clockField('From','nightFrom',p,set),clockField('Until','nightTo',p,set));
  }
  const why={off:'The Edge keeps one theme day and night.',
    system:'While '+(onMac?'macOS':'the system')+' is in Dark Mode, the Edge shows the night theme.',
    schedule:'Between these times, the Edge shows the night theme.'}[p.nightMode];
  box.append(row,el('p','sub',why+(p.nightMode==='off'?'':' Now: '+themeOf(nightNow(p)?p.nightTheme:p.theme).name+'.')));
  box.classList.add('theme-panel');return box;
}
// Appearance: the theme, text and highlight every placement follows unless it has its
// own, and the placements that do.
function appearanceTab(){
  main.append(macHeading('Appearance'));
  const p=general(),theme=themeOf(p.theme);
  const swatches=(title,key,choices)=>{
    const list=el('div','swatches '+(key==='accent'?'highlight':'text'));
    list.setAttribute('role','radiogroup');list.setAttribute('aria-label',title+' color');
    const current=String(p[key]||'').toLowerCase(),all=[['Theme',theme[key]],...choices];
    const write=value=>updateGeneral({[key]:value}).catch(e=>notice(String(e)));
    for(const [choice,value] of all){
      const b=button('',()=>{write(value);render()},'swatch-choice');
      b.setAttribute('role','radio');b.style.setProperty('--swatch',value);
      b.setAttribute('aria-label',choice+' '+value);b.title=b.getAttribute('aria-label');
      b.setAttribute('aria-checked',String(current===value.toLowerCase()));
      if(key==='primary')b.append(el('span','aa','Aa'),el('span','',choice));
      else if(choice==='Theme')b.append(el('span','auto','AUTO'));
      list.append(b);
    }
    const own=el('label','swatch-choice custom'),picker=el('input'),mine=!all.some(([,c])=>c.toLowerCase()===current);
    picker.type='color';picker.value=current||theme[key];picker.setAttribute('aria-label','Custom '+title.toLowerCase()+' color');
    picker.oninput=picker.onchange=()=>{if(HEX.test(picker.value)){write(picker.value.toLowerCase());own.classList.add('checked');own.style.setProperty('--swatch',picker.value)}};
    own.classList.toggle('checked',mine);if(mine)own.style.setProperty('--swatch',current);
    own.append(picker,el('span','',key==='accent'?'+':'Custom'));list.append(own);
    return list;
  };
  const scope=()=>el('span','scope-tag','Every placement without its own');
  const themes=panel('Theme',themeCards(theme.id));themes.querySelector('h2').append(scope());themes.classList.add('theme-panel');
  const highlight=panel('Highlight',swatches('Highlight','accent',HIGHLIGHTS));highlight.querySelector('h2').append(scope());
  const text=panel('Text',swatches('Text','primary',TEXTS));text.querySelector('h2').append(scope());
  // Placements with their own colors: Edit opens the placement, Reset follows the app again.
  const own=config.pages.flatMap(pg=>pg.slots.flatMap((slot,i)=>placementOverride(slot.colors)?[{pg,slot,i}]:[]));
  const overrides=panel('Placements with their own look');
  if(own.length)overrides.querySelector('h2').append(el('span','scope-tag',String(own.length)));
  else overrides.append(el('p','empty-info','None. Every placement follows this theme. Give one its own in Pages & layouts.'));
  for(const {pg,slot,i} of own){
    const line=el('div','service-row'),info=el('div','service-identity'),actions=el('div','service-actions');
    const names={theme:'Theme',accent:'Highlight',primary:'Text'};
    info.append(el('strong','',pg.name+' · Section '+(i+1)+' · '+kindTitle(slot.kind)),
      el('small','sub',Object.entries(placementOverride(slot.colors)).map(([k,v])=>names[k]+' '+(k==='theme'?themeOf(v).name:v)).join(' · ')));
    const edit=button('Edit',()=>followTarget({tab:'Layouts',page:pg.id,index:i}));
    const reset=button('Reset',()=>change(()=>{const s=config.pages.find(x=>x.id===pg.id)?.slots.find(x=>x.id===slot.id);if(s)delete s.colors}),'quiet');
    edit.setAttribute('aria-label','Edit '+pg.name+' section '+(i+1));reset.setAttribute('aria-label','Reset colors of '+pg.name+' section '+(i+1));
    actions.append(edit,reset);line.append(tag(slot.kind),info,actions);overrides.append(line);
  }
  const grid=el('div','general-grid'),left=el('div','general-column'),right=el('div','general-column');
  left.append(highlight,text);right.append(overrides);grid.append(left,right);main.append(themes,nightPanel(p),...(onMac?[edgeLightPanel(p)]:[]),grid);
}
// Updates & about: Dashledge's own updates and the Marketplace widgets', side by side,
// the updates waiting for you, and the credits.
function updatesTab(){
  main.append(heading('Updates & about'));
  loadCatalogQuietly();
  const app=panel('Campo-Deck'),widgets=panel('Widgets from the Plugin Directory'),about=el('div','general-column about-column');
  // The status line and bar follow update_status: quickly while a check or download runs
  // (including the automatic one), slowly otherwise.
  const updateText=el('small','update-status sub');updateText.setAttribute('role','status');
  const bar=el('progress','update-progress');bar.max=1;bar.setAttribute('aria-label','Update progress');
  let timer=0;
  const show=status=>{
    updateState=status;const view=updateView(status);
    updateText.textContent=view.text;updateText.className='update-status sub '+view.tone;
    bar.hidden=!view.busy;
    if(view.bar==='indeterminate')bar.removeAttribute('value');else if(view.busy)bar.value=view.bar;
    check.disabled=view.busy;check.textContent=status?.state==='checking'?'Checking…':view.busy?'Updating…':'Check for updates';
  };
  const poll=()=>{
    clearTimeout(timer);
    invoke('update_status').then(status=>{if(!updateRunning||updateBusy(status))show(status)}).catch(()=>{})
      .finally(()=>{if(updateText.isConnected)timer=setTimeout(poll,updateRunning||updateBusy(updateState)?250:4000)});
  };
  const check=button('Check for updates',async()=>{
    updateRunning=true;show({state:'checking',message:'Checking for updates…'});poll();
    try{await invoke('check_and_install')}catch(e){notice(String(e))}
    updateRunning=false;poll();
  });
  show(updateState);poll();
  const version=el('div','update-version');version.append(el('strong','',appVersion?'Version '+appVersion:'Campo-Deck'),updateText,bar);
  // updater.rs `update_method`: most copies install an update in place; a .deb or .rpm asks
  // for the password; a copy run from a folder downloads it from its release page.
  const updateCopy={
    replace:['Install Campo-Deck updates automatically','Checks at launch and daily. Campo-Deck reopens after installing an update.'],
    package:['Install Campo-Deck updates automatically','Checks at launch and daily. Installing asks for your password, then Campo-Deck reopens.'],
    page:['Check for Campo-Deck updates automatically','Checks at launch and daily. A new version downloads from its release page.'],
  };
  const updateAuto=settingRow(updateCopy.replace[0],preference('autoUpdates','checkbox')),updateSub=el('small','sub',updateCopy.replace[1]);
  invoke('update_method').then(method=>{const [label,sub]=updateCopy[method]||updateCopy.page;updateAuto.querySelector('label').textContent=label;updateSub.textContent=sub}).catch(()=>{});
  // tray.rs: the same choice as the tray menu's login item, which follows this switch.
  const login=el('input');login.type='checkbox';login.id='pref-openAtLogin';login.disabled=true;
  invoke('open_at_login').then(on=>{login.checked=on;login.disabled=false}).catch(e=>notice(String(e)));
  login.onchange=()=>invoke('set_open_at_login',{on:login.checked}).then(on=>{login.checked=on})
    .catch(e=>{login.checked=!login.checked;notice(String(e))});
  const loginLabel=onMac?'Open at Login':system==='windows'?'Start with Windows':'Start at Login';
  const icon=onMac?'in the menu bar':system==='windows'?'beside the clock':'in the system tray';
  app.append(el('div','setting-row update-row'),updateAuto,updateSub,
    settingRow(loginLabel,login),el('small','sub','Campo-Deck opens when you sign in and waits for the Edge, with its icon '+icon+'. Open Campo-Deck again at any time to bring back Settings.'));
  app.querySelector('.update-row').append(version,check);
  const widgetAuto=el('input');widgetAuto.type='checkbox';widgetAuto.id='pref-marketAutoUpdate';widgetAuto.disabled=true;
  invoke('marketplace_auto_update').then(on=>{widgetAuto.checked=on;widgetAuto.disabled=false}).catch(e=>notice(String(e)));
  widgetAuto.onchange=()=>invoke('marketplace_set_auto_update',{on:widgetAuto.checked})
    .then(()=>notice(widgetAuto.checked?'Widget updates that ask for nothing new install on their own.':'Every widget update waits for you in the Plugin Directory.'))
    .catch(e=>{widgetAuto.checked=!widgetAuto.checked;notice(String(e))});
  widgets.append(settingRow('Update widgets automatically',widgetAuto),
    el('small','sub','Only updates that ask for nothing new. Updates that ask for more access wait for you.'));
  const waiting=marketState.view?.plugins.filter(p=>p.update)||[];
  if(!marketState.view)widgets.append(el('p','empty-info',marketState.unreachable?'Couldn’t reach the Plugin Directory.':'Checking the Plugin Directory…'));
  else if(!waiting.length)widgets.append(el('p','empty-info','Every widget from the Plugin Directory is up to date.'));
  for(const plugin of waiting){
    const line=el('div','service-row'),info=el('div','service-identity');
    info.append(el('strong','',(plugin.title||plugin.id)+' '+plugin.update),
      el('small','sub',plugin.updateAdds?.length?'Asks for more access. Review it before it installs.':'Asks for nothing new.'));
    const review=button('Review',()=>{marketState.detail=plugin.id;go('Marketplace')},plugin.updateAdds?.length?'primary':'');
    review.setAttribute('aria-label','Review '+(plugin.title||plugin.id)+' '+plugin.update);
    line.append(tag(plugin.id),info,review);widgets.append(line);
  }
  about.append(document.querySelector('#about-page').content.cloneNode(true));
  // settings.html says Mac; other systems name themselves.
  if(!onMac)about.querySelector('[data-about-system]').textContent=system==='windows'?'Windows':system==='linux'?'Linux':'your computer';
  for(const link of about.querySelectorAll('a[href]')){
    link.addEventListener('click',event=>{
      event.preventDefault();
      invoke('open_project_link',{url:link.href}).catch(error=>notice(String(error)));
    });
  }
  const grid=el('div','general-grid'),left=el('div','general-column');
  left.append(app,widgets);grid.append(left,about);main.append(grid);
}
// Studio: for people building widget packages. Start from the example, work on a folder
// that reloads as you save, install a package file, and publish from the widget's page.
function studioTab(){
  const {upload,sample,unpacked,install}=authorTools();
  main.append(heading('Studio'),upload);
  main.append(el('p','detail-description','Build your own widget package. The example’s README walks you through it.'));
  const start=panel('Start from the example',el('p','sub','A working package with a view, settings and a connection, as a ZIP you can unpack and edit.'),row(sample));
  const folder=panel('Work on a folder',el('p','sub','Load a package folder in place. Its view and connector reload when you save; reload after editing widget.json.'),row(unpacked));
  // Rust's list, so a folder it refused still has a row that says why.
  const folders=el('div','unpacked-folders');folder.append(folders);
  invoke('list_unpacked_packages').then(list=>{
    for(const f of list){
      const name=f.title||f.id||'Unreadable folder',line=el('div','service-row'),info=el('div','service-identity'),actions=el('div','service-actions');
      info.append(el('strong','',name),el('code','endpoint',f.path));
      if(f.error){
        const why=el('small','unpacked-refused','Not loaded: '+f.error+(f.installed?' The installed version runs instead.':''));
        why.setAttribute('role','status');info.append(why);
      }
      const loaded=!f.error&&config.plugins.some(p=>p.id===f.id);
      if(loaded){const open=button('Widget page',()=>widgetSettings(f.id));open.setAttribute('aria-label',name+' widget page');actions.append(open)}
      const remove=button('Remove',()=>removeUnpackedFolder(f.path,f.id),'quiet');remove.setAttribute('aria-label','Remove '+name+' from Studio');
      actions.append(remove);
      line.append(f.id?tag(f.id):el('span','kind-icon'),info,actions);folders.append(line);
    }
  }).catch(e=>folders.append(el('p','form-error',e.message||String(e))));
  const file=panel('Install a package file',el('p','sub','A ZIP from an author or from the dashledge-package tool. It shows as Unverified until it comes from the Plugin Directory.'),row(install));
  const publish=panel('Publish',el('p','sub','Open an unpacked widget’s page and choose Submit to Plugin Directory. Campo-Deck packs it with the same rules as the registry’s checker and tells you what to do next.'));
  const speak=panel('Speaking aloud');
  const code=el('pre','voice-code');
  code.textContent='// widget.json\n"permissions": ["speech"]\n\n// view\nconst result = await Dashledge.speech.say(\'Your export is ready\');\n// {spoken: true}, or {spoken: false, reason}:\n//   unavailable  natural voices aren’t installed\n//   muted        the user muted Campo-Deck’s voice\n//   quiet        it’s quiet hours\n//   busy         another line was said in the last second\nDashledge.speech.stop();';
  speak.append(el('p','','Any widget, bundled or installed, can speak by declaring the speech permission. It speaks in the voice and at the volume chosen in Voice. A widget never picks either, and must still show anything important on screen.'),code,
    el('small','sub','Details: docs/widget-packages.md (Speaking aloud) and the author guide in widgets/example/README.md.'));
  const grid=el('div','general-grid'),left=el('div','general-column'),right=el('div','general-column');
  left.append(start,folder,file);right.append(publish,speak);grid.append(left,right);main.append(grid);
}
// Voice: Dashledge's natural voice, used by spoken reminders and by any widget with
// the `speech` permission. Settings apply at once and are the same everywhere.
function voiceTab(){
  main.append(macHeading('Voice'));
  const intro=el('section','panel voice-intro');
  intro.append(el('h2','','Campo-Deck can talk'),
    el('p','','Campo-Deck can say your reminders out loud when they’re due, and read out what widgets want you to hear. It speaks with Kokoro, a free, natural-sounding voice that runs entirely on '+thisComputerLower+'. What it says is never sent anywhere.'),
    el('p','sub','Campo-Deck stays silent until you download the natural voices. Everything on this page applies to the whole app.'));
  const install=panel('Natural voices'),choose=panel('Voice and volume'),quiet=panel('Quiet hours');
  const how=panel('How it works'),who=panel('What can speak');
  let timer=0,data=null;
  const update=async patch=>{try{data.settings=await invoke('voice_update',{patch});draw()}catch(e){notice(String(e))}};
  const minutes=value=>{const [h,m]=String(value).split(':').map(Number);return h*60+m};
  const clock=total=>String(Math.floor(total/60)).padStart(2,'0')+':'+String(total%60).padStart(2,'0');
  const toggle=(id,on,write,disabled)=>{const c=el('input');c.type='checkbox';c.id=id;c.checked=on;c.disabled=!!disabled;c.onchange=()=>write(c.checked);return c};
  const bullets=items=>{const list=el('ul','voice-points');for(const item of items)list.append(el('li','',item));return list};
  function draw(){
    if(!install.isConnected){clearTimeout(timer);return}
    const {settings:v,voices,natural}=data,status=natural.status,ready=status.state==='ready';
    // Natural voices: download, progress, remove.
    const state=el('div','voice-natural'),text=el('div','voice-natural-text');
    // No speech runtime is published for this processor (an Intel Mac, a 32-bit system).
    if(!natural.available&&!ready){
      text.append(el('strong','','Not available'),el('small','sub','The speech engine isn’t made for '+thisComputerLower+'’s processor, so Campo-Deck can’t speak here.'));
      state.append(text);
      install.replaceChildren(el('h2','','Natural voices'),state);
      choose.hidden=quiet.hidden=true;
      return;
    }
    text.append(el('strong','',ready?'Installed':status.state==='downloading'?'Downloading…':status.state==='failed'?'Download failed':'Not installed'),
      el('small','sub',ready?'Eleven voices, US and UK, about '+Math.round(natural.sizeMb*1.5)+' MB on '+thisComputerLower+'.'
        :status.state==='downloading'?Math.round(status.progress*100)+'% of about '+natural.sizeMb+' MB'
        :status.state==='failed'?status.detail
        :'A free download of about '+natural.sizeMb+' MB from the open-source sherpa-onnx project.'));
    state.append(text);
    if(status.state==='downloading'){const bar=el('progress');bar.max=1;bar.value=status.progress;state.append(bar)}
    else if(ready)state.append(button('Remove',async()=>{try{await invoke('voice_remove');await load()}catch(e){notice(String(e))}}));
    else state.append(button(status.state==='failed'?'Try again':'Download',()=>{invoke('voice_install').then(load).catch(e=>{notice(String(e));load()});setTimeout(load,300)},'primary'));
    install.replaceChildren(el('h2','','Natural voices'),state,
      el('small','sub','Kokoro-82M and the sherpa-onnx speech engine are open source (Apache 2.0). Campo-Deck downloads them from the project’s official GitHub releases and checks every file before using it. Remove deletes them all.'));
    // Voice, volume, mute.
    const options=voices.map(x=>[x.id,x.name+' · '+(x.accent==='UK'?'British':'American')]);
    const pick=select([['','Bella · American (default)'],...options.filter(([id])=>id!=='kokoro:Bella')],v.voice==='kokoro:Bella'?'':v.voice,value=>update({voice:value}));
    pick.id='voice-choice';pick.disabled=!ready;
    const volume=el('input');volume.type='range';volume.min=10;volume.max=100;volume.step=5;volume.id='voice-volume';volume.disabled=!ready;
    volume.value=Math.round(v.volume*100);volume.onchange=()=>update({volume:volume.valueAsNumber/100});
    const hear=button('Hear it',()=>invoke('voice_test',{patch:null}).catch(e=>notice(String(e))));hear.disabled=!ready;
    choose.replaceChildren(el('h2','','Voice and volume'),settingRow('Voice',pick),settingRow('Volume',volume,hear),
      settingRow('Mute Campo-Deck’s voice',toggle('voice-muted',v.muted,on=>update({muted:on}))),
      el('small','sub',ready?'Hear it says: “'+data.sample+'” Volume and mute change only Campo-Deck, never '+(onMac?'your Mac’s':'the system')+' volume.':'Download the natural voices to choose one.'));
    // Quiet hours.
    const from=el('input'),until=el('input');
    for(const [input,key] of [[from,'quietStart'],[until,'quietEnd']]){
      input.type='time';input.step=900;input.value=clock(v[key]);input.disabled=!v.quiet;
      // A time field changes with each digit, and saving redraws it: save once it's left.
      const keep=()=>{if(input.value&&minutes(input.value)!==v[key])update({[key]:minutes(input.value)})};
      input.onblur=keep;input.onkeydown=e=>{if(e.key==='Enter')keep()};
    }
    const times=el('div','voice-quiet');times.append(from,el('span','','to'),until);
    quiet.replaceChildren(el('h2','','Quiet hours'),settingRow('Keep quiet overnight',toggle('voice-quiet',v.quiet,on=>update({quiet:on})),times),
      el('small','sub','Reminders that come due in quiet hours wait, then are said together when they end. Widgets can’t speak during quiet hours.'));
    if(status.state==='downloading')timer=setTimeout(load,1000);
  }
  how.append(bullets([
    'Each line is made on '+thisComputerLower+' in about a second by the speech engine, which then closes. Nothing stays in memory between lines.',
    'Longer lines start with their first sentence while the rest is made. Reminders are prepared a minute or two early, so they play right on time.',
    'Numbers, times, money and symbols are read as words (“9:30 AM” is “nine thirty a m”). Names and words the voice doesn’t know get a pronunciation worked out from their spelling, so nothing is skipped.',
    'Audio is a few working files that are overwritten each time and cleared when Campo-Deck starts. No recordings are kept.',
  ]));
  who.append(bullets([
    'Spoken reminders: turn them on with the line under the Reminders widget’s ring, and choose whether it also warns you a few minutes early.',
    'Widgets with the Speak aloud permission: the install sheet says when a widget asks for it. They can speak only while they’re on screen, at most one line a second, and never while muted or in quiet hours.',
  ]));
  const grid=el('div','general-grid'),left=el('div','general-column'),right=el('div','general-column');
  left.append(install,choose,quiet);right.append(how,who,el('p','sub','Building a widget that speaks? Studio shows how.'));grid.append(left,right);
  main.append(intro,grid);
  const load=async()=>{clearTimeout(timer);try{data=await invoke('voice_settings');draw()}catch(e){install.replaceChildren(el('h2','','Natural voices'),el('small','sub',String(e)))}};
  load();
  cleanupTab=()=>clearTimeout(timer);
}
let cleanupTab;
// The sidebar. Overview carries a count of what needs you; answers that arrive later
// (Mac access, the display, the Marketplace catalog) repaint only this.
// The top bar: four tabs for the Edge and what feeds it, then what needs you and the app menu.
// Every route key stays reachable: This Mac's tabs switch inside it, and
// Overview, Updates & about and Studio sit behind the needs pill and the version menu.
const topTabs=[['Layouts','Edge',['Layouts']],['Desktop','Desktop',['Desktop']],['Widget Studio','Widgets',['Widget Studio','Marketplace']],['Connections','Connections',['Connections']],['Display',thisComputer,macTabs.map(([key])=>key)]];
function paintNav(){
  const nav=document.querySelector('#nav');nav.replaceChildren();
  nav.setAttribute('role','group');
  for(const [key,label,covers] of topTabs){
    const here=covers.includes(tab),b=button(label,()=>go(key),here?'active':'');
    if(here)b.setAttribute('aria-current','page');
    nav.append(b);
  }
  const end=document.querySelector('#topbar-end');end.replaceChildren();
  const needs=needsList().length;
  const pill=button('',()=>go('Overview'),'needs-pill'+(tab==='Overview'?' active':'')+(needs?' has-needs':''));
  if(needs)pill.append(el('span','needs-count',String(needs)),el('span','needs-label',needs===1?'needs you':'need you'));
  else pill.append(el('span','needs-dot'),el('span','','Overview'));
  pill.setAttribute('aria-label',needs?'Overview, '+needs+(needs===1?' item needs':' items need')+' you':'Overview');
  if(tab==='Overview')pill.setAttribute('aria-current','page');
  const menu=el('details','app-menu');menu.dataset.menu='';
  const summary=el('summary','app-menu-toggle');summary.append(el('span','',appVersion?'Version '+appVersion:'Campo-Deck'),icon('chevron'));
  summary.id='app-version';summary.setAttribute('aria-label','Campo-Deck menu');
  const items=el('div','app-menu-items');
  for(const [key,label,symbol] of [['Updates','Updates & about','info'],['Studio','Studio','studioFile']]){
    const b=decorated(label,()=>go(key),symbol,tab===key?'active':'');if(tab===key)b.setAttribute('aria-current','page');items.append(b);
  }
  menu.append(summary,items);
  if(['Updates','Studio'].includes(tab))summary.classList.add('active');
  end.append(pill,menu);
}
let shownScreen=null;
function render(){
  cleanupTab?.();cleanupTab=null;
  paintNav();
  const place=main.scrollTop;
  // Moving an iframe reloads it, so the live stage stays put while Pages & layouts redraws.
  const keep=tab==='Layouts'&&stage?.panel.isConnected?stage.panel:null;
  for(const node of [...main.childNodes])if(node!==keep)node.remove();

  if(tab==='Layouts'){const h=heading('Pages & layouts');h.classList.add('quiet-heading');if(keep)main.insertBefore(h,keep);else main.append(h);layouts()}else discardDraft();
  if(tab==='Widget Studio'){if(detail&&installed(config,detail))widgetDetail(detail);else plugins()}
  if(tab==='Studio')studioTab();
  if(tab==='Overview')overviewTab();
  if(tab==='Display')displayTab();
  if(tab==='Desktop')desktopTab();
  if(tab==='Appearance')appearanceTab();
  if(tab==='Updates')updatesTab();
  if(tab==='Marketplace')renderMarketplace({main,invoke,el,button,row,heading:(text,actions)=>text==='Marketplace'?widgetsHeading('Marketplace',actions):heading(text,actions),notice,installSheet,removePackage:(id,title,done)=>removePackage({kind:id,title,package:true},done),syncLayout,rerender:()=>{if(tab==='Marketplace')render()},localState:stateOf,openWidget:widgetSettings,openTab:go,handoff:id=>waitingHandoff(config,id)},marketState);
  if(tab==='Connections')connectionsTab();
  if(tab==='Voice')voiceTab();
  // A new screen starts at the top; a refresh of the same screen keeps its place.
  const screen=[tab,detail,tab==='Marketplace'?marketState.detail:null].join('|');
  if(screen!==shownScreen){shownScreen=screen;main.scrollTop=0}
  // Emptying the screen above, or measuring it half built, can lose the place.
  else main.scrollTop=place;
}
// The Edge saved the layout. A redraw waits for an open dialog to close, so nothing typed is lost.
let redrawLater=false;
function syncEditor(){
  config=state();undo=[];
  redrawLater=!!document.querySelector('dialog[open]');
  if(!redrawLater)render();
}
document.addEventListener('close',()=>{if(redrawLater&&!document.querySelector('dialog[open]')){redrawLater=false;render()}},true);
window.addEventListener('storage',e=>{if(e.key==='edge-workbench.layout.v1')syncEditor()});
window.addEventListener('pagehide',clearPreview);
dismissMenus(document);
// A tile on the Edge asked for the screen that fixes it (see settings-route.js).
function followRoute(){
  const route=takeSettingsRoute();if(!route)return false;
  config=state();
  return followTarget(settingsTarget(config,route));
}
// Go where settingsTarget points: the Edge's routes and Overview's fix buttons both land here.
function followTarget(target){
  if(!target)return false;
  if(target.tab==='Marketplace'){marketState.detail=target.widget||null;go('Marketplace')}
  else if(target.tab==='Layouts'){chosen=target.page;index=target.index;go('Layouts')}
  else if(target.widget){
    widgetSettings(target.widget);
    if(target.connect&&Object.hasOwn(sourceNames,widgetInfo(config,target.widget)?.feed))sourceForm(target.widget);
  }
  else go(target.tab);
  return true;
}
window.addEventListener('storage',e=>{if(e.key===ROUTE_KEY&&e.newValue)followRoute()});
if(!followRoute())render();
invoke('plugin:app|version').then(version=>{appVersion=version;paintNav()}).catch(()=>{});
loadGeneral().then(()=>{if(['Overview','Display','Desktop','Appearance','Updates','Layouts'].includes(tab))render()}).catch(e=>notice(String(e)));
refreshSignals().catch(()=>document.querySelector('#device-status').textContent='Status unavailable');
window.addEventListener('focus',()=>refreshSignals().catch(()=>{}));
loadCatalogQuietly();
completeHandoffs().catch(()=>{});

addBundledDmdPage().then(added=>{if(added)syncEditor()});

