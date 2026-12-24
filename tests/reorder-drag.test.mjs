import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {reorderDrag, rowAt} from '../ui/reorder-drag.js';

const rects = [0, 40, 80].map(top => ({top, bottom: top + 38}));

test('a point picks the row under it, or the nearest end', () => {
  assert.deepEqual([-50, 10, 39, 60, 90, 500].map(y => rowAt(rects, y)), [0, 0, 1, 1, 2, 2]);
  assert.equal(rowAt([], 10), -1);
});

function drag(from, ys, last = 'pointerup') {
  const target = new EventTarget(), saved = {};
  for (const [k, v] of Object.entries({addEventListener: target.addEventListener.bind(target), removeEventListener: target.removeEventListener.bind(target),
    requestAnimationFrame: () => 1, cancelAnimationFrame: () => {}})) { saved[k] = globalThis[k]; globalThis[k] = v; }
  const row = i => { const classes = new Set(); return {classes, isConnected: true, setPointerCapture() {}, getBoundingClientRect: () => rects[i],
    classList: {add: c => classes.add(c), remove: c => classes.delete(c), toggle: (c, on) => on ? classes.add(c) : classes.delete(c)}}; };
  const rows = rects.map((_, i) => row(i)), result = {placed: null, done: 0, marks: null};
  const fire = (type, props) => target.dispatchEvent(Object.assign(new Event(type, {cancelable: true}), props));
  reorderDrag({button: 0, clientY: rects[from].top + 10}, rows[from], {}, () => rows, to => { result.placed = to; }, () => { result.done++; });
  for (const clientY of ys) fire('pointermove', {clientY, pointerId: 1});
  result.marks = rows.map(r => [...r.classes].filter(c => c.startsWith('drop')).join());
  if (last === 'Escape') fire('keydown', {key: 'Escape'});
  else fire(last, {});
  result.after = rows.flatMap(r => [...r.classes]);
  Object.assign(globalThis, saved);
  return result;
}

test('releasing on another row moves the dragged one there', () => {
  assert.deepEqual(drag(0, [20, 90]), {placed: 2, done: 1, marks: ['', '', 'drop-after'], after: []});
  assert.deepEqual(drag(2, [80, 5]), {placed: 0, done: 1, marks: ['drop-before', '', ''], after: []});
});

test('a click, a drop in place and a cancelled drag move nothing', () => {
  assert.deepEqual([drag(1, [52]).placed, drag(1, [52]).done], [null, 0], 'a small movement stays a click');
  assert.deepEqual([drag(1, [90, 55]).placed, drag(1, [90, 55]).done], [null, 1]);
  assert.equal(drag(0, [90], 'pointercancel').placed, null);
  assert.equal(drag(0, [90], 'Escape').placed, null);
});

test('no list relies on HTML5 dragging, which the app never delivers', async () => {
  const source = await readFile(new URL('../ui/editor.js', import.meta.url), 'utf8');
  assert.doesNotMatch(source, /\.ondrop|\.ondragover|'dragover'|'drop'/);
});
