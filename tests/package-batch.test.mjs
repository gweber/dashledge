import test from 'node:test';
import assert from 'node:assert/strict';
import {batchLabel, compareVersions, installBatch, planBatch} from '../ui/package-batch.js';

const pkg = (id, version, file = id + '-' + version + '.zip') => ({file, bytes: file, info: {id, version, title: id}});

test('versions compare by number, and a prerelease comes before its release', () => {
  assert.ok(compareVersions('0.10.0', '0.9.9') > 0);
  assert.ok(compareVersions('1.0.0-beta.2', '1.0.0-beta.10') < 0);
  assert.ok(compareVersions('1.0.0-beta.2', '1.0.0') < 0);
  assert.equal(compareVersions('1.2.0+abc', '1.2.0'), 0);
});

test('one file per widget is planned: its newest, whatever the order', () => {
  const {packages, skipped} = planBatch([pkg('zen', '0.9.0'), pkg('zen', '0.10.0'), pkg('zen', '0.2.0'), pkg('hue', '0.4.1')], () => undefined);
  assert.deepEqual(packages.map(p => p.file), ['hue-0.4.1.zip', 'zen-0.10.0.zip']);
  assert.deepEqual(skipped.map(p => p.file), ['zen-0.9.0.zip', 'zen-0.2.0.zip']);
});

test('each widget says what installing it changes, and an older one starts unselected', () => {
  const here = {b: '1.0.0', c: '1.1.0', d: '2.0.0', e: null};
  const {packages, failed} = planBatch([...'abcde'].map(id => pkg(id, '1.1.0')).concat({file: 'x.zip', error: 'Broken'}), id => here[id]);
  assert.deepEqual(packages.map(batchLabel), ['New · 1.1.0', 'Update · 1.0.0 → 1.1.0', 'Installed already · 1.1.0', 'Older than yours · 2.0.0 → 1.1.0', 'Update · 1.1.0']);
  assert.deepEqual(packages.map(p => p.selected), [true, true, true, false, true]);
  assert.deepEqual(failed.map(f => f.file), ['x.zip']);
});

test('one that fails doesn’t stop the rest, and a second try installs only what is missing', async () => {
  const {packages} = planBatch(['a', 'b', 'c'].map(id => pkg(id, '1.0.0')), () => undefined);
  packages[2].selected = false;
  let broken = true; const calls = [], heard = [];
  const install = async p => { calls.push(p.info.id); if (p.info.id === 'a' && broken) throw Error('Disk full'); };
  const first = await installBatch(packages, install, (p, error) => heard.push([p.info.id, error]));
  assert.deepEqual([first.done.length, first.failed.length], [1, 1]);
  assert.deepEqual(heard, [['a', 'Disk full'], ['b', null]]);
  broken = false;
  await installBatch(packages, install);
  assert.deepEqual(calls, ['a', 'b', 'a']);
});
