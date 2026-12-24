import test from 'node:test';
import assert from 'node:assert/strict';
import {untilNextSecond, patchChildren} from '../ui/tile-draw.js';

test('the next tick lands just after the next whole second, however late this one ran', () => {
  for (const now of [1_000_000, 1_000_060, 1_000_999]) {
    const at = now + untilNextSecond(now);
    assert.equal(Math.floor(at / 1000), 1001, String(now));
    assert.ok(at % 1000 < 50);
  }
});

// Enough of an element for patchChildren.
function node(tag, cls = '', text = '', kids = []) {
  const e = {tagName: tag.toUpperCase(), className: cls, textContent: text, children: [...kids], onclick: null, parent: null,
    append(...added) { for (const n of added) { n.parent = this; this.children.push(n); } },
    remove() { this.parent.children.splice(this.parent.children.indexOf(this), 1); },
    replaceWith(n) { n.parent = this.parent; this.parent.children[this.parent.children.indexOf(this)] = n; },
    isEqualNode(n) { return n.tagName === this.tagName && n.className === this.className && n.textContent === this.textContent; }};
  for (const k of kids) k.parent = e;
  return e;
}

test('a redraw keeps the elements that stay and gives a kept button its new action', () => {
  const start = node('button', '', 'Start'), box = node('article', '', '', [node('div', 'value', '25:00'), node('div', 'controls', '', [start])]);
  const again = node('button', '', 'Pause'), action = () => {};
  again.onclick = action;
  const value = box.children[0];
  patchChildren(box, [node('div', 'value', '24:59'), node('div', 'controls', '', [again])]);
  assert.equal(box.children[0], value);
  assert.equal(value.textContent, '24:59');
  assert.equal(box.children[1].children[0], start, 'the focused button is the same element');
  assert.equal(start.textContent, 'Pause');
  assert.equal(start.onclick, action);
  const other = node('p', 'sub', 'Connect');
  patchChildren(box, [other]);
  assert.deepEqual(box.children, [other]);
});
