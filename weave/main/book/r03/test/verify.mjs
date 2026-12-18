// Independent offline observer. Reads JITUI data output only.
// node verify.mjs DATA.json [unspool.frames.tsv]
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const [file, original, ...extra] = process.argv.slice(2);
assert(file && !extra.length, 'usage: node verify.mjs DATA.json [unspool.frames.tsv]');
const data = JSON.parse(readFileSync(file, 'utf8'));
if (original) assert.equal(data.feed, readFileSync(original, 'utf8'), 'R02 frame bytes');

function rows(tsv) {
  assert(tsv.endsWith('\n'), 'truncated TSV');
  return tsv.slice(0, -1).split('\n').map(line => line.split('\t'));
}
const named = (rows, tag) => rows.filter(row => row[0] === tag).map(row => row.slice(1));
function same(rows, name, expected) {
  const keys = list => list.map(row => row.join('\t')).sort();
  assert.deepEqual(keys(named(rows, name)), keys(expected), name);
}
const bits = n => n.toString(2).padStart(4, '0');
const vertex = v => /^[01]{4}$/.test(v);
const mask = (x, y) => parseInt(x, 2) ^ parseInt(y, 2);
const vertices = Array.from({length: 16}, (_, n) => bits(n));

// A strict sequential consumer. A frame never gains a retrospective field
// or a result until every earlier cut, including the horizon, is sealed.
function history(feed) {
  const stream = rows(feed);
  let i = 0;
  const head = stream[i++];
  assert.equal(head.length, 7);
  assert.equal(head[0], 'begin');
  assert.equal(head[1], '1');
  const H = +head[6];
  assert(Number.isInteger(H) && H > 0 && H <= 8);
  const bindings = new Map();
  while (stream[i][0] === 'binding') {
    const row = stream[i++];
    assert.equal(row.length, 4);
    assert(!bindings.has(row[1]));
    bindings.set(row[1], row[3]);
  }
  const events = new Map(), cuts = [], children = new Set();
  for (let k = 1; k <= H; k++) {
    assert.deepEqual(stream[i++], ['cut', String(k)]);
    const batch = [];
    while (stream[i][0] === 'event') {
      const row = stream[i++];
      assert.equal(row.length, 11, 'early event payload');
      const [, cut, id, parent, token, a, b, tip, bip, flip, path] = row;
      assert.equal(cut, String(k));
      assert(/^[1-9]\d*$/.test(id) && !events.has(id));
      assert(vertex(a) && vertex(b));
      assert([tip, bip, flip].every(v => v === '0' || v === '1') && tip >= bip && bip >= flip);
      if (a === b) assert((token === '0_H' || token === '0_D') && tip === '0');
      else assert(/^[+-][1-4]$/.test(token) && mask(a, b) === 2 ** (+token[1] - 1));
      const pred = events.get(parent);
      if (k === 1) {
        assert.equal(parent, '0');
        assert.equal(path, a);
        assert.equal(events.size, 0);
      } else {
        assert(pred && pred.k === k - 1 && pred.b === a, 'wrong parent');
        assert.equal(path, pred.path + ',' + a);
      }
      const child = parent + '/' + token;
      assert(!children.has(child));
      children.add(child);
      const event = {k, id, pred, a, b, path, token, paths: Number(k === H)};
      events.set(id, event);
      batch.push(event);
    }
    assert(batch.length > 0);
    assert.deepEqual(stream[i++], ['seal', String(k), String(batch.length)]);
    cuts.push(batch);
  }
  assert.deepEqual(stream[i++], ['horizon', String(H)]);
  const results = [];
  while (stream[i][0] === 'result') results.push(stream[i++].slice(1));
  assert.deepEqual(stream[i++], ['commit', ...head.slice(1), ...[events.size, bindings.size, results.length].map(String)]);
  assert.equal(i, stream.length);
  // This independently counts terminal descendants without the R01 join.
  for (const e of [...events.values()].reverse()) if (e.pred) e.pred.paths += e.paths;
  return {events, cuts, results, bindings, revision: BigInt(head[4]).toString(16).padStart(16, '0')};
}

