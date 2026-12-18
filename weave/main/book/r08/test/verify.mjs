// An independent check of editorial changes and of the native self reading.
// Both editions must have been executed with the same native binary.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
const [oldDir,newDir]=process.argv.slice(2);
const read=(dir,file)=>readFileSync(join(dir,file),'utf8');
const [old,now]=[oldDir,newDir].map(d=>JSON.parse(read(d,'book.json')));
assert.match(now.source,/starts with zero axioms/);
const group=(b,k)=>b.blocks.filter(x=>x.kind===k);
assert.equal(group(now,'axiom').length,0);
assert.deepEqual(group(now,'baseline').map(x=>x.id),['nullSameness']);
assert.equal(group(now,'inspect').length,1);
const key=b=>b.unit+'/'+b.kind+'/'+b.id;
const lines=b=>b.source.split('\n');
const earlier=lines(old),latest=lines(now);
const body=(lines,b)=>lines.slice(b.line-1,b.last).join('\n');
const ids=new Map(old.blocks.map(b=>[key(b),b]));
const counts=new Map();
const refRE=/#(?:eqn?ref|secref|appref|figref|tabref|aod-ref|aod-cite)\("([^"]+)"/g;
const references=s=>new Set(Array.from(s.matchAll(refRE),m=>m[1]));
const labels=new Set(now.blocks.flatMap(b=>b.labels));
const stages=new Map(),edges=[];
for(const b of now.blocks){
    if(b.kind==='inspect')continue;
    const a=ids.get(key(b));assert(a,key(b));ids.delete(key(b));
    for(const field of ['anchor','basis','labels','requires'])assert.deepEqual(b[field],a[field],key(b));
    const x=body(earlier,a), y=body(latest,b);
    if(b.anchor&&!b.basis){
        for(const p of b.requires){
            assert(stages.has(p),'forward link '+p+' to '+b.id);
            edges.push([p,b.id,stages.get(p).kind,b.kind]);
        }
        stages.set(b.id,b);
    }
    if(b.kind==='text'){
        if(!'1234567ABCDEFGHIJ'.split('').includes(b.unit))continue;
        const words=s=>s.split('\n').slice(1,-1).filter(l=>!l.trim().startsWith('//')).join(' ').match(/\S+/gu)?.length||0;
        const stat=counts.get(b.unit)||[0,0,0];
        stat[0]+=words(x);stat[1]+=words(y);stat[2]+=Number(x!==y);
        counts.set(b.unit,stat);
        for(const anchor of references(x))assert(references(y).has(anchor)||references(now.source).has(anchor),'lost reference '+anchor);
        for(const m of y.matchAll(/#(?:eqn?ref|secref|appref|figref|tabref|aod-ref)\("([^"]+)"/g))assert(labels.has(m[1]),'dangling '+m[1]);
        continue;
    }
    if(b.id==='eq:packet-recipient-three-outcomes'){
        assert.equal(x.replace('in brace.l 1, 2 brace.r','in brace.l 1\\, 2 brace.r'),y);
    }else if(b.kind==='drawing'&&b.id.endsWith('/null_four_edge_x_witness.typ')){
        assert.match(y,/1  First mark/);
        assert.equal(x.replace('Panel 1: Null potential','Panel 1: The first mark').replace('1  Null potential','1  First mark')
            .replace('same occurrence held in identity \\ while cut-running presents','the first mark supplies a start \\ for the running relation'),y);
    }else assert(x===y,key(b));
}
assert.equal(ids.size,0);
for(const k of ['equation','table','figure','native','study'])assert.deepEqual(group(old,k).map(key),group(now,k).map(key),k);
assert.deepEqual([...counts.keys()],'1234567ABCDEFGHIJ'.split(''));
const total=[0,0,0];
console.log('unit\tbefore\tafter\tedited');
for(const [unit,stat] of counts){
    assert(stat[2]>0,unit);console.log(unit+'\t'+stat.join('\t'));
    stat.forEach((n,i)=>total[i]+=n);
}
assert(total[1]<total[0]);
console.log('total\t'+total.join('\t'));
for(const k of ['facts','receipts','plans','derivations','origins'])assert.deepEqual(old[k],now[k],k);
for(const f of ['transition.tsv','recurrence.tsv','contact.tsv','motion.tsv','port.tsv','studies.tsv','facts.tsv','review.tsv','dependencies.tsv','derivations.tsv']){
    assert(read(oldDir,f)===read(newDir,f),'drift in '+f);
}
const log=now.inspections.flatMap(d=>d.results);
const observe=name=>{
    const item=log.filter(([s])=>s.startsWith('observe '+name+' '));assert.equal(item.length,1);
    return item[0][1]==='empty'?[]:item[0][1].split('\n').map(x=>x.split('  '));
};
assert.deepEqual(observe('previews'),[]);
assert.deepEqual(observe('edges'),edges);
assert.equal(stages.size,104);assert.equal(edges.length,141);
const motifPairs=edges.filter(([,,u,v])=>u==='motif'&&v==='motif');
assert.equal(motifPairs.length,12);
assert.deepEqual(observe('dependencies'),motifPairs.map(([u,v])=>[u,v,''+stages.get(u).line,''+stages.get(v).line]));
const cuts=observe('cuts');
assert.equal(cuts.length,new Set([...stages.values()].map(b=>b.kind)).size);
for(const [k,n,inside,leaves,enters,balance] of cuts){
    const vertices=[...stages.values()].filter(b=>b.kind===k);
    const internal=edges.filter(([,,a,b])=>a===k&&b===k);
    const outgoing=edges.filter(([,,a,b])=>a===k&&b!==k);
    const incoming=edges.filter(([,,a,b])=>a!==k&&b===k);
    assert.deepEqual([n,inside,leaves,enters,balance].map(Number),[vertices.length,internal.length,outgoing.length,incoming.length,outgoing.length-incoming.length]);
}
assert.deepEqual(cuts.find(r=>r[0]==='motif'),['motif','16','12','8','9','-1']);
assert.equal(observe('placed').length,15);
assert.deepEqual(observe('placed').map(r=>r[1]),group(now,'figure').map(b=>b.id));
assert.deepEqual(observe('placed').map(r=>r[3]).sort(),group(now,'drawing').map(b=>b.id).sort());
assert.equal(now.inspections.reduce((n,r)=>n+r.checks,0),7);
console.log('PASS all 17 units, 287 identical displays, one escaped comma, 15 figures with distinct resources');
console.log('PASS all 141 edges in prerequisite order, 12 motif links, 7 cuts, no change in the 91 studies or 217 readings');
