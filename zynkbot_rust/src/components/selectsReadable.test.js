// Every drop-down in the app must have a readable open list. On Linux the system draws the
// list: its background comes from the option rule and its text color from the select itself,
// so a dark select with light text and no rule of its own shows white on white. It happened
// twice (the containment modes on 2026-11-01, Ensemble's "Combined answer written by" on
// 2026-12-16), each time on a select added later. So: a select either carries a class whose
// style sheet colors its options, or it is plainly white with black text.
import fs from 'fs';
import path from 'path';

const SRC = path.join(__dirname, '..');

function jsxFiles(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) return jsxFiles(p);
    return /\.jsx$/.test(e.name) && !/\.test\./.test(e.name) ? [p] : [];
  });
}

// The opening tag of each <select, up to the ">" that closes it (braces may hold ">").
function selectTags(text) {
  const tags = [];
  const re = /<select\b/g;
  let m;
  while ((m = re.exec(text))) {
    let depth = 0;
    let j = m.index;
    for (; j < text.length; j++) {
      const c = text[j];
      if (c === '{') depth++;
      else if (c === '}') depth--;
      else if (c === '>' && depth === 0 && text[j - 1] !== '=') break;
    }
    tags.push({ tag: text.slice(m.index, j + 1), line: text.slice(0, m.index).split('\n').length });
  }
  return tags;
}

test('every drop-down has a class that colors its list, or is plainly white', () => {
  const css = fs.readdirSync(path.join(SRC, 'styles')).map((f) => fs.readFileSync(path.join(SRC, 'styles', f), 'utf8')).join('\n');
  const bad = [];
  let seen = 0;
  for (const file of jsxFiles(SRC)) {
    for (const { tag, line } of selectTags(fs.readFileSync(file, 'utf8'))) {
      seen++;
      const cls = /className="([^"]+)"/.exec(tag);
      const white = /background: '#ffffff', color: '#000000'/.test(tag);
      const colored = cls && cls[1].split(/\s+/).some((c) => new RegExp('\\.' + c + ' option\\s*\\{').test(css));
      if (!colored && !white) bad.push(`${path.relative(SRC, file)}:${line}`);
    }
  }
  expect(seen).toBeGreaterThan(10);
  expect(bad).toEqual([]);
});

test('the dark class sets both the list background and its text', () => {
  const css = fs.readFileSync(path.join(SRC, 'styles', 'App.css'), 'utf8');
  const rule = /select\.dark-select option\s*\{([^}]*)\}/.exec(css);
  expect(rule).not.toBeNull();
  expect(rule[1]).toMatch(/background:\s*#1e1f29/);
  expect(rule[1]).toMatch(/color:\s*#f8f8f2/);
  expect(css).toMatch(/select\.dark-select\s*\{[^}]*color-scheme:\s*dark/);
});
