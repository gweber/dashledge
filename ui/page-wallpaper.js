// A page's wallpaper. Pages & layouts saves `page.wallpaper = {image, dim, tiles}`:
// `image` is the ID Dashledge gave the picture when it copied it (`wallpaper_import`),
// `dim` darkens it (0–0.8) so the page stays readable, and `tiles` is how much of it shows
// through the tiles. The picture itself never goes in the layout; the dashboard loads it
// from `/page-wallpaper/<id>`.
const ID = /^[0-9a-f]{32}$/;
export const DEFAULT_DIM = 0.3;
// [key, label, how opaque the tile surface is].
export const TILE_STYLES = [['solid', 'Solid', 1], ['tinted', 'Tinted', 0.72], ['clear', 'See-through', 0.45]];
export const DEFAULT_TILES = 'tinted';

// The wallpaper to show, with every value in range, or null for none.
export function pageWallpaper(page) {
  const w = page?.wallpaper;
  if (!w || typeof w.image !== 'string' || !ID.test(w.image)) return null;
  const dim = Number.isFinite(w.dim) ? Math.min(0.8, Math.max(0, w.dim)) : DEFAULT_DIM;
  const tiles = TILE_STYLES.some(([key]) => key === w.tiles) ? w.tiles : DEFAULT_TILES;
  return {image: w.image, dim: Math.round(dim * 100) / 100, tiles};
}

export const wallpaperUrl = id => '/page-wallpaper/' + id;
export const tileAlpha = tiles => (TILE_STYLES.find(([key]) => key === tiles) || TILE_STYLES[1])[2];

// Every picture a page uses, so Dashledge keeps those files.
export function wallpaperIds(config) {
  return [...new Set((config?.pages || []).map(pageWallpaper).filter(Boolean).map(w => w.image))];
}

// Show a page's wallpaper behind its grid (ui/wallpaper.css), or take it away.
export function applyWallpaper(node, page) {
  const w = pageWallpaper(page);
  node.classList.toggle('has-wallpaper', !!w);
  if (!w) {
    for (const name of ['--wallpaper', '--wallpaper-dim', '--tile-alpha', '--tile-share']) node.style.removeProperty(name);
    delete node.dataset.wallpaperTiles;
    return;
  }
  node.style.setProperty('--wallpaper', 'url("' + wallpaperUrl(w.image) + '")');
  node.style.setProperty('--wallpaper-dim', String(w.dim));
  node.style.setProperty('--tile-alpha', String(tileAlpha(w.tiles)));
  node.style.setProperty('--tile-share', Math.round(tileAlpha(w.tiles) * 100) + '%');
  node.dataset.wallpaperTiles = w.tiles;
}
