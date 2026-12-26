// Devices that hand out their key when a button is pressed (`"auth": {"pair": …}`), such as a
// Philips Hue bridge. Rust (src-tauri/src/pairing.rs) asks for the key and keeps it with the
// certificate the device showed; the form only shows where it is.
import {thisComputerLower} from './platform.js';

const HOW='Enter the device’s address, such as 192.168.1.20.';
// The address as saved: `https://host[:port]/`. The user types a host name or IP address.
export function deviceAddress(text){
  const raw=String(text||'').trim();
  if(!raw)throw Error(HOW);
  let url;try{url=new URL(/^[a-z]+:\/\//i.test(raw)?raw:'https://'+raw)}catch{url=null}
  if(url?.protocol!=='https:'||!url.hostname||url.username||url.password||url.search||url.hash||url.pathname!=='/')throw Error(HOW);
  return url.href;
}
export const deviceShown=address=>String(address||'').replace(/^https:\/\//i,'').replace(/\/$/,'');

export const devicePairing={
  scheme:/^https:/i,
  address:deviceAddress,
  shown:deviceShown,
  // A device's announced name and its `.local` name, which is what gets saved: it stays the
  // same when the router gives the device another address.
  label:device=>(device?.label||'Device')+' · '+(device?.host||''),
  found:devices=>!devices.length?'No device answered. Check that '+thisComputerLower+' and the device are on the same network, or type its address.'
    :devices.length===1?'Found your device. Choose it to use it.':'Found '+devices.length+' devices. Choose yours.',
  buttons:{pair:'Pair',find:'Find device'},
  text:{
    unpaired:'Not paired yet. Pair before you save.',
    waiting:prompt=>prompt+' Campo-Deck waits for a minute.',
    paired:()=>'Paired. Campo-Deck now trusts only this device’s own certificate.',
    saved:'Paired. Pair again only if you reset or replaced the device.',
    moved:'The address changed. Pair with the device at the new address.',
    already:'Already paired with this device. Connect to use it, or pair again.',
    looking:'Looking for devices on this network…',
    first:'Pair with the device first.',
  },
  calls:{pair:'device_pair',cancel:'device_pair_cancel',paired:'device_paired',find:'device_find'},
};
