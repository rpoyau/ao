// Offline comparison against the frozen Weave 05 edition. Nothing in
// records/book is an input to the native reader. No arithmetic is run here.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';

const [dir, ...extra] = process.argv.slice(2);
assert(dir && !extra.length, 'usage: node main/book/r05/test/verify.mjs OUT');
const read = file => readFileSync(file, 'utf8');
const output = file => read(join(dir, file));
const {source, blocks, receipts, facts, origins, plans, reads, atlas} = JSON.parse(output('book.json'));
assert.equal(source, read('AOD.ao'));
const lines = source.split('\n');

// In these three TSVs quoted cells double internal quotes. The inputValues
// JSON column is a quoted cell. Reject unexpected tabs or embedded line breaks.
function reference(name) {
  const [header, ...data] = read('records/book/' + name + '.tsv').trimEnd().split('\n');
  const keys = header.split('\t');
  return data.map(line => {
    const cells = line.split('\t');
    assert.equal(cells.length, keys.length);
    return Object.fromEntries(cells.map((s,i) => {
      if (s.startsWith('"')) {
        assert(s.endsWith('"'));
        s = s.slice(1,-1).replaceAll('""','"');
      }
      return [keys[i],s];
    }));
  });
}
const spans = reference('blocks');
const dag = new Map(reference('ontology').map(row => [row.id,row]));
const algebra = reference('algebra');
const split = s => s ? s.split(',') : [];
const owners = new Map();
const prerequisites = new Map();
const expected = [];
const used = new Set();
const bases = {};
let native = 0, count = 0, givens = 0, checks = 0, bindings = 0;
for (const span of spans) {
  for (const label of split(span.labels)) {
    assert(!owners.has(label));
    owners.set(label, span);
  }
}
assert.equal(blocks.length, spans.length);
for (const [i,span] of spans.entries()) {
  const b = blocks[i];
  const {kind,id,line,last,unit,labels,anchor,basis,requires} = b;
  const type = span.kind;
  const isConcept = type === 'concept';
  const isStudy = type === 'study';
  const isNative = type === 'native';
  const isVisual = type === 'figure' || type === 'table';
  const prefix = isConcept ? 'concepts:' : isStudy ? 'studies:' : isNative ? 'native:'
    : unit === 'Resources' ? 'resource:' : '';
  assert.deepEqual([unit,prefix+id,line,last,labels],
    [span.unit,span.id,+span.first,+span.last,split(span.labels)], span.id);
  const src = lines.slice(line-1,last);
  assert.equal(kind, src[0].split(' ')[0]);
  if (!isConcept) assert.equal(kind,type);
  if (isVisual) {
    assert.deepEqual(requires.map(r=>'concepts:'+r),split(span.declarations));
    assert.equal(JSON.parse(src[1].slice(7)),span.title);
  }
  for (const dep of requires) assert(dag.has(dep), dep);
  if (!isStudy && !isConcept && !isNative) {
    assert.equal(anchor,'');
    if (!isVisual) assert.deepEqual(requires,[]);
    continue;
  }
  const owner = owners.get(anchor);
  assert(owner && owner.unit === unit && split(owner.declarations).includes(span.id),span.id);
  assert.equal(src.at(-1),'end');
  if (isConcept) {
    const c = dag.get(id);
    assert(c && !prerequisites.has(id));
    assert.deepEqual([kind,unit,anchor,requires],[c.stage,c.unit,c.anchor,split(c.requires)]);
    for (const key of ['name','definition','guard']) {
      const head = '  '+key+' ';
      assert.equal(JSON.parse(src.find(s=>s.startsWith(head)).slice(head.length)),c[key],id);
    }
    prerequisites.set(id,requires);
    continue;
  }
  if (isNative) {
    assert.equal(src[0],'native '+id+' at <'+anchor+'> via '+basis);
    assert.equal(output(id+'.ao'),src.slice(1,-1).join('\n')+'\n');
    assert(output(id+'.tsv').trim().length > 0);
    if (basis.endsWith(' with localReturns')) assert(output('localReturns.tsv').trim().length > 0);
    native++;
    continue;
  }

  bases[basis] = (bases[basis] ?? 0) + 1;
  assert.equal(src[0],'study '+id+' at <'+anchor+'> as '+basis);
  const inputs = JSON.parse(algebra[count].inputValues);
  const seen = new Set();
  for (const s of src) {
    if (s.startsWith('  check ')) {
      expected.push(['check',id,'pass',s.slice(8)]);
      checks++;
      continue;
    }
    if (!/^  (given|calc) /.test(s)) continue;
    const [,op,key,rhs] = s.match(/^  (given|calc) (\w+)(?: as \w+)? = (.+)$/);
    if (op === 'given') {
      assert(Object.hasOwn(inputs,key) && !seen.has(key),id+'.'+key);
      seen.add(key);
      if (rhs.startsWith('@')) {
        const fact = rhs.slice(1);
        assert.equal(facts[fact],inputs[key],rhs);
        used.add(fact);
        bindings++;
      }
      expected.push([op,id,key,inputs[key],rhs]);
      givens++;
    } else {
      const rec = algebra[count++];
      assert.deepEqual([unit,id,basis,anchor,requires,inputs,key,rhs,'True'],
        [rec.unit,rec.study,rec.basis,rec.anchor,split(rec.requires),
          JSON.parse(rec.inputValues),rec.output,rec.expression,rec.allChecksPass], id+'.'+key);
      expected.push([op,id,key,rec.value,rhs]);
    }
  }
  assert.deepEqual(seen,new Set(Object.keys(inputs)));
}
assert.equal(count,algebra.length);
assert.deepEqual(bases,{native:24,conditional:38,identity:9,model:20});
assert.deepEqual([blocks.length,owners.size,native,dag.size],[989,479,8,104]);
assert.deepEqual([givens,count,checks,bindings,used.size],[360,360,341,156,75]);
assert.deepEqual(new Set(prerequisites.keys()),new Set(dag.keys()));
// Independent depth-first traversal in manuscript order. Forward references
// are legal, so a comparison of declaration offsets would be insufficient.
const active = new Set(), done = new Set();
function visit(id) {
  if (done.has(id)) return;
  assert(!active.has(id),'cycle at '+id);
  active.add(id);
  prerequisites.get(id).forEach(visit);
  active.delete(id);
  done.add(id);
}
for (const id of prerequisites.keys()) visit(id);
const links = [...prerequisites.values()].flat().length;
assert.equal(links,141);
console.log('PASS Weave 05 source spans, 479 labels, 104 concepts, 141 dependencies and 8 native sources');
const actual = receipts.trimEnd().split('\n').map(line=>line.split('\t'));
assert.equal(actual.length,expected.length);
expected.forEach((row,i) => assert.deepEqual(actual[i],row,'receipt '+i+' '+row[1]));
console.log('PASS 91 studies, 360 inputs, 360 exact outputs, 341 checks and 156 uses of 75 distinct facts');

