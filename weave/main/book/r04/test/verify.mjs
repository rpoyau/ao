// Independent R04 observer. R03 separately verifies the static atlas, laws
// and revision. No movement aggregate is used to produce another aggregate.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {dirname, resolve} from 'node:path';

const [file, fixture, ...extra] = process.argv.slice(2);
assert(file && fixture && !extra.length, 'usage: node verify.mjs DATA.json lang/evidence/native.json');
const read = path => readFileSync(path, 'utf8');
const {feed, atlas} = JSON.parse(read(file));
const rc = JSON.parse(read(fixture)).cases['RC-032'];
const current = read(resolve(dirname(fixture), '../../manual1/fields/current.ao'));
const vertices = Array.from({length:16}, (_, i) => i.toString(2).padStart(4, '0'));
const rows = tsv => {
  assert(tsv.endsWith('\n'), 'truncated record');
  return tsv.slice(0, -1).split('\n').map(line => line.split('\t'));
};
const stream = rows(feed), horizon = Number(stream[0][6]);
assert(Number.isInteger(horizon) && horizon >= 1 && horizon <= 8);
const batches = Array.from({length:horizon + 1}, () => []);
const events = new Map();
for (const row of stream) {
  if (row[0] !== 'event') continue;
  assert.equal(row.length, 11);
  const [, cut, id, parent, , u, v] = row;
  const k = Number(cut), pred = events.get(parent);
  assert(Number.isInteger(k) && k >= 1 && k <= horizon && !events.has(id));
  assert(vertices.includes(u) && vertices.includes(v));
  assert(k === 1 ? parent === '0' : pred && pred.k === k - 1 && pred.v === u);
  const event = {k, id, u, v, pred};
  events.set(id, event);
  batches[k].push(event);
}
assert.equal(batches[1].length, 1);
assert.equal(String(events.size), stream.at(-1)[7]);

// Each pair gives the row width including its tag, then the key width.
// §4 rows cannot acquire emission amounts. The separate E2 bench has its
// own verifier. RC-032 amounts are matched to independent input records.
const schema = new Map(Object.entries({
  trail:[7,1], route:[4,1], transport:[13,5], motion:[9,3], supply:[4,2], control:[5,0],
  controlRegion:[4,1], regions:[3,2], balance:[9,2], inside:[6,4]
}));
const inherited = new Set(['binding','radix','points','scaffold','marks','origins','labels','verified','bench','receipt','emission']);
const key = (...fields) => fields.join('/');
function index(layer) {
  const tables = {};
  for (const tag of schema.keys()) tables[tag] = new Map();
  for (const row of layer) {
    const tag = row[0];
    if (inherited.has(tag)) continue;
    assert(schema.has(tag), 'unexpected relation ' + tag);
    const [width, n] = schema.get(tag);
    assert.equal(row.length, width, 'width ' + tag);
    for (let i = 1; i <= n; i++) assert(!row[i].includes('/'), 'invalid key');
    const id = key(...row.slice(1, 1 + n)), table = tables[tag];
    assert(!table.has(id), 'duplicate ' + tag + ' ' + id);
    table.set(id, row.slice(n + 1));
  }
  return tables;
}

function weighted(t) {
  const move = /^move moving \{([01,]+)\} -> \{([01,]+)\}$/m.exec(current);
  assert(move);
  const [old, fresh] = move.slice(1).map(s => new Set(s.split(',')));
  assert.equal(t.controlRegion.size, vertices.length);
  for (const v of vertices) {
    assert.deepEqual(t.controlRegion.get(v), [String(+old.has(v)), String(+fresh.has(v))]);
  }
  const {crossing_edge_fluxes, swept_vertex_fluxes, shedding_edge_fluxes} = rc.inputs;
  const inputs = {cross:crossing_edge_fluxes, sweep:swept_vertex_fluxes, shed:shedding_edge_fluxes};
  let count = 0;
  const [x, s, h] = Object.entries(inputs).map(([channel, amounts]) =>
    amounts.reduce((sum, amount, i) => {
      count++;
      assert(Number.isSafeInteger(amount));
      assert.deepEqual(t.supply.get(key(channel, i + 1)), [String(amount)]);
      return sum + amount;
    }, 0));
  assert.equal(t.supply.size, count);
  assert.equal(t.control.size, 1);
  const terms = [x, s, h, x - s + h];
  assert.deepEqual(t.control.get(''), terms.map(String));
  for (const ref of [rc.actual, rc.expected]) {
    assert.deepEqual(terms, [ref.Phi_cross, ref.Phi_sweep, ref.Phi_shedding, ref.Phi_moving]);
  }
}

