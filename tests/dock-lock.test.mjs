import test from 'node:test';
import assert from 'node:assert/strict';
import {dockLockView, dockLockLimits, permissionText, DOCK_LOCK_ABOUT, DOCK_LOCK_OPTION} from '../ui/dock-lock.js';
import {defaults} from '../ui/general.js';

const info = (state, more = {}) => ({status: {state, ...(more.detail ? {detail: more.detail} : {})}, side: 'bottom', autohide: false, permission: 'Device Control and Data Access', ...more});

test('the Dock lock is off by default and says so', () => {
  assert.equal(defaults.dockLock, false);
  const v = dockLockView(info('active'), false);
  assert.equal(v.state, 'off', 'the setting wins over a stale engine state');
  assert.match(v.status, /The Dock can move to the Edge/);
});

test('every state explains itself at the control', () => {
  const active = dockLockView(info('active'), true);
  assert.equal(active.tone, 'ok');
  assert.match(active.layout, /bottom edge has no display beyond it/);
  const waiting = dockLockView(info('needsPermission'), true);
  assert.ok(waiting.needsPermission);
  assert.match(waiting.status, /Device Control and Data Access/);
  const stale = dockLockView(info('stale'), true);
  assert.match(stale.stale, /remove Campo-Deck .* add it again/);
  const paused = dockLockView(info('paused', {detail: 'The Edge is disconnected.'}), true);
  assert.equal(paused.badge, 'Paused');
  assert.equal(paused.status, 'The Edge is disconnected. It resumes on its own.');
  const notNeeded = dockLockView(info('notNeeded', {detail: 'macOS already keeps the Dock on your main display.'}), true);
  assert.equal(notNeeded.status, 'macOS already keeps the Dock on your main display.');
  assert.equal(dockLockView(undefined, true).state, 'starting', 'before the first answer');
});

test('an arrangement with no open edge offers the fixes, and the autohide escape', () => {
  const v = dockLockView(info('noExposedEdge', {autohide: true}), true);
  assert.equal(v.tone, 'warning');
  assert.deepEqual(v.fixes, ['displays', 'desktopDock']);
  assert.match(v.layout, /slide the Edge sideways/);
  assert.match(v.autohide, /Option-Command-D/);
  assert.equal(dockLockView(info('noExposedEdge'), true).autohide, '', 'no note when the Dock is always shown');
  assert.match(dockLockView(info('noExposedEdge', {side: 'left'}), true).layout, /left edge/);
});

test('the explanation covers what it does, the permission, the escape and the risk', () => {
  assert.match(DOCK_LOCK_ABOUT, /touches on the Edge aren’t affected/);
  assert.match(DOCK_LOCK_OPTION, /Hold Option/);
  assert.match(permissionText('Device Control and Data Access'), /called Accessibility before macOS 27/);
  assert.doesNotMatch(permissionText('Accessibility'), /before macOS 27/);
  assert.match(dockLockLimits('Accessibility')[0], /Turn this off in Campo-Deck before you remove/);
});
