// Keeps a text selection whole while the conversation scrolls under it (KI-184).
//
// On a phone the conversation is a scrolling box inside the page. The browser
// remembers the far end of a selection as a point on the screen. Once that end
// has scrolled out of the box, the point lies on something else, and the next
// move of the near handle selects from there: the whole conversation, or
// everything below. An end that is out of sight has no handle, so the person
// cannot have moved it. When such an end jumps outward, it is put back.

export function outOfSight(rect, box, slack = 4) {
  if (!rect || !box) return false;
  return rect.bottom <= box.top + slack || rect.top >= box.bottom - slack;
}

// What to put back, given which ends grew outward and which were out of sight.
export function pinDecision({ startGrew, endGrew, startHidden, endHidden }) {
  return { fixStart: !!(startGrew && startHidden), fixEnd: !!(endGrew && endHidden) };
}

export function attachSelectionPin(container, doc = document, win = window) {
  if (!container || !doc || !win) return () => {};
  let coarse = false;
  try { coarse = !!win.matchMedia && win.matchMedia('(pointer: coarse)').matches; } catch (_) { /* no matchMedia */ }
  if (!coarse) return () => {};   // a mouse drag does not have the fault

  let kept = null;   // the last selection accepted, as a Range

  const pointRect = (node, offset) => {
    try {
      const r = doc.createRange();
      r.setStart(node, offset);
      r.collapse(true);
      const rects = r.getClientRects();
      if (rects && rects.length) return rects[0];
      const el = node.nodeType === 1 ? node : node.parentElement;
      return el ? el.getBoundingClientRect() : null;
    } catch (_) { return null; }
  };

  const onChange = () => {
    const sel = doc.getSelection && doc.getSelection();
    if (!sel || sel.rangeCount === 0 || sel.isCollapsed) { kept = null; return; }
    const cur = sel.getRangeAt(0);
    if (!container.contains(cur.startContainer) && !container.contains(cur.endContainer)) { kept = null; return; }
    if (kept) {
      let startGrew = false; let endGrew = false;
      try {
        startGrew = cur.compareBoundaryPoints(win.Range.START_TO_START, kept) < 0;
        endGrew = cur.compareBoundaryPoints(win.Range.END_TO_END, kept) > 0;
      } catch (_) { /* ranges in different trees */ }
      const box = container.getBoundingClientRect();
      const { fixStart, fixEnd } = pinDecision({
        startGrew, endGrew,
        startHidden: startGrew && outOfSight(pointRect(kept.startContainer, kept.startOffset), box),
        endHidden: endGrew && outOfSight(pointRect(kept.endContainer, kept.endOffset), box),
      });
      if (fixStart || fixEnd) {
        const next = cur.cloneRange();
        try {
          if (fixStart) next.setStart(kept.startContainer, kept.startOffset);
          if (fixEnd) next.setEnd(kept.endContainer, kept.endOffset);
          const backward = sel.anchorNode === cur.endContainer && sel.anchorOffset === cur.endOffset
            && !(sel.focusNode === cur.endContainer && sel.focusOffset === cur.endOffset);
          if (backward) sel.setBaseAndExtent(next.endContainer, next.endOffset, next.startContainer, next.startOffset);
          else sel.setBaseAndExtent(next.startContainer, next.startOffset, next.endContainer, next.endOffset);
          kept = next;   // the change event this causes finds nothing more to fix
          return;
        } catch (_) { /* leave the selection as the browser made it */ }
      }
    }
    kept = cur.cloneRange();
  };

  doc.addEventListener('selectionchange', onChange);
  return () => doc.removeEventListener('selectionchange', onChange);
}
