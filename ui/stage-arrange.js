// Arranging a page on the live stage of Settings → Edge: dragging a widget onto another one
// or to its side, and dragging the lines between sections. Pointer events throughout, for the
// reason in ui/reorder-drag.js. ui/model.js holds what each move does to the page.

const TURNED = {left: 'top', top: 'left', right: 'bottom', bottom: 'right'};
// A vertical Edge shows a page's columns as rows, so a side on screen is another one in the page.
export const pageSide = (side, vertical) => vertical ? TURNED[side] : side;

// Which part of a section a point is over: 'left', 'right', 'top' or 'bottom' near an edge,
// else 'center'. `r` is {left, top, width, height}.
export function zoneAt(r, x, y, edge = .26) {
  const dx = (x - r.left) / r.width, dy = (y - r.top) / r.height;
  if (dx < 0 || dy < 0 || dx > 1 || dy > 1) return null;
  const [near, side] = [[dx, 'left'], [1 - dx, 'right'], [dy, 'top'], [1 - dy, 'bottom']].sort((a, b) => a[0] - b[0])[0];
  return near < edge ? side : 'center';
}

// The side of the whole page a point is at: a band just inside and outside its edge.
export function pageEdgeAt(r, x, y, inside = 12, outside = 28) {
  const dx = x - r.left, dy = y - r.top;
  if (dx < -outside || dy < -outside || dx > r.width + outside || dy > r.height + outside) return null;
  const [near, side] = [[dx, 'left'], [r.width - dx, 'right'], [dy, 'top'], [r.height - dy, 'bottom']].sort((a, b) => a[0] - b[0])[0];
  return near < inside ? side : null;
}

// The part of a box a widget dropped on `side` takes.
export function sideBox(r, side, share = .5) {
  const w = r.width * share, h = r.height * share;
  if (side === 'left' || side === 'right') return {left: r.left + (side === 'right' ? r.width - w : 0), top: r.top, width: w, height: r.height};
  if (side === 'top' || side === 'bottom') return {left: r.left, top: r.top + (side === 'bottom' ? r.height - h : 0), width: r.width, height: h};
  return r;
}

// `at` moved to a tidy place if one is close: halves to sixths of the page, or another cut.
export function snapCut(at, others, tolerance) {
  const tidy = [...others];
  for (let n = 2; n <= 6; n++) for (let i = 1; i < n; i++) tidy.push(i / n);
  const best = tidy.reduce((a, b) => Math.abs(b - at) < Math.abs(a - at) ? b : a);
  return Math.abs(best - at) <= tolerance ? best : at;
}

// Follow the pointer from a pointerdown: `start` once it has moved 6 px, `move` from then on,
// and `end(dropped)` when it is released (true), or cancelled or Escape is pressed (false).
function follow(event, node, {start, move, end}) {
  if (event.button !== 0) return;
  const x = event.clientX, y = event.clientY;
  let going = false;
  const onMove = e => {
    if (!going) {
      if (Math.hypot(e.clientX - x, e.clientY - y) < 6) return;
      going = true;
      try { node.setPointerCapture(e.pointerId); } catch {}
      start();
    }
    move(e);
  };
  const finish = dropped => {
    removeEventListener('pointermove', onMove);
    removeEventListener('pointerup', up);
    removeEventListener('pointercancel', cancel);
    removeEventListener('keydown', escape, true);
    if (going) { going = false; end(dropped); }
  };
  const up = () => finish(true), cancel = () => finish(false);
  const escape = e => { if (going && e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cancel(); } };
  addEventListener('pointermove', onMove);
  addEventListener('pointerup', up);
  addEventListener('pointercancel', cancel);
  addEventListener('keydown', escape, true);
}

// Drag the section `hit` around the stage. `sections()` lists the click targets as
// {id, name, empty, rect}; `can(target, side)` says whether a drop would work and
// `drop(target, side)` does it, with side 'center' for a swap and target null for the page.
export function sectionDrag(event, hit, {id, label, screen, sections, can, drop, done}) {
  let ghost, zone, aim = null;
  const find = (x, y) => {
    const page = screen.getBoundingClientRect(), side = pageEdgeAt(page, x, y);
    if (side && can(null, side)) return {target: null, side, box: sideBox(page, side, 1 / 3), text: 'Along the ' + side + (side === 'left' || side === 'right' ? ' side' : '')};
    const over = sections().find(s => zoneAt(s.rect, x, y));
    if (!over || over.id === id) return null;
    let part = zoneAt(over.rect, x, y);
    if (part !== 'center' && !can(over.id, part)) part = 'center';
    const text = part !== 'center' ? {left: 'Left of ', right: 'Right of ', top: 'Above ', bottom: 'Below '}[part] + over.name
      : over.empty ? 'Move here' : 'Swap with ' + over.name;
    return {target: over.id, side: part, box: sideBox(over.rect, part), text};
  };
  follow(event, hit, {
    start() {
      ghost = label.cloneNode(true);
      ghost.classList.add('section-ghost');
      zone = document.createElement('div');
      zone.className = 'section-zone';
      document.body.append(ghost);
      screen.append(zone);
      document.body.classList.add('section-dragging');
      hit.classList.add('moving');
    },
    move(e) {
      ghost.style.transform = 'translate(' + (e.clientX + 14) + 'px,' + (e.clientY + 14) + 'px)';
      aim = find(e.clientX, e.clientY);
      zone.hidden = !aim;
      if (!aim) return;
      const base = screen.getBoundingClientRect(), {left, top, width, height} = aim.box;
      Object.assign(zone.style, {left: left - base.left - screen.clientLeft + 'px', top: top - base.top - screen.clientTop + 'px', width: width + 'px', height: height + 'px'});
      zone.textContent = aim.text;
    },
    end(dropped) {
      ghost.remove();
      zone.remove();
      document.body.classList.remove('section-dragging');
      hit.classList.remove('moving');
      done();
      if (dropped && aim) drop(aim.target, aim.side);
    }
  });
}

// Drag the line between two parts of the page. `across` is true for a line that moves
// sideways; `length` is the page's size on screen that way. `preview(at)` shows the page
// with the cut there, and `drop(at)` keeps it.
export function cutDrag(event, line, {cut, across, length, others, preview, drop, cancel}) {
  const from = across ? event.clientX : event.clientY;
  let at = cut.at;
  follow(event, line, {
    start() { line.classList.add('moving'); document.body.classList.add(across ? 'cut-moving-x' : 'cut-moving-y'); },
    move(e) {
      const wanted = cut.at + ((across ? e.clientX : e.clientY) - from) / length;
      // Holding Option (Alt) moves freely, without snapping.
      at = Math.max(cut.min, Math.min(cut.max, e.altKey ? wanted : snapCut(wanted, others, 8 / length)));
      preview(at);
    },
    end(dropped) {
      line.classList.remove('moving');
      document.body.classList.remove('cut-moving-x', 'cut-moving-y');
      if (dropped && at !== cut.at) drop(at); else cancel();
    }
  });
}
