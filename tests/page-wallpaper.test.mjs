import './helpers/bundled-packages.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {pageWallpaper,wallpaperIds,wallpaperUrl,tileAlpha,DEFAULT_DIM,DEFAULT_TILES} from '../ui/page-wallpaper.js';
import {initial,makePage,resize,resizeMoving,resizePlan,duplicatePage,split} from '../ui/model.js';

const image='0123456789abcdef0123456789abcdef';

test('a page shows a wallpaper only for a saved picture ID, with every value in range',()=>{
  assert.equal(pageWallpaper({}),null);
  for(const bad of ['../etc/passwd','%2e%2e','0123456789ABCDEF0123456789ABCDEF','https://example.com/a.png',image+'0',42,null])
    assert.equal(pageWallpaper({wallpaper:{image:bad}}),null,String(bad));
  assert.deepEqual(pageWallpaper({wallpaper:{image}}),{image,dim:DEFAULT_DIM,tiles:DEFAULT_TILES});
  assert.deepEqual(pageWallpaper({wallpaper:{image,dim:3,tiles:'glass'}}),{image,dim:.8,tiles:DEFAULT_TILES});
  assert.deepEqual(pageWallpaper({wallpaper:{image,dim:-1,tiles:'clear'}}),{image,dim:0,tiles:'clear'});
  assert.equal(wallpaperUrl(image),'/page-wallpaper/'+image);
  assert.equal(tileAlpha('solid'),1);
  assert.ok(tileAlpha('clear')<tileAlpha('tinted'));
});

test('Campo-Deck keeps every picture a page names, once each',()=>{
  const config=initial(),other='f'.repeat(32);
  while(config.pages.length<4)config.pages.push({...config.pages[0],id:'extra'+config.pages.length});
  config.pages[0].wallpaper={image};config.pages[1].wallpaper={image};config.pages[2].wallpaper={image:other};
  config.pages[3].wallpaper={image:'../x'};
  assert.deepEqual(wallpaperIds(config).sort(),[image,other].sort());
  assert.deepEqual(wallpaperIds({}),[]);
});

test('a page keeps its wallpaper through layout changes and a duplicate',()=>{
  const config=initial(),page=makePage('Home','Three',['cpu','gpu','memory']);
  page.wallpaper={image,dim:.4,tiles:'clear'};config.pages.push(page);
  split(page,0,'row');
  resize(page,'Five');
  assert.deepEqual(page.wallpaper,{image,dim:.4,tiles:'clear'});
  const {overflow}=resizePlan(page,'Two');
  assert.equal(overflow.length,1);
  resizeMoving(config,page,'Two',{[overflow[0].id]:{remove:true}});
  assert.deepEqual(page.wallpaper,{image,dim:.4,tiles:'clear'});
  const copy=duplicatePage(config,page);
  assert.deepEqual(copy.wallpaper,page.wallpaper);
  copy.wallpaper.dim=0;
  assert.equal(page.wallpaper.dim,.4,'the copy has its own settings');
});

test('the wallpaper layer has no gradient or backdrop filter',()=>{
  const css=readFileSync(new URL('../ui/wallpaper.css',import.meta.url),'utf8').replace(/\/\*[\s\S]*?\*\//g,'');
  assert.doesNotMatch(css,/gradient\(|backdrop-filter/);
  assert.match(readFileSync(new URL('../ui/index.html',import.meta.url),'utf8'),/href="wallpaper\.css"/);
});
