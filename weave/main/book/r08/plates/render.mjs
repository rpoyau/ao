// The figure id comes from its manuscript block. The drawing is the included
// native Typst resource, checked against both the source and its print copy.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';

const edition = realpathSync(process.argv[2]);
const output = process.argv[3];
const plots = 'typst/lib/aod_plots.typ';
const drawings = 'typst/lib/figures/main';
const read = name => {
  const path = join(edition, name);
  assert.equal(realpathSync(path), path, 'unexpected link in ' + name);
  return readFileSync(path, 'utf8');
};
const {blocks, source} = JSON.parse(read('book.json'));
const lines = source.split('\n');
const body = b => lines.slice(b.line, b.last - 1).join('\n') + '\n';
const figures = blocks.filter(b => b.kind === 'figure');
const resources = new Map(blocks.filter(b => b.kind === 'drawing' ||
  (b.kind === 'style' && b.id === plots)).map(b => [b.id, b]));
assert.equal(figures.length, 15);
assert.equal(resources.size, figures.length + 1);

function checkedResource(name) {
  const b = resources.get(name);
  assert(b, 'missing drawing resource ' + name);
  resources.delete(name);
  assert.equal(lines[b.line - 1], b.kind + ' "' + name + '" """');
  assert.equal(lines[b.last - 1], '"""');
  const text = body(b);
  assert(text === read('print/' + name), 'print differs from source for ' + name);
  // This edition draws with built-ins and a single shared plotting library.
  const local = text.replace(/^ *[/][/].*$/gm, '').replace(/^#import "\/typst\/lib\/aod_plots\.typ": \*$/gm, '');
  assert(!/\b(import|include|eval|plugin)\b|@preview\//.test(local),
    'external dependencies are not allowed in ' + name);
  return text;
}

const dir = mkdtempSync(join(tmpdir(), 'ao-plates-'));
try {
  // Only the verified drawings and plot library enter the Typst project.
  mkdirSync(join(dir, drawings), {recursive: true});
  writeFileSync(join(dir, plots), checkedResource(plots));
  const plates = Object.create(null);
  for (const b of figures) {
    assert(/^fig:[a-z0-9-]+$/.test(b.id) && !(b.id in plates));
    assert.equal(lines[b.line - 1], 'figure <' + b.id + '>');
    const inclusions = body(b).split('\n').filter(line => line.includes('#include'));
    assert.equal(inclusions.length, 1, b.id);
    const match = /^#include "\.\.\/lib\/figures\/main\/([a-z0-9_]+\.typ)"$/.exec(inclusions[0]);
    assert(match, 'invalid drawing path for ' + b.id);
    const name = drawings + '/' + match[1];
    writeFileSync(join(dir, name), checkedResource(name));

    // A single output stream with no page template rejects multiple pages.
    const png = execFileSync('typst', ['compile', '--root', '.', '--ignore-system-fonts',
      '--format', 'png', '--ppi', '166', '-', '-'], {
      cwd: dir, env: {PATH: process.env.PATH, HOME: dir, LC_ALL: 'C'},
      input: '#set page(width: auto, height: auto, margin: 1mm)\n#include "/' + name + '"\n',
      timeout: 30000, maxBuffer: 4 * 1024 * 1024,
    });
    assert.equal(png.subarray(0, 8).toString('hex'), '89504e470d0a1a0a');
    const width = png.readUInt32BE(16), height = png.readUInt32BE(20);
    assert(width >= 900 && width <= 1200 && height >= 450 && height <= 1200, b.id);
    plates[b.id] = 'data:image/png;base64,' + png.toString('base64');
    console.error(b.id, width + 'x' + height, match[1]);
  }
  assert.equal(resources.size, 0);
  const json = JSON.stringify(plates) + '\n';
  writeFileSync(output, json, {flag: 'wx'});
  console.error(figures.length + ' figures, ' + Buffer.byteLength(json) + ' bytes');
} finally {
  rmSync(dir, {recursive: true, force: true});
}
