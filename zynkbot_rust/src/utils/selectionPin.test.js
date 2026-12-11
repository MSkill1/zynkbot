import { outOfSight, pinDecision, attachSelectionPin } from './selectionPin';

const box = { top: 100, bottom: 500 };

test('an end above or below the conversation box is out of sight, one inside is not', () => {
  expect(outOfSight({ top: 60, bottom: 80 }, box)).toBe(true);
  expect(outOfSight({ top: 520, bottom: 540 }, box)).toBe(true);
  expect(outOfSight({ top: 200, bottom: 220 }, box)).toBe(false);
  expect(outOfSight(null, box)).toBe(false);
});

test('an end is put back only when it grew outward while out of sight', () => {
  expect(pinDecision({ startGrew: true, endGrew: false, startHidden: true, endHidden: false })).toEqual({ fixStart: true, fixEnd: false });
  expect(pinDecision({ startGrew: true, endGrew: true, startHidden: false, endHidden: true })).toEqual({ fixStart: false, fixEnd: true });
  // a handle the person can see and drag is never put back
  expect(pinDecision({ startGrew: true, endGrew: true, startHidden: false, endHidden: false })).toEqual({ fixStart: false, fixEnd: false });
});

function setUp(coarse) {
  document.body.innerHTML = '<div id="top">header</div><div id="box"><p id="a">first message</p><p id="b">second message here</p><p id="c">third message</p></div>';
  const container = document.getElementById('box');
  container.getBoundingClientRect = () => ({ top: 100, bottom: 500 });
  const win = { matchMedia: () => ({ matches: coarse }), Range: window.Range };
  return { container, win };
}

// jsdom has no layout: say where each paragraph's text is on the screen.
const realCreateRange = Document.prototype.createRange;
function place(tops) {
  jest.restoreAllMocks();
  jest.spyOn(document, 'createRange').mockImplementation(() => {
    const r = realCreateRange.call(document);
    r.getClientRects = () => {
      const el = r.startContainer.nodeType === 1 ? r.startContainer : r.startContainer.parentElement;
      const top = tops[el.id];
      return top === undefined ? [] : [{ top, bottom: top + 20 }];
    };
    return r;
  });
}

afterEach(() => { jest.restoreAllMocks(); window.getSelection().removeAllRanges(); });

test('a start that scrolled out of sight is put back when the selection jumps to the top', () => {
  const { container, win } = setUp(true);
  const stop = attachSelectionPin(container, document, win);
  const b = document.getElementById('b').firstChild;
  const c = document.getElementById('c').firstChild;
  const sel = window.getSelection();
  place({ a: 120, b: 200, c: 300 });
  sel.setBaseAndExtent(b, 7, c, 5);
  document.dispatchEvent(new Event('selectionchange'));
  // the conversation scrolls: the start is now above the box; the browser then selects from the very top
  place({ a: -80, b: 0, c: 300 });
  sel.setBaseAndExtent(document.getElementById('a').firstChild, 0, c, 9);
  document.dispatchEvent(new Event('selectionchange'));
  const r = sel.getRangeAt(0);
  expect(r.startContainer).toBe(b);
  expect(r.startOffset).toBe(7);
  expect(r.endContainer).toBe(c);
  expect(r.endOffset).toBe(9);   // the end the person was dragging keeps its new place
  stop();
});

test('a start the person can see may be dragged outward, and a mouse is left alone', () => {
  let { container, win } = setUp(true);
  let stop = attachSelectionPin(container, document, win);
  const sel = window.getSelection();
  let a = document.getElementById('a').firstChild; let b = document.getElementById('b').firstChild; let c = document.getElementById('c').firstChild;
  place({ a: 120, b: 200, c: 300 });
  sel.setBaseAndExtent(b, 7, c, 5);
  document.dispatchEvent(new Event('selectionchange'));
  sel.setBaseAndExtent(a, 2, c, 5);
  document.dispatchEvent(new Event('selectionchange'));
  expect(sel.getRangeAt(0).startContainer).toBe(a);
  stop();
  jest.restoreAllMocks();

  ({ container, win } = setUp(false));
  stop = attachSelectionPin(container, document, win);
  a = document.getElementById('a').firstChild; b = document.getElementById('b').firstChild; c = document.getElementById('c').firstChild;
  place({ a: 120, b: 200, c: 300 });
  sel.setBaseAndExtent(b, 7, c, 5);
  document.dispatchEvent(new Event('selectionchange'));
  place({ a: -80, b: 0, c: 300 });
  sel.setBaseAndExtent(a, 0, c, 9);
  document.dispatchEvent(new Event('selectionchange'));
  expect(sel.getRangeAt(0).startContainer).toBe(a);
  stop();
});
