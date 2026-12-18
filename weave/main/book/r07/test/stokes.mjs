// Check the source and scale of each reported rational against the original
// occurrence counts. The native plan computes the p,P and flux expressions.
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import assert from 'node:assert/strict';
const dir=process.argv[2];
const read=file=>readFileSync(join(dir,file),'utf8');
const events=read('transition.tsv').trimEnd().split('\n').slice(1).map(line=>line.split('\t'));
const selected=JSON.parse(read('book.json')).derivations.find(d=>d.id==='eq:afc-stokes-used');
const rows=name=>selected.results.find(([cmd])=>cmd.startsWith('observe '+name+' '))[1].split('\n').map(line=>line.split('  '));
const check=(val,n,d=1)=>{
  const [a,b='1']=val.split('/');
  assert(BigInt(b)>0n);
  assert.equal(BigInt(a)*BigInt(d),BigInt(n)*BigInt(b),val+' vs '+n+'/'+d);
};
const groups=rows('populations'),flows=rows('flux'),cuts=rows('regions'),ledger=rows('agreements');
assert.deepEqual(rows('excluded'),[['1','1','1'],['2','1','2'],['3','2','6']]);
assert.deepEqual(groups.map(r=>r[0]),['4','5','6','7','8']);
assert.equal(flows.length,45);
assert.equal(ledger.length,40);
assert.equal(cuts.length,120);
let checked=0,nonzero=0;
for(const [k,size,n] of groups){
  const source=events.filter(r=>r[0]===k), V=[...new Set(source.map(r=>r[4]))];
  assert.equal(+size,V.length);
  assert.equal(+n,2**V.length);
  assert(source.every(r=>V.includes(r[5])));
  for(const i of V){
    const departures=source.filter(r=>r[4]===i);
    for(const j of V){
      const pair=flows.filter(r=>r[0]===k&&r[1]===i&&r[2]===j);
      assert.equal(pair.length,1);
      const [,,,count,p,P,joint,phi]=pair[0];
      const there=departures.filter(r=>r[5]===j).length;
      const back=source.filter(r=>r[4]===j&&r[5]===i).length;
      assert.equal(+count,there);
      check(p,departures.length,source.length);
      check(P,there,departures.length);
      check(joint,there,source.length);
      check(phi,there-back,source.length);
    }
  }
  const seen=new Set();
  for(const [t,c,m,volume,inner,outer] of ledger.filter(r=>r[0]===k)){
    const entries=cuts.filter(r=>r[0]===t&&r[1]===c);
    assert.deepEqual(entries.map(r=>r[2]).sort(),V.slice().sort());
    assert(entries.every(r=>['0','1'].includes(r[3])));
    const inR=new Set(entries.filter(r=>r[3]==='1').map(r=>r[2]));
    assert.equal(inR.size,+m);
    const signature=V.map(v=>Number(inR.has(v))).join('');
    assert(!seen.has(signature));
    seen.add(signature);
    // Direct endpoint loss, with no joins or construction of a kernel.
    const loss=source.filter(r=>inR.has(r[4])).length-source.filter(r=>inR.has(r[5])).length;
    check(volume,loss,source.length);
    check(outer,loss,source.length);
    assert.equal(inner,'0');
    if(loss)nonzero++;
    checked++;
  }
  assert.equal(seen.size,+n);
}
assert.equal(checked,40);
assert.equal(nonzero,24);
assert.deepEqual(ledger.find(r=>r[0]==='8'&&r[1]==='1'),['8','1','1','-1/11','0','-1/11']);
console.log('PASS 45 directed masses, 40 distinct cut tests, 24 nonzero balances and all 10 empty or whole regions');

// A second memory is uniform over source sites on the same kernel.
// Check exact ratios by a common denominator on each raw source row.
const alternative=rows('reversedMemory');
assert.equal(alternative.length,ledger.length);
let changed=0,flipped=0;
for (const [k,c,original,flat,edge] of alternative) {
  const match=ledger.filter(row=>row[0]===k && row[1]===c);
  assert.equal(match.length,1);
  assert.equal(original,match[0][3]);
  assert.equal(flat,edge);
  const members=cuts.filter(r=>r[0]===k&&r[1]===c);
  const inside=new Set(members.filter(r=>r[3]==='1').map(r=>r[2]));
  let numerator=0n, denominator=1n;
  for(const [,,site] of members){
    const outgoing=events.filter(row=>row[0]===k&&row[4]===site);
    const exits=outgoing.filter(row=>!inside.has(row[5])).length;
    const balance=inside.has(site)?exits:exits-outgoing.length;
    numerator=numerator*BigInt(outgoing.length)+denominator*BigInt(balance);
    denominator*=BigInt(outgoing.length);
  }
  check(flat,numerator,denominator*BigInt(members.length));
  if(flat!==original)changed++;
  if(numerator*BigInt(original.split('/')[0])<0n)flipped++;
}
assert.deepEqual([changed,flipped],[28,16]);
assert.deepEqual(alternative.find(r=>r[0]==='8'&&r[1]==='1'),['8','1','-1/11','163/7740','163/7740']);
console.log('PASS same P, two normalized memories, 28 changed cut balances and 16 sign reversals');
