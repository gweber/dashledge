// Settings › Display & touch › Dock: the words for "Keep the Dock off the Edge".
// `dockLockView` turns the lock's state from `display_info` into what the panel says,
// so every state explains itself at the control. See src-tauri/src/dock_lock.rs.

const SIDES = {bottom: 'bottom', left: 'left', right: 'right'};

// Always shown under the switch: what it does and how.
export const DOCK_LOCK_ABOUT = 'macOS moves the Dock to whichever screen you push the pointer against on the Dock’s side. '
  + 'Because the Edge sits next to your main display, brushing the Edge’s edge with the mouse or trackpad pulls the Dock onto the Edge, over your dashboard. '
  + 'With this on, Campo-Deck stops the pointer a few points short of the Edge’s Dock-side edge, so macOS never sees the push. '
  + 'Moving between your main display and the Edge works as usual, and touches on the Edge aren’t affected, because Campo-Deck already reads them directly.';

export const DOCK_LOCK_OPTION = 'Hold Option while moving the pointer to let it reach the Edge’s edge, for example to move the Dock to the Edge on purpose, or to reach a device beyond it with Universal Control.';

// Shown in the "About Dock lock" disclosure.
export function dockLockLimits(permission = 'Accessibility') {
  return [
    'Turn this off in Campo-Deck before you remove its ' + permission + ' permission in System Settings. Removing the permission while the lock is running can freeze the mouse and keyboard until you restart. Campo-Deck checks every second and lets go as soon as it notices, but macOS may freeze input first.',
    'The pointer can’t reach the last few points of the Edge’s Dock-side edge, so a window can’t be dragged into that strip.',
    'Campo-Deck doesn’t move the Dock back for you. If the Dock ends up on the Edge (for example after sleep or reconnecting displays), push the pointer against the uncovered part of your main display’s Dock-side edge.',
    'It works with “Displays have separate Spaces” on, which is the macOS default. With it off, macOS already keeps the Dock on your main display.',
    'A hot corner at the Edge’s bottom corners needs Option held while the lock is on, because the corner sits on the edge the lock guards.',
    'It pauses while the Edge is disconnected or mirrored, and resumes on its own.',
  ];
}

export function permissionText(permission = 'Accessibility') {
  const older = permission === 'Accessibility' ? '' : ' (called Accessibility before macOS 27)';
  return permission + older + ' lets Campo-Deck adjust the pointer’s position before macOS acts on it. Campo-Deck only changes pointer movement near the Edge’s edge. It doesn’t record keystrokes or read what’s on screen. This is separate from Input Monitoring, which Campo-Deck uses for touch.';
}

// What the panel says for the lock's `info` ({status:{state,detail}, side, autohide, permission})
// and whether the setting is on. `status` is the one-line state; `layout` explains the
// arrangement; `fixes` are the System Settings panes to offer; `needsPermission` asks for
// the permission row to call attention to itself.
export function dockLockView(info, on) {
  const side = SIDES[info?.side] || 'bottom', permission = info?.permission || 'Accessibility';
  const state = on ? info?.status?.state || 'starting' : 'off', detail = info?.status?.detail || '';
  const view = {state, side, permission, tone: 'muted', badge: 'Waiting', status: '', layout: '', fixes: [], autohide: '', needsPermission: false, stale: ''};
  const openEdge = 'Works because part of your main display’s ' + side + ' edge has no display beyond it. That’s where your Dock lives, and where you reveal it.';
  switch (state) {
    case 'off':
      Object.assign(view, {badge: 'Off', status: 'The Dock can move to the Edge.'});
      break;
    case 'starting':
      view.status = 'Starting…';
      break;
    case 'active':
      Object.assign(view, {tone: 'ok', badge: 'On', status: 'The Dock stays on your main display.', layout: openEdge});
      break;
    case 'needsPermission':
      Object.assign(view, {tone: 'warning', badge: 'Needs permission', needsPermission: true,
        status: 'Waiting for ' + permission + '. Allow Campo-Deck in Privacy & Security, then come back. If the lock doesn’t start within a few seconds, quit and reopen Campo-Deck.'});
      break;
    case 'stale':
      Object.assign(view, {tone: 'warning', badge: 'Needs permission', needsPermission: true, status: permission + ' looks allowed, but macOS isn’t applying it.',
        stale: 'This usually happens after Campo-Deck was updated or rebuilt. In Privacy & Security › ' + permission + ', remove Campo-Deck with the minus button, add it again, then quit and reopen Campo-Deck.'});
      break;
    case 'noExposedEdge':
      Object.assign(view, {tone: 'warning', badge: 'Not available', status: 'Not available with this display arrangement.', fixes: ['displays', 'desktopDock'],
        layout: 'The Dock can’t stay on your main display in this arrangement. The Edge (or another display) covers the whole ' + side
          + ' edge of your main display, and macOS only puts the Dock on an edge with nothing beyond it. Choose one: in System Settings › Displays › Arrange, slide the Edge sideways until part of your main display’s '
          + side + ' edge is uncovered; or move the Dock to another side in Desktop & Dock; or place the Edge beside your main display.'});
      if (info?.autohide) view.autohide = 'Your Dock hides automatically, so in this arrangement there’s no edge on your main display to reveal it from. Press Option-Command-D to turn hiding off, or rearrange as above.';
      break;
    case 'notNeeded':
      Object.assign(view, {badge: 'Not needed', status: detail || 'Nothing to block in this arrangement.'});
      break;
    case 'paused':
      Object.assign(view, {badge: 'Paused', status: (detail || 'Waiting for the Edge.') + ' It resumes on its own.'});
      break;
    default:
      view.status = detail || 'Unknown state.';
  }
  return view;
}
