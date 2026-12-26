import test from 'node:test';
import assert from 'node:assert/strict';
import {updateView, updateSummary, updateBusy} from '../ui/update-status.js';

test('a check that finds nothing newer says so plainly, in the ok colour, with no bar', () => {
  const status = {state: 'current', message: 'You’re up to date. Campo-Deck 0.15.2 is the latest version.', progress: null};
  assert.deepEqual(updateView(status), {text: status.message, bar: null, tone: 'ok', busy: false});
  assert.equal(updateSummary(status), 'Up to date', 'the overview card already shows the version');
});

test('a running check shows a bar: indeterminate until the download reports its share', () => {
  assert.equal(updateView({state: 'checking', message: 'Checking for updates…'}).bar, 'indeterminate');
  assert.equal(updateView({state: 'downloading', message: 'Downloading…', progress: null}).bar, 'indeterminate');
  assert.equal(updateView({state: 'downloading', message: 'Downloading…', progress: 0.42}).bar, 0.42);
  assert.equal(updateView({state: 'downloading', progress: 7}).bar, 1, 'never past full');
  assert.equal(updateView({state: 'verifying'}).bar, 'indeterminate');
  assert.equal(updateView({state: 'installing'}).bar, 'indeterminate');
  for (const state of ['checking', 'downloading', 'verifying', 'installing']) assert.ok(updateBusy({state}), state);
});

test('idle, failed and unknown states have no bar and a readable line', () => {
  assert.deepEqual(updateView(null), {text: 'Checks for updates at launch and daily.', bar: null, tone: 'muted', busy: false});
  assert.equal(updateView({state: 'failed', message: 'Update failed. Could not reach GitHub Releases.'}).tone, 'warning');
  assert.equal(updateView({state: 'available', message: 'Version 0.16.0 is available. Automatic updates are off.'}).tone, 'accent');
  assert.equal(updateBusy({state: 'current'}), false);
  assert.equal(updateBusy(undefined), false);
});