// Every fact has exactly one owner and is carried verbatim into the book.
const bound = {}, ownersByFact = {};
for (const key of ['transition','returns','measures']) {
  const file = key === 'transition' ? 'main/book/r01/section4.ao' : 'main/book/r05/'+key+'.ao';
  assert.equal(plans[key],read(file));
  const declarations = [...plans[key].matchAll(/^ +fact (\w+) = /gm)].map(m=>m[1]);
  const observed = [];
  for (const line of reads[key].split('\n').filter(s=>s.startsWith('fact\t'))) {
    const [op,id,value,...rest] = line.split('\t');
    assert(op === 'fact' && !rest.length && !Object.hasOwn(bound,id));
    assert.match(value,/^-?\d+$/);
    bound[id] = value;
    ownersByFact[id] = key;
    observed.push(id);
  }
  assert.deepEqual(observed,declarations);
}
assert.deepEqual(facts,bound);
assert.deepEqual(origins,ownersByFact);
assert.deepEqual(Object.keys(bound).filter(k=>!used.has(k)),['kernelCut']);

// Compare complete rows, including the lineage IDs and flags. The native
// traversal, cut-ordered reader and UI may enumerate them in different orders.
const [header,...kernel] = output('transition.tsv').trimEnd().split('\n');
assert.equal(header,'k\tid\tparent\ttoken\tbefore\tafter\ttip\tbip\tflip');
const evidence = reads.transition.split('\n').filter(s=>s.startsWith('events\t')).map(s=>s.slice(7));
const embedded = JSON.parse(atlas.match(/id="embedded">([\s\S]*?)<\/script>/)[1]);
assert.equal(embedded.live,false);
const frames = embedded.feed.split('\n').filter(s=>s.startsWith('event\t'))
  .map(s=>s.split('\t').slice(1,-1).join('\t'));
assert.equal(kernel.length,681);
assert.equal(new Set(kernel.map(line=>line.split('\t')[1])).size,kernel.length);
assert.deepEqual(evidence.sort(),kernel.sort());
assert.deepEqual(frames.sort(),kernel);
console.log('PASS source plans and fact origins, 681 committed rows shared by the §4 kernel, reader and tesseract');
