// Independent test of the observer using the two membership sets in §5.
// The published totals are not inputs to the executable reading.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
const read=name=>readFileSync(join(process.argv[2],name),'utf8');
const data=JSON.parse(read('book.json')),lines=s=>s.trimEnd().split('\n').map(l=>l.split('\t'));
assert.equal(data.reads.transport,read("transport.read.tsv"));
assert.equal(data.plans.transport,readFileSync("main/book/r05/transport.ao","utf8"));
const rows=lines(data.reads.transport), table=name=>rows.filter(r=>r[0]===name).map(r=>r.slice(1));
const masks=new Map();
for(const l of read('motion.ao').split('\n')) {
    const m=l.match(/^(?:region|move) (\w+) \{([01,]+)\}(?: -> \{([01,]+)\})?$/);
    if(m)masks.set(m[1],[new Set(m[2].split(',')),new Set((m[3]??m[2]).split(','))]);
}
assert.equal(masks.size,4);
const events=lines(read('motion.prefixes.tsv')).slice(1);
const terminal=Math.max(...events.map(([k])=>+k)),edges=events.filter(([k])=>+k===terminal);
assert.equal(edges.length,21);
const expectedEnds=[],expectedMoves=[],expectedSums=[];
for(const [region,[old,now]] of masks){
    let crossing=0,sweep=0,outward=0,div=0,boundary=0,cancel=0;
    for(const [k,id,,,from,to] of edges){
        const [x,y,z]=[+old.has(from),+old.has(to),+now.has(to)];
        for (const [v,side,inside,across] of [[from,1,x,1-y],[to,-1,y,1-x]]){
            expectedEnds.push([k,region,id,v,side,inside,across]);
            if(inside){
                div+=side;
                if(across)boundary+=side;else cancel+=side;
            }
        }
        crossing+=x-y; sweep+=z-y; outward+=x-z;
        expectedMoves.push([k,region,id,from,to,x,y,z,x-y,z-y,x-z]);
    }
    expectedSums.push([terminal,region,edges.length,div,boundary,cancel,crossing,sweep,outward]);
}
const sort=items=>items.map(r=>r.join('\t')).sort();
for(const [label,expected] of [['incidences',expectedEnds],['passage',expectedMoves],['balance',expectedSums]])
    assert.deepEqual(sort(table(label)),sort(expected),label);
assert.deepEqual(table("passage").filter(r=>r[1]==="moving"&&+r[9]).map(r=>[r[2],+r[9]]).sort(),[['155',1],['221',-1],['225',-1]]);
assert.equal(data.facts.movingOutward,'7');
assert.equal(data.facts.movingSweep,'-1');
assert.equal(data.facts.movingCross,'6');
assert.equal(data.facts.movingExterior,'-7');
console.log("PASS §5 named sets, 168 endpoints, 84 passages and four balances. Swept events 155 (+1), 221 (−1), 225 (−1).");
