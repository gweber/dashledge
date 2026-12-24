// Dragging a row of a list to a new place, done with pointer events: the app's WebKit never
// sees an HTML5 drag's dragover or drop, because Tauri's native drag-and-drop handler claims
// them. The row under the pointer is marked `drop-before` or `drop-after`, and releasing
// there calls `place(to)`, the dragged row's new position.

// The row a point is over, or the nearest one above or below the list. `rects` are the rows'
// {top, bottom} in order.
export function rowAt(rects, y) {
  if (!rects.length) return -1;
  const at = rects.findIndex(r => y < r.bottom);
  return at < 0 ? rects.length - 1 : at;
}

// Call on a row's pointerdown. `done` runs once a drag ends: the click that follows isn't a choice.
export function reorderDrag(event, row, list, rows, place, done) {
  if (event.button !== 0) return;
  const from = rows().indexOf(row), start = event.clientY;
  let y = start, to = from, dragging = false, frame = 0;
  const mark = () => rows().forEach((r, i) => {
    r.classList.toggle('drop-before', dragging && i === to && to < from);
    r.classList.toggle('drop-after', dragging && i === to && to > from);
  });
  const aim = () => { to = rowAt(rows().map(r => r.getBoundingClientRect()), y); mark(); };
  // Near the top or bottom edge, a long list scrolls along.
  const scroll = () => {
    const box = list.getBoundingClientRect(), before = list.scrollTop;
    list.scrollTop += y < box.top + 24 ? -6 : y > box.bottom - 24 ? 6 : 0;
    if (list.scrollTop !== before) aim();
    frame = requestAnimationFrame(scroll);
  };
  const move = e => {
    y = e.clientY;
    if (!dragging) {
      if (Math.abs(y - start) < 6) return;
      dragging = true;
      row.classList.add('dragging');
      try { row.setPointerCapture(e.pointerId); } catch {}
      frame = requestAnimationFrame(scroll);
    }
    aim();
  };
  const finish = drop => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', up);
    removeEventListener('pointercancel', cancel);
    removeEventListener('keydown', escape, true);
    if (!dragging) return;
    cancelAnimationFrame(frame);
    dragging = false;
    mark();
    row.classList.remove('dragging');
    done();
    if (drop && to !== from && row.isConnected) place(to);
  };
  const up = () => finish(true), cancel = () => finish(false);
  const escape = e => { if (dragging && e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cancel(); } };
  addEventListener('pointermove', move);
  addEventListener('pointerup', up);
  addEventListener('pointercancel', cancel);
  addEventListener('keydown', escape, true);
}