function charts(layer, events) {
  const [[base]] = named(layer, 'radix');
  const radix = BigInt(base);
  assert(radix > 1n);
  const pts = named(layer, 'points');
  assert.deepEqual(pts.map(([v]) => v).sort(), vertices);
  const points = new Map(pts.map(([v, x, y]) => [v, [BigInt(x), BigInt(y)]]));
  const span = [0, 1].map(i => [...points.values()].reduce((m, p) =>
    m > p[i] && m > -p[i] ? m : p[i] < 0n ? -p[i] : p[i], 0n) * 2n);
  const edges = [];
  for (const a of vertices) for (const b of vertices) if (a < b) {
    assert(points.get(a).some((x, i) => {
      const d = x - points.get(b)[i];
      return (d < 0n ? -d : d) * (radix - 1n) > span[i];
    }), 'overlapping inset');
    const j = [1, 2, 4, 8].indexOf(mask(a, b));
    if (j !== -1) edges.push([a, b, j + 1]);
  }
  same(layer, 'scaffold', edges);
  // Address by explicit powers, independent of the renderer’s recurrence.
  const sums = path => [0, 1].map(axis => path.reduce((s, v, i) =>
    s + points.get(v)[axis] * radix ** BigInt(path.length - i - 1), 0n));
  const marks = [];
  for (const e of events.values()) {
    const path = e.path.split(',');
    const center = sums(path);
    if (e.pred) assert.deepEqual(center, e.pred.target, 'parent and child disagree');
    e.target = sums([...path, e.b]);
    marks.push([e.id, ...center, radix ** BigInt(e.k), ...e.target, e.paths]);
  }
  same(layer, 'marks', marks);
  return points;
}

function fraction(n, d) {
  assert(Number.isSafeInteger(n) && Number.isSafeInteger(d) && d > 0);
  let a = n, b = d;
  while (b) [a, b] = [b, a % b];
  return d === a ? String(n / a) : (n / a) + '/' + (d / a);
}
function polynomial(terms, denominator = 1) {
  const parts = [];
  for (const [name, weight] of terms.sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0)) {
    if (!weight) continue;
    const q = fraction(Math.abs(weight), denominator);
    const sign = weight < 0 ? (parts.length ? ' - ' : '-') : (parts.length ? ' + ' : '');
    parts.push(sign + (q === '1' ? '' : q + '*') + name);
  }
  return parts.join('') || '0';
}

// Read only the declared basis assignment. Rebuild both measures and the
// signed polynomial from the event tree, then check both render surfaces.
function algebra(layer, {events, results, bindings}, points) {
  const names = new Map(bindings.get('marked').split(' ').slice(5).map(word => word.split('=')));
  const groups = new Map();
  for (const {k, path, b, token, paths} of events.values()) {
    if (k === 1) continue;
    if (!groups.has(path)) groups.set(path, new Map());
    const targets = groups.get(path);
    if (!targets.has(b)) targets.set(b, {n: 0, mass: 0, signed: 0});
    const t = targets.get(b);
    t.n++;
    t.mass += paths;
    t.signed += paths * Math.sign(Number(token[0] === '0' ? 0 : token));
  }
  const forms = [], oriented = [], normalized = [], origins = [], laws = [], labels = [];
  for (const [path, targets] of groups) {
    const prefix = path.split(','), k = prefix.length, a = prefix.at(-1);
    const letter = v => names.get(v) ?? 'v' + v;
    const sum = key => [...targets.values()].reduce((s, t) => s + t[key], 0);
    const poly = (key, d) => polynomial([...targets].map(([v,t]) => [letter(v), t[key]]), d);
    const count = sum('n'), total = sum('mass');
    const full = poly('mass'), direct = poly('n');
    forms.push([k, path, full, direct, count, total]);
    oriented.push([k, path, poly('signed')]);
    origins.push([k, path, a, ...points.get(a), full, direct]);
    if (!total) continue;
    normalized.push([k, path, poly('mass', total), poly('n', count)]);
    for (const [v, {n, mass}] of targets) {
      const q = fraction(n, count), p = fraction(mass, total);
      laws.push([k, path, v, n, count, q, mass, total, p]);
      labels.push([k, path, v, ...points.get(v), letter(v), q, p]);
    }
  }
  same(results, 'forms', forms);
  same(results, 'orientedForms', oriented);
  same(results, 'equivalence', normalized);
  same(results, 'laws', laws);
  same(layer, 'origins', origins);
  same(layer, 'labels', labels);
  return [forms.length, laws.length];
}

