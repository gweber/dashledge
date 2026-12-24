import test from 'node:test';
import assert from 'node:assert/strict';
import {dividers, dockSection, makePage, moveDivider, regions, removeSection, resize, split, swapSections} from '../ui/model.js';
import {pageEdgeAt, pageSide, sideBox, snapCut, zoneAt} from '../ui/stage-arrange.js';

const five = () => { const page = makePage('Test', 'Five', ['a', 'b', 'c', 'd', 'e']); page.slots.forEach(s => { s.id = s.kind; }); return page; };
const shown = page => Object.fromEntries(regions(page).map((r, i) => [page.slots[i].id, [r.x, r.y, r.w, r.h].map(v => +v.toFixed(3))]));
// Every point of the page belongs to exactly one section.
const whole = page => {
  const boxes = regions(page);
  assert.equal(boxes.length, page.slots.length);
  for (let x = .013; x < 1; x += .031) for (let y = .017; y < 1; y += .047) {
    assert.equal(boxes.filter(r => x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).length, 1, x + ',' + y);
  }
};

test('swapping trades places and keeps each widget’s ID and settings', () => {
  const page = five();
  page.slots[0].packageSettings = {a: 1};
  swapSections(page, 'a', 'd');
  assert.equal(page.slots.map(s => s.id).join(''), 'dbcae');
  assert.deepEqual(page.slots[3].packageSettings, {a: 1});
  assert.equal(page.regions, undefined, 'a preset stays one');
  dockSection(page, 'e', 'b', 'bottom');
  const before = shown(page);
  swapSections(page, 'e', 'c');
  assert.deepEqual([shown(page).e, shown(page).c], [before.c, before.e]);
  // The saved cuts agree with the regions: another edit starts from the same picture.
  moveDivider(page, dividers(page)[0], dividers(page)[0].at);
  assert.deepEqual([shown(page).e, shown(page).c], [before.c, before.e]);
  assert.throws(() => swapSections(page, 'a', 'a'));
  assert.throws(() => swapSections(page, 'a', 'gone'));
});

test('a section docks to any side of another, and its neighbors fill the space it leaves', () => {
  for (const [side, moved, target] of [['left', [.25, 0, .125, 1], [.375, 0, .125, 1]], ['top', [.25, 0, .25, .5], [.25, .5, .25, .5]], ['bottom', [.25, .5, .25, .5], [.25, 0, .25, .5]]]) {
    const page = five();
    // Not in the same row: 'e' sits above 'a' first, so a sideways dock isn't a reorder.
    if (side === 'left') dockSection(page, 'e', 'a', 'top');
    dockSection(page, 'e', 'b', side);
    whole(page);
    assert.deepEqual([shown(page).e, shown(page).b], [moved, target], side);
  }
});

test('beside a neighbor in the same row a section only changes the order', () => {
  const page = five();
  dockSection(page, 'a', 'd', 'right');
  assert.equal(page.slots.map(s => s.id).join(''), 'bcdae');
  assert.ok(regions(page).every(r => Math.abs(r.w - .2) < 1e-9));
});

test('a section docks along a side of the whole page', () => {
  const page = five();
  dockSection(page, 'c', null, 'bottom');
  whole(page);
  assert.deepEqual(shown(page).c, [0, .667, 1, .333]);
  assert.deepEqual(shown(page).a, [0, 0, .25, .667]);
});

test('a dock without room, or without sense, changes nothing', () => {
  const page = makePage('Test', 'One', ['a']); page.slots[0].id = 'a';
  assert.throws(() => dockSection(page, 'a', null, 'left'));
  const full = five();
  for (let i = 0; i < 2; i++) split(full, 0, 'column');
  const narrow = full.slots[0].id, saved = structuredClone(full);
  assert.throws(() => dockSection(full, 'e', narrow, 'left'), /room/);
  assert.throws(() => dockSection(full, 'e', 'e', 'left'));
  assert.throws(() => dockSection(full, 'e', 'b', 'middle'));
  assert.deepEqual(full, saved);
});

test('a cut moves within its limits and resizes only what is beside it', () => {
  const page = five(), cuts = dividers(page);
  assert.deepEqual(cuts.map(c => +c.at.toFixed(3)), [.2, .4, .6, .8]);
  moveDivider(page, cuts[1], .5);
  assert.deepEqual(shown(page), {a: [0, 0, .2, 1], b: [.2, 0, .3, 1], c: [.5, 0, .1, 1], d: [.6, 0, .2, 1], e: [.8, 0, .2, 1]});
  moveDivider(page, cuts[1], 7);
  assert.ok(Math.abs(shown(page).c[2] - .045) < 1e-9, 'a section keeps its smallest size');
  whole(page);
  assert.throws(() => moveDivider(page, {path: [9], index: 0}, .5), /changed/);
  assert.throws(() => moveDivider(page, cuts[1], NaN));
});

test('a cut stops before a section nested behind it gets too small', () => {
  const page = five();
  dockSection(page, 'e', null, 'left');
  const cut = dividers(page).find(c => !c.path.length);
  moveDivider(page, cut, 1);
  assert.ok(regions(page).every(r => r.w >= .045 - 1e-9), JSON.stringify(shown(page)));
  whole(page);
});

test('a page without shared cuts offers none', () => {
  const page = makePage('Test', 'Five');
  page.regions = [[0, 0, .6, .3], [.6, 0, .4, .7], [.4, .7, .6, .3], [0, .3, .4, .7], [.4, .3, .2, .4]].map(([x, y, w, h]) => ({x, y, w, h}));
  assert.deepEqual(dividers(page), []);
});

test('splitting before a section puts the empty one on its left or above it', () => {
  const page = five();
  split(page, 1, 'column', true);
  assert.deepEqual(page.slots.map(s => s.kind).slice(0, 3), ['a', 'empty', 'b']);
  assert.deepEqual(shown(page).b.map(v => +v.toFixed(1)), [.3, 0, .1, 1]);
  removeSection(page, 1);
  split(page, 1, 'row', true);
  assert.deepEqual(shown(page).b, [.2, .5, .2, .5]);
  whole(page);
  resize(page, 'Six');
  assert.equal(page.divisions, undefined);
});

test('the pointer picks a side near an edge, the page’s own side at its border, and tidy cuts', () => {
  const r = {left: 100, top: 100, width: 200, height: 100};
  assert.deepEqual([[110, 150], [290, 150], [200, 105], [200, 195], [200, 150], [50, 150]].map(([x, y]) => zoneAt(r, x, y)), ['left', 'right', 'top', 'bottom', 'center', null]);
  assert.deepEqual([[104, 150], [90, 150], [200, 205], [200, 150], [40, 150]].map(([x, y]) => pageEdgeAt(r, x, y)), ['left', 'left', 'bottom', null, null]);
  assert.deepEqual(sideBox(r, 'bottom'), {left: 100, top: 150, width: 200, height: 50});
  assert.equal(sideBox(r, 'center'), r);
  assert.equal(snapCut(.335, [], .01), 1 / 3);
  assert.equal(snapCut(.42, [.418], .01), .418);
  assert.equal(snapCut(.45, [], .01), .45);
  assert.deepEqual(['left', 'bottom'].map(s => pageSide(s, true)), ['top', 'right']);
  assert.equal(pageSide('left', false), 'left');
});
