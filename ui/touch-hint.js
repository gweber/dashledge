// The Edge says so itself when the system won't let Dashledge read its touchscreen: until
// then a finger moves the mouse pointer, and only Settings knew why. Pure, so it's tested
// without the Edge; dashboard.js draws it.
import {onMac} from './platform.js';

// How often to ask: soon while the hint shows, so it goes away once touch works.
export const HINT_EVERY = 3000, QUIET_EVERY = 30000;

// `status` is the `touch_status` answer. The first refusal may only mean the system's own
// question is still open, so the hint waits for the second in a row.
export function touchHint(status, refusals = 0, mac = onMac) {
  if (status?.state !== 'needsPermission') return {refusals: 0, hint: null};
  const seen = refusals + 1;
  return {refusals: seen, hint: seen < 2 ? null : mac
    ? {title: 'Touch needs your OK', text: 'macOS doesn’t let Campo-Deck read this touchscreen yet, so your finger moves the mouse. Turn Campo-Deck on under Input Monitoring.'}
    : {title: 'Touch needs access', text: 'Campo-Deck can’t read this touchscreen yet. Display & touch in Settings shows how to allow it.'}};
}