function verify(layer) {
  const t = index(layer);
  weighted(t);
  const groups = new Map(vertices.map(v => [v, new Set()]));
  for (const id of t.regions.keys()) {
    const [r,v] = id.split('/');
    assert(groups.has(r) && vertices.includes(v));
    groups.get(r).add(v);
  }
  for (const group of groups.values()) assert(group.size > 0);
  assert.equal(t.route.size, horizon);
  const centres = [];
  let transport = 0, legs = 0;
  for (let k = 1; k <= horizon; k++) {
    const batch = batches[k], route = t.route.get(String(k));
    assert(batch.length && route && route.every(v => groups.has(v)));
    if (k === 1) centres.push(route[0]);
    assert.equal(centres[k - 1], route[0], 'gap in moving boundary');
    centres.push(route[1]);
    const pairs = new Map();
    for (const {u,v} of batch) {
      const p = key(u,v);
      pairs.set(p, (pairs.get(p) || 0) + 1);
    }
    for (const [prior,a] of groups) {
      // Match both signs by event ID, including stationary occurrences.
      let div = 0, internal = 0, edges = 0, cross = 0;
      for (const {id,u,v} of batch) {
        const from = a.has(u), to = a.has(v);
        if (from && to) internal++;
        if (from !== to) {edges++; cross += from ? 1 : -1}
        for (const [inside, side, other] of [[from,1,to], [to,-1,from]]) {
          if (!inside) continue;
          const leg = t.inside.get(key(k,prior,id,side));
          assert(leg && leg[0] === String(+!other), 'missing or altered incidence');
          div += side;
          legs++;
        }
      }
      assert.equal(div, cross);
      assert.deepEqual(t.balance.get(key(k,prior)),
        [edges + 2*internal, div, edges, cross, 2*internal, 0].map(String));
      for (const [next,b] of groups) {
        let sweep = 0, net = 0, outside = 0;
        for (const {u,v} of batch) {
          if (!a.has(v) && b.has(v)) sweep++;
          if (a.has(v) && !b.has(v)) sweep--;
          if (a.has(u)) net++;
          if (b.has(v)) net--;
          if (!a.has(u)) outside++;
          if (!b.has(v)) outside--;
        }
        assert.equal(cross - sweep, net);
        assert.equal(net + outside, 0);
        if (prior === next) assert.equal(sweep, 0);
        assert.deepEqual(t.motion.get(key(k,prior,next)),
          [batch.length,cross,sweep,net,outside].map(String));
        for (const [pair,n] of pairs) {
          const [u,v] = pair.split('/');
          const from = +a.has(u), to = +a.has(v), fresh = +b.has(v);
          const row = t.transport.get(key(k,prior,next,u,v));
          assert.deepEqual(row,[n,from,to,fresh,from-to,fresh-to,from-fresh].map(String));
          transport++;
        }
      }
    }
  }
  assert.equal(t.inside.size, legs);
  assert.equal(t.balance.size, vertices.length * horizon);
  assert.equal(t.motion.size, vertices.length ** 2 * horizon);
  assert.equal(t.transport.size, transport);

  // Telescope every half-open subwindow along an individual chain. Prefix
  // totals across cuts change multiplicity and cannot be treated as one walk.
  assert.equal(t.trail.size,events.size);
  let windows = 0;
  for (const end of events.values()) {
    const last = +groups.get(centres[end.k]).has(end.v);
    let x = 0, s = 0;
    for (let e = end; e; e = e.pred) {
      const a = centres[e.k - 1], b = centres[e.k];
      const row = t.transport.get(key(e.k,a,b,e.u,e.v));
      x += Number(row[4]);
      s += Number(row[5]);
      assert.equal(x - s, +groups.get(a).has(e.u) - last, 'lineage window');
      if(!e.pred)assert.deepEqual(t.trail.get(end.id),[+groups.get(a).has(e.u),last,x,s,x-s].map(String));
      windows++;
    }
  }
  return {transport, windows, moves:t.motion.size};
}

const layer = rows(atlas), result = verify(layer);
console.log('PASS', result.moves, 'moving balances,', result.transport,
  'transport groups,', result.windows, 'lineage windows and RC-032');

let checks = 0;
function reject(tag, where, edit) {
  const i = layer.findIndex(row => row[0] === tag && where(row));
  assert(i >= 0, 'missing mutation subject ' + tag);
  const damaged = [...layer];
  const row = [...layer[i]];
  edit(row, damaged, i);
  damaged[i] = row;
  assert.throws(() => verify(damaged), assert.AssertionError);
  checks++;
}
const any = () => true;
reject('motion', any, r => { r[5] = String(+r[5]+1); r[6] = String(+r[6]+1) });
reject('motion', any, r => r.push('0'));
reject('trail',any,r=>{r[4]=String(+r[4]+1);r[5]=String(+r[5]+1)});
reject('route', r => r[1] === '2', r => { r[2] = vertices.find(v => v !== r[2]) });
reject('transport', any, r => { r[6] = String(+r[6]+1) });
reject('transport', any, (r, all) => all.push(r));
reject('supply', r => r[1] === 'shed', r => { r[3] = '0' });
reject('control', any, r => { r[2] = String(+r[2]+1); r[3] = String(+r[3]+1) });
reject('controlRegion', any, r => { r[1] = vertices.find(v => v !== r[1]) });
const pair = layer.find(r => r[0] === 'inside' && r[5] === '0');
assert(pair);
const reduced = layer.filter(r => r[0] !== 'inside' || key(...r.slice(1,4)) !== key(...pair.slice(1,4)));
assert.equal(reduced.length, layer.length - 2);
assert.throws(() => verify(reduced), assert.AssertionError);
console.log('PASS', checks + 1, 'rejections including identical net, paired deletion and unwitnessed emission');
