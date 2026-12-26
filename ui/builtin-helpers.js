// Our widgets whose helper is part of Dashledge on the Mac. The same list, with what each
// helper does, is in src-tauri/src/helpers/mod.rs, which answers at these addresses.
import {onMac} from './platform.js';

const helpers={
  'philips-hue':{port:4722,does:'Switches the rooms and scenes of the Philips Hue bridge on your network'},
  tasten:{port:4721,does:'Opens the apps, links and files and runs the shortcuts and commands you list in ~/.config/edge-tasten/tasten.json'},
  tempelhof:{port:4725,does:'Runs your shortcuts “Fokus an” and “Fokus aus” around a session, if you made them'},
  szenen:{port:4724,does:'Reads this Mac’s disk space, chip temperature, fan speed and number of open apps'},
  mischpult:{port:4723,does:'Sets the microphone, the output and each app’s volume on this Mac and shows their levels'},
};
export function helperFor(id,mac=onMac){
  const name=mac?/^plugin\.(?:local|gweber)\.(.+)$/.exec(id||'')?.[1]:'';
  return name&&Object.hasOwn(helpers,name)?{...helpers[name],id:'helper-'+name,address:`http://127.0.0.1:${helpers[name].port}/`}:null;
}