function boundary(layer, cuts) {
  const members = named(layer, 'regions');
  const groups = new Map(vertices.map(v => [v, new Set()]));
  for (const [r, v] of members) {
    assert(vertex(r) && vertex(v) && !groups.get(r).has(v));
    groups.get(r).add(v);
  }
  const relation = named(layer, 'binding').find(([name]) => name === 'regions')[2];
  const spec = /^distances where hops (==|!=|<|>) (\d+)$/.exec(relation);
  if (spec) {
    const [, op, radius] = spec;
    const expected = [];
    for (const a of vertices) for (const b of vertices) {
      const d = [...a].filter((bit, i) => bit !== b[i]).length;
      if ({'==': d === +radius, '!=': d !== +radius, '<': d < +radius, '>': d > +radius}[op]) expected.push([a,b]);
    }
    same(layer, 'regions', expected);
  }
  const sums = [], legs = [];
  for (const [i, batch] of cuts.entries()) {
    const div = new Map(vertices.map(v => [v, 0]));
    for (const {a,b} of batch) {
      div.set(a, div.get(a) + 1);
      div.set(b, div.get(b) - 1);
    }
    for (const [r, region] of groups) {
      assert(region.size);
      const divergence = [...region].reduce((s,v) => s + div.get(v), 0);
      let out = 0, incoming = 0, internal = 0;
      for (const {id,a,b} of batch) {
        if (region.has(a)) legs.push([i+1,r,id,1,+!region.has(b)]);
        if (region.has(b)) legs.push([i+1,r,id,-1,+!region.has(a)]);
        if (region.has(a)) {
          if (region.has(b)) internal++;
          else out++;
        } else if (region.has(b)) incoming++;
      }
      assert.equal(divergence, out - incoming);
      const crossing = out + incoming;
      sums.push([i + 1, r, crossing + 2 * internal, divergence, crossing, out - incoming, 2 * internal, 0]);
    }
  }
  same(layer, 'balance', sums);
  same(layer, 'inside', legs);
  return sums.length;
}

function verify(feed, atlas) {
  const record = history(feed), layer = rows(atlas);
  const points = charts(layer, record.events);
  const [forms, laws] = algebra(layer, record, points);
  const checks = boundary(layer, record.cuts);
  return {events: record.events.size, cuts: record.cuts.length, forms, laws, checks, revision: record.revision};
}
const {events, cuts, forms, laws, checks, revision} = verify(data.feed, data.atlas);
let hash = 0xcbf29ce484222325n;
for (const b of Buffer.from(data.atlas)) hash = BigInt.asUintN(64, (hash ^ BigInt(b)) * 0x100000001b3n);
assert.equal(data.rev, revision + '-' + hash.toString(16).padStart(16, '0'));
console.log('PASS', events, 'occurrences and nested addresses,', cuts, 'sealed cuts,', forms, 'forms,', laws, 'laws,', checks, 'region/cut balances');

// Check semantic controls without consulting the original file or checksum.
// In particular, paired damage leaves the two supplied totals equal.
function change(source, name, ...indices) {
  const lines = source.split('\n');
  const i = lines.findIndex(line => line.startsWith(name + '\t'));
  assert(i >= 0);
  const fields = lines[i].split('\t');
  for (const j of indices) fields[j] = String(BigInt(fields[j]) + 1n);
  lines[i] = fields.join('\t');
  return lines.join('\n');
}
const {feed, atlas} = data;
const controls = [
  [feed.replace(/^(horizon\t.*)\n(result\t.*)$/m, '$2\n$1'), atlas],
  [change(feed, 'event', 3), atlas],
  [feed, change(atlas, 'marks', 5)],
  [feed, change(atlas, 'balance', 4, 6)],
  [feed, change(atlas, 'inside', 3)],
  [feed, atlas.replace(/^(origins\t.*)$/m, '$1 + 1')],
  [feed, atlas.replace(/^(labels\t.*)\t[^\n\t]+$/m, '$1\t-1')],
];
for (const [f, a] of controls) assert.throws(() => verify(f, a), assert.AssertionError);
console.log('PASS', controls.length, 'rejections including a result before the horizon and matched balance damage');
