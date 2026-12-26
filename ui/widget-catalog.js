import {titles, slot} from './model.js';

import {slackWidgets} from './slack-catalog.js';
import {onMac} from './platform.js';
import {helperFor} from './builtin-helpers.js';
export const categories = {
  'Music & media': ['spotify','applemusic','photos'],
  'Productivity': ['googledesk','shortcuts','notes','focus'],
  'Clocks': ['clock','world','rundmd'],
  'Finance': ['markets'],
  'Slack': Object.keys(slackWidgets),
  [onMac?'Mac system':'System']: ['cpu','gpu','memory','disk','network','power','interfaces','volumes','machine'],
  'Servers & storage': [],
  'AI & development': [],
};
// Built-in widgets that need the Mac itself: Apple Music, Spotify's now-playing tile,
// Photos, Mail & Calendar, Shortcuts, and the GPU and power readings. Other systems leave
// them out, as they leave out bundled packages whose manifest lists only macOS.
export const macOnly=new Set(['applemusic','spotify','photos','googledesk','shortcuts','gpu','power']);
// Built-in widgets this fork leaves out. Their code stays, so an update from the original
// merges cleanly: taking a kind off this list brings it back.
export const leftOut=new Set([...Object.keys(slackWidgets),'rundmd','markets','shortcuts','parallels']);
// Installed packages without a category in their manifest, and legacy JSON packages.
export const UNCATEGORIZED='Installed packages';
// Off the Mac, a package that files itself under "Mac system" joins the built-in System group.
const categoryOf=plugin=>{
  const name=typeof plugin.category==='string'&&plugin.category.trim()?plugin.category.trim():UNCATEGORIZED;
  return !onMac&&name==='Mac system'?'System':name;
};
// The catalog's groups: bundled categories in their order, then categories only
// installed packages use, then packages that name none. An installed package sits in
// the category its manifest declares, beside the bundled widgets that share it.
export function catalogGroups(config){
  const groups=new Map(Object.entries(categories).map(([name,kinds])=>[name,[...kinds]]));
  const extra=new Map();
  for(const plugin of config.plugins){
    const name=categoryOf(plugin);
    if(!groups.has(name)&&!extra.has(name))extra.set(name,[]);
    const list=groups.get(name)||extra.get(name);
    if(!list.includes(plugin.id))list.push(plugin.id);
  }
  const added=[...extra].filter(([name])=>name!==UNCATEGORIZED).sort(([a],[b])=>a.localeCompare(b));
  return [...groups,...added,[UNCATEGORIZED,extra.get(UNCATEGORIZED)||[]]]
    .map(([name,kinds])=>[name,kinds.filter(kind=>installed(config,kind))])
    .filter(([,kinds])=>kinds.length);
}
const descriptions = {
  markets:'Live US stock and ETF trades, watchlists and intraday charts via Alpaca IEX.',
  photos:'A moving gallery from your Mac Photos library and albums.',
  shortcuts:"Run your pinned Mac shortcuts from the touch display.",
  rundmd:'A pinball dot-matrix clock with animations from your Run-DMD card.',
  cpu:'Processor load and activity across individual cores.', gpu:'Graphics utilization and recent activity.',
  memory:'Memory allocation, available capacity and swap usage.', disk:'Capacity and free space on a selected volume.',
  network:'Live receive and transmit rates.', power:'Battery charge, power source and thermal state.',
  interfaces:'Network traffic by interface.', volumes:'Free space across mounted volumes.', machine:(onMac?'Mac':'Computer')+' hardware, operating system and uptime.',
  clock:'Local time and date.', world:'Local time alongside four world cities.', focus:'A countdown timer for focus sessions.',
  googledesk:'Your Mac agenda, meeting links, and Apple Mail or Spark Desktop.', notes:'A scratchpad shared across your pages.', applemusic:'Control Music on this Mac, browse playlists and visualize playback.', spotify:'Album artwork, touch playback controls and your upcoming Spotify queue.',
};
const versions = {};
// Add a bundled package to its catalog category with its description and version.
export function registerCatalog(info){
  const list=categories[info.category]??=[];
  if(!list.includes(info.id))list.push(info.id);
  if(info.description)descriptions[info.id]=info.description;
  versions[info.id]=info.version||'';
}
export function widgetInfo(config,kind){
  const custom=config.plugins.find(p=>p.id===kind);
  if(custom)return {...custom,kind,category:categoryOf(custom),icon:custom.iconData};
  const category=Object.keys(categories).find(k=>categories[k].includes(kind));
  if(!category)return null;
  return {kind,title:titles[kind],description:slackWidgets[kind]?.description||descriptions[kind],category,version:versions[kind],
    icon:slackWidgets[kind]?'widget-icons/slack.svg':Object.hasOwn(versions,kind)?'/widget-icon/'+kind:'widget-icons/'+kind+'.svg',feed:kind};
}
export function installed(config,kind){
  if(leftOut.has(kind)||(!onMac&&macOnly.has(kind)))return false;
  return Object.hasOwn(titles,kind)?kind!=='empty'&&!config.removedWidgets?.includes(kind):config.plugins.some(p=>p.id===kind);
}
export function connectionsFor(config,kind){
  const feed=widgetInfo(config,kind)?.feed;
  return config.sources.filter(s=>{
    if(s.kind!==feed)return false;
    if(feed!=='json')return true;
    if(s.owner)return s.owner===kind;
    return s.widgets?.includes(kind)||config.widgetDefaults?.[kind]===s.id||
      config.pages.some(p=>p.slots.some(slot=>slot.kind===kind&&slot.source===s.id));
  });
}
export function defaultSource(config,kind){
  const sources=connectionsFor(config,kind);
  return (sources.find(s=>s.id===config.widgetDefaults?.[kind])||sources[0])?.id||'';
}
export function useDefault(config,kind,source){
  const old=defaultSource(config,kind);
  (config.widgetDefaults??={})[kind]=source;
  for(const p of config.pages)for(const s of p.slots){
    if(s.kind===kind&&(!s.source||s.source===old))s.source=source;
  }
}
export function placements(config,kind){
  return config.pages.flatMap(page=>page.slots.flatMap((s,index)=>s.kind===kind?[{page,index}]:[]));
}
// Record an installed API version 2 package in the layout. Its files live on disk;
// the layout keeps what the catalog shows. Updating keeps existing placements.
export function packageEntry(info){
  const entry={apiVersion:2,id:info.id,title:info.title,tier:info.tier};
  for(const key of ['description','version','category','iconData'])if(info[key])entry[key]=info[key];
  if(info.sources?.max){
    entry.feed=info.id;
    entry.sources={min:info.sources.min,max:info.sources.max};
    for(const key of ['addressLabel','addressPlaceholder','credentialLabel','usernameLabel'])if(info.sources[key])entry.sources[key]=info.sources[key];
    // Connection types: what the connection form shows. Auth and Test stay in Rust.
    if(info.sources.types?.length)entry.sources.types=info.sources.types.map(type=>{
      const out={id:type.id,label:type.label};
      for(const key of ['addressLabel','addressPlaceholder','credentialLabel','usernameLabel'])if(type[key])out[key]=type[key];
      return out;
    });
  }
  // The connection form Rust resolved, so a package installed or reloaded since the
  // package list loaded still gets its instructions and fields.
  // A widget that finds its devices on the network: Connections lists what it found.
  if(info.discover?.bonjour)entry.discover={bonjour:info.discover.bonjour,port:info.discover.port,...(info.discover.household?{household:info.discover.household}:{})};
  // Music services it searches once the user signs in: Connections lists the sign-ins.
  if(info.musicServices?.length)entry.musicServices=info.musicServices.map(m=>({id:m.id,name:m.name}));
  if(info.connectionForms?.length)entry.connectionForms=JSON.parse(JSON.stringify(info.connectionForms));
  if(info.view?.viewport==='native')entry.viewport='native';
  if(info.view?.theme===true)entry.theme=true;
  else if(Array.isArray(info.view?.theme)&&info.view.theme.length)entry.theme=[...info.view.theme];
  if(info.actions?.length)entry.actions=info.actions.map(a=>a.id);
  if(info.displayName?.serverField)entry.serverField=info.displayName.serverField;
  if(info.permissions?.length)entry.permissions=[...info.permissions];
  if(info.settings?.length)entry.settings=info.settings.map(setting=>({...setting}));
  // The setting that holds the page a `webview` package shows.
  if(typeof info.webview?.address==='string')entry.webview={address:info.webview.address};
  if(info.origin==='unpacked'){entry.unpacked=true;entry.path=info.path}
  if(info.disabled)entry.disabled=info.disabled;
  return entry;
}
// Rust's list of installed packages is the truth; the layout's catalog entries follow it.
// The Marketplace updates packages and turns pulled versions off in the background, and an
// install whose layout write was lost would otherwise leave a package on disk that no page
// can use. Returns how many entries changed.
export function syncInstalled(config,list){
  let changed=0;
  for(const info of list){
    if(info.apiVersion!==2||!['installed','unpacked'].includes(info.origin))continue;
    const entry=config.plugins.find(p=>p.id===info.id);
    if(entry&&entry.apiVersion!==2)continue;
    if(!entry||(entry.version||'')!==(info.version||'')||(entry.disabled||'')!==(info.disabled||'')||entry.title!==info.title||(entry.description||'')!==(info.description||'')){recordPackage(config,info);changed++}
    else if(connectHelper(config,info))changed++;
  }
  return changed;
}
// A widget whose helper is part of Dashledge is connected to it without the user. One that
// already has a connection keeps it. The ID is fixed because the Edge and Settings each do
// this on their own copy of the layout. Returns whether it connected one.
function connectHelper(config,info){
  const helper=info.sources?.max&&helperFor(info.id);
  if(!helper||config.sources.some(s=>s.kind===info.id))return false;
  config.sources.push({id:helper.id,name:'',kind:info.id,address:helper.address});
  useDefault(config,info.id,helper.id);
  return true;
}
export function recordPackage(config,info){
  const entry=packageEntry(info),i=config.plugins.findIndex(p=>p.id===entry.id),old=config.plugins[i];
  if(old)config.plugins[i]=entry;else config.plugins.push(entry);
  if(old&&old.apiVersion!==2)for(const {page,index} of placements(config,entry.id))page.slots[index].source='';
  connectHelper(config,info);
  return !old;
}
// After Studio stops loading an unpacked folder. The package that now answers to its ID,
// such as the installed copy, takes over its entry and placements. With none, the entry
// goes and the sections keep the widget, so loading the folder again brings them back.
export function unlinkUnpacked(config,id,active){
  if(active){recordPackage(config,active);return}
  config.plugins=config.plugins.filter(p=>p.id!==id||p.apiVersion!==2);
}
export function removeWidget(config,kind){
  for(const {page,index} of placements(config,kind))page.slots[index]={...slot(),id:page.slots[index].id};
  if(Object.hasOwn(titles,kind))config.removedWidgets=[...new Set([...(config.removedWidgets||[]),kind])];
  else config.plugins=config.plugins.filter(p=>p.id!==kind);
}
