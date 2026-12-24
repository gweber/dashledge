// How the dashboard redraws its simple tiles (clocks, the focus timer, lists and
// single-value widgets) once a second.

// The wait until just after the next whole second. A fixed one-second wait starts after
// the tick's own work, so it drifts, and a clock with seconds skips one now and then.
export const untilNextSecond = now => 1000 - now % 1000 + 15;

// Make `parent` show `nodes` by changing only what differs. An element that stays keeps
// keyboard focus and its scroll position, and WebKit doesn't lay out an unchanged clock
// again. Nodes come from `el()` and `button()`: a class, text or children, and a click.
export function patchChildren(parent, nodes) {
  nodes.forEach((node, i) => {
    const current = parent.children[i];
    if (!current) parent.append(node);
    else if (current !== node) patch(current, node);
  });
  while (parent.children.length > nodes.length) parent.children[parent.children.length - 1].remove();
}
const plain = node => node.tagName === node.tagName.toUpperCase() && node.tagName !== 'TEXTAREA';
function patch(current, next) {
  if (!plain(current) || !plain(next) || current.tagName !== next.tagName || current.className !== next.className) {
    if (!current.isEqualNode(next)) current.replaceWith(next);
    return;
  }
  current.onclick = next.onclick;
  if (next.children.length || current.children.length) patchChildren(current, [...next.children]);
  else if (current.textContent !== next.textContent) current.textContent = next.textContent;
}
