// The parts of Dashledge that work on the Mac for a widget. A widget names one in its
// manifest (`"auth": {"mac": "keys"}`); older versions of our own widgets are known by ID
// and their separate helper's port. The same list is in src-tauri/src/helpers/mod.rs.
import {onMac} from './platform.js';

const parts={
  keys:{widget:'tasten',port:4721,does:'Opens the apps, links and files and runs the shortcuts and commands you list in ~/.config/edge-tasten/tasten.json'},
  focus:{widget:'tempelhof',port:4725,does:'Runs your shortcuts “Fokus an” and “Fokus aus” around a session, if you made them'},
  sensors:{widget:'szenen',port:4724,does:'Reads this Mac’s disk space, chip temperature, fan speed and number of open apps'},
  mixer:{widget:'mischpult',port:4723,does:'Sets the microphone, the output and each app’s volume on this Mac and shows their levels'},
};
// The part a widget gets: its connection's ID and address, and what the part does. The
// address is only a name: Rust answers for the part wherever the connection points.
export function helperFor(info,mac=onMac){
  if(!mac||!info?.sources?.max)return null;
  const named=info.sources.auth?.mac;
  if(named)return Object.hasOwn(parts,named)?{does:parts[named].does,id:'mac-'+named+'-'+info.id,address:`http://${named}.mac.internal/`}:null;
  const own=/^plugin\.(?:local|gweber)\.(.+)$/.exec(info.id||'')?.[1],part=own&&Object.values(parts).find(p=>p.widget===own);
  return part?{does:part.does,id:'helper-'+own,address:`http://127.0.0.1:${part.port}/`}:null;
}
