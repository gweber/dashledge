import {invoke} from './common.js';
import {isNight,shownPreferences} from './themes.js';

export const GENERAL_KEY='edge.general.v1';
export const defaults={theme:'dashledge',nightMode:'off',nightTheme:'blackout',nightFrom:'20:00',nightTo:'07:00',dimEvenings:false,dimFrom:'20:00',dimTo:'07:00',dimLevel:30,dayLevel:95,dayKelvin:6500,dimKelvin:6500,primary:'#edf0e6',accent:'#f88d4f',vertical:false,showSeconds:false,focusMinutes:25,directTouch:true,display:'',autoUpdates:true,pauseHidden:true,dockLock:false,touchVendor:0,touchProduct:0};
export function general(){
  try{return {...defaults,...JSON.parse(localStorage.getItem(GENERAL_KEY))}}catch{return {...defaults}}
}
function cache(settings){
  const encoded=JSON.stringify(settings);
  if(localStorage.getItem(GENERAL_KEY)===encoded)return;
  localStorage.setItem(GENERAL_KEY,encoded);
  window.dispatchEvent(new Event('generalchange'));
}
export async function loadGeneral(){
  const before=localStorage.getItem(GENERAL_KEY);
  const settings=await invoke('general_settings');
  if(before===localStorage.getItem(GENERAL_KEY))cache(settings);
}
let pending=Promise.resolve(),revision=0;
export function updateGeneral(patch){
  const settings={...general(),...patch},version=++revision;
  cache(settings);
  const commit=async()=>{
    if(version!==revision)return;
    try{await invoke('save_general',{settings})}
    catch(e){if(version===revision)await loadGeneral();throw e}
  };
  pending=pending.catch(()=>{}).then(commit);
  return pending;
}
export function onGeneral(callback){
  const updated=e=>{if(e.type==='generalchange'||e.key===GENERAL_KEY)callback(general())};
  window.addEventListener('storage',updated);window.addEventListener('generalchange',updated);
  return ()=>{window.removeEventListener('storage',updated);window.removeEventListener('generalchange',updated)};
}
// What the widgets show now: the preferences, with the night theme while it's night.
const systemDark=globalThis.matchMedia?.('(prefers-color-scheme: dark)');
export const nightNow=(prefs=general())=>isNight(prefs,{dark:!!systemDark?.matches});
export function shownGeneral(prefs=general()){return shownPreferences(prefs,nightNow(prefs))}
// Calls back when the preferences change, and when night begins or ends.
export function onShownGeneral(callback){
  let night=nightNow();
  const changed=()=>{night=nightNow();callback(shownGeneral())};
  const check=()=>{if(nightNow()!==night)changed()};
  const off=onGeneral(changed),timer=setInterval(check,10000);
  timer.unref?.(); // Under Node, don't keep a test run alive.
  systemDark?.addEventListener('change',check);
  return ()=>{off();clearInterval(timer);systemDark?.removeEventListener('change',check)};
}
// Zurface 0.6 lays widgets out in this reference viewport before fitting the board to the screen.
export function dimensions(vertical){return vertical?[540,1920]:[1920,540]}
export function fitDashboard(screen,frame,fillWindow=false){
  function fit(){
    const vertical=general().vertical;
    // A pinned desktop section sets its own canvas: the size it has on the Edge's page.
    const canvas=frame.dataset?.canvas?.split('x').map(Number);
    const [w,h]=canvas?.length===2&&canvas.every(v=>v>0)?canvas:dimensions(vertical);
    screen.dataset.vertical=String(vertical);
    if(!fillWindow)screen.style.aspectRatio=w+'/'+h;
    // Lay native-viewport pages out at the destination size so text is rasterized there.
    if(frame.hasAttribute('data-native-viewport')){
      frame.style.width=screen.clientWidth+'px';
      frame.style.height=screen.clientHeight+'px';
      frame.style.left='0';frame.style.top='0';frame.style.transform='none';
      return;
    }
    frame.style.left='';frame.style.top='';
    const scale=Math.min(screen.clientWidth/w,screen.clientHeight/h);
    // A standalone Spotify deck can reflow into the space around the reference canvas.
    const fill=scale>0&&(frame.hasAttribute('data-full-spotify')||frame.contentDocument?.querySelector('.sp-visualizer[open]'));
    frame.style.width=(fill?screen.clientWidth/scale:w)+'px';
    frame.style.height=(fill?screen.clientHeight/scale:h)+'px';
    frame.style.transform='translate(-50%,-50%) scale('+scale+')';
  }
  const resize=new ResizeObserver(fit);
  frame.addEventListener('dashboardfit',fit);
  resize.observe(screen);const off=onGeneral(fit);fit();
  return ()=>{frame.removeEventListener('dashboardfit',fit);resize.disconnect();off()};
}
// The native HID coordinates are screen points; widgets receive logical canvas points.
export function displayTouch(frame){
  let tracking=false;
  return (kind,x,y)=>{
    const rect=frame.getBoundingClientRect();
    if(kind==='down')tracking=x>=rect.left&&x<rect.right&&y>=rect.top&&y<rect.bottom;
    if(!tracking||!rect.width||!rect.height)return;
    if(kind==='up')tracking=false;
    const px=(x-rect.left)*frame.clientWidth/rect.width;
    const py=(y-rect.top)*frame.clientHeight/rect.height;
    frame.contentWindow?.__edgeTouch?.(kind,px,py);
  };
}
// Windows: where a finger came down on the Edge window, passed to the dashboard so it can
// mark the package frame under it as really touched.
export function displayTouched(frame){
  return (x,y)=>{
    const rect=frame.getBoundingClientRect();
    if(!rect.width||!rect.height||x<rect.left||x>=rect.right||y<rect.top||y>=rect.bottom)return;
    frame.contentWindow?.__edgeTouched?.((x-rect.left)*frame.clientWidth/rect.width,(y-rect.top)*frame.clientHeight/rect.height);
  };
}
