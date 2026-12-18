// Compare the actual rebuilt print inputs with the existing aod-lint snapshot.
// This check never feeds a label, equation, count or result to the carrier.
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
import {join} from 'node:path';
const dir=process.argv[2],read=name=>readFileSync(name,'utf8');
const lint=JSON.parse(read('records/book/aod-lint.json'));
assert.deepEqual(lint.include_cycles,[]);
assert.deepEqual(lint.firewall_violations,[]);
assert.equal(lint.files.length,39);
for(const entry of lint.files){
    const source=readFileSync(join(dir,'print/typst',entry.path));
    assert.equal(createHash('sha256').update(source).digest('hex'),entry.sha256,entry.path);
}
const lines=name=>read(join(dir,name)).trimEnd().split('\n').slice(1).map(s=>s.split('\t'));
const eq=lines("equations.tsv"),deps=lines("concepts.tsv");
assert.equal(eq.length,288);
assert.equal(eq.filter(r=>r[3]).length,71);
const expected=new Set();
for(const b of JSON.parse(read(join(dir,"book.json"))).blocks){
    if (b.anchor&&!b.basis)for (const dep of b.requires)expected.add([dep,b.id,b.kind,b.unit,b.anchor].join('\t'));
}
assert.equal(deps.length,141);
assert.deepEqual(new Set(deps.map(r=>r.join('\t'))),expected);
console.log("PASS all 39 Typst files match aod-lint snapshot, 141 concept edges, 71 of 288 equation blocks with a direct study link");
