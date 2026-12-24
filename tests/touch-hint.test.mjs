import test from 'node:test';
import assert from 'node:assert/strict';
import {touchHint} from '../ui/touch-hint.js';

test('the Edge explains missing touch access after the second refusal, and stops once touch works', () => {
  const refused = {state: 'needsPermission'};
  const first = touchHint(refused, 0, true);
  assert.equal(first.hint, null, 'the system may still be asking');
  const second = touchHint(refused, first.refusals, true);
  assert.match(second.hint.text, /Input Monitoring/);
  assert.doesNotMatch(touchHint(refused, 1, false).hint.text, /macOS|Input Monitoring/);
  assert.deepEqual(touchHint({state: 'on'}, second.refusals, true), {refusals: 0, hint: null});
});

test('other states show no hint', () => {
  for (const state of ['starting', 'off', 'on', 'needsMapping', 'failed', 'unsupported']) assert.equal(touchHint({state}, 5, true).hint, null, state);
  assert.equal(touchHint(null, 5, true).hint, null);
});
