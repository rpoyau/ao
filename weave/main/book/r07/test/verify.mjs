// Offline edition audit. Only the native reader executes a|Ω. This test
// compares published evidence, source spans, table shapes and fixed examples.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync, readdirSync} from 'node:fs';
import {join} from 'node:path';

const [dir,paper='AOD.ao',...extra] = process.argv.slice(2);
assert(dir && !extra.length, 'usage: node main/book/r07/test/verify.mjs OUT [PAPER]');
const read = file => readFileSync(file,'utf8');
const out = file => read(join(dir,file));
const path = 'main/book/r07/', previous = 'main/book/r06/';
const {source,blocks,facts,origins,receipts,reads,derivations} = JSON.parse(out('book.json'));
assert(source === read(paper), 'book source differs from '+paper);
const lines = source.split('\n');
const fields = s => s.trim().split(/\s+/);
const tsv = text => text.replace(/\n$/,'').split('\n').map(row => row.split('\t'));
const sorted = set => [...set].sort();
function compare(file,rows) {
  const actual = tsv(out(file));
  assert.equal(actual.length,rows.length,file);
  rows.forEach((row,i) => assert.deepEqual(actual[i],row.map(String),file+' row '+(i+1)));
  assert(out(file).endsWith('\n'),file);
}

// Derive the missing set from the original study anchors, independently of
// coverage.tsv. Use exact source bytes for all 288 displays, the preamble and shared schema.
const equations = blocks.filter(b => b.kind === 'equation');
const studies = blocks.filter(b => b.kind === 'study');
const links = b => b.labels.flatMap(label => studies.filter(s => s.anchor === label).map(s => s.id));
const unstudied = equations.filter(b => !links(b).length);
assert.deepEqual([equations.length,studies.length,unstudied.length],[288,91,217]);
assert.deepEqual(derivations.map(d => d.id),unstudied.map(b => b.id));
const byId = new Map(derivations.map(d => [d.id,d]));
assert.equal(byId.size,217);
const macros = blocks.filter(b=>b.kind === 'style' && ['typst/preamble.typ','typst/lib/aod_schema.typ'].includes(b.id));
assert.equal(macros.length,2);
const pins = [...equations,...macros].map(b => {
  const record = lines.slice(b.line-1,b.last);
  assert.equal(record[0],b.kind==='style' ? 'style "'+b.id+'" """' : 'equation <'+b.id+'> """');
  assert.equal(record.at(-1),'"""');
  return [b.id,createHash('sha256').update(record.join('\n')+'\n').digest('hex')];
});
const expectedPins = new Map(tsv(read(previous+'bindings.tsv')));
if(blocks.some(b=>b.kind==='inspect'))for(const [key,hash] of tsv(read('main/book/r08/bindings.tsv'))){
  assert(expectedPins.has(key)); expectedPins.set(key,hash);
}
assert.deepEqual([...expectedPins],pins);
compare('equations.tsv',[fields('unit line equation studies'),
  ...equations.map(b => [b.unit,b.line,b.id,links(b).join(',')])]);
assert.equal(out('studies.tsv'),receipts);
for (const [key,text] of Object.entries(reads)) assert.equal(out(key+'.read.tsv'),text,key);
compare('facts.tsv',Object.entries(facts).map(([key,value]) => [key,value,origins[key]]));
const premises = new Map(Object.entries(facts).map(([key,v]) => ['@'+key,v]));
for (const [op,study,key,v] of tsv(receipts)) if (op === 'given') {
  const name = '@'+study+'.'+key;
  assert(!premises.has(name),name);
  premises.set(name,v);
}

const selected = (log,tag) => tsv(reads[log]).filter(([name]) => name === tag).map(row => row.slice(1));
const recurrence = tsv(out('recurrence.tsv')).slice(1);
const transition = tsv(out('transition.tsv')).slice(1);
const folds = out('folds.tsv').trimEnd().split('\n').slice(1).map(row => row.split(','));
const delivery = tsv(out('port.tsv')).filter(([tag]) => tag === 'receipt');
const gates = out('gates.csv').trimEnd().split('\n').slice(1).map(row => row.split(','));
assert.deepEqual([recurrence.length,transition.length,folds.length,delivery.length,gates.length],[2730,681,330,1,11]);
assert.equal(out('ring.ao'),read('manual1/gates/ring.ao'));
compare('screen.tsv',[fields('lowCut highCut offsetA offsetB firstBin finalBin'),fields('0 6 -2 2 -5 5')]);

// Track table and scalar namespaces separately. Only columns shadowing
// outer variables matter here. No selections, joins or folds are executed.
const inputs = new Map();
function table(name,n,cols) { inputs.set(name,{n,cols:fields(cols)}); }
table('receiver',1,'anchor scope owner outerDigit innerDigit');
table('events',transition.length,'k id parent token sign before after tip bip flip path');
table('ancestry',4963,'id ancestor');
table('occurrences',recurrence.length,'k id parent token sign before after tip bip flip start hinge dwell traversals phase previous seal');
table('occurrenceAncestry',30036,'id ancestor');
table('history',selected('returns','history').length,'k id seal previous phase gap opening dwell bip flip');
table('passages',selected('transport','passage').length,'k region id before after departure arrival admitted crossing sweep outward');
table('ends',selected('transport','incidences').length,'k region id vertex side inside across');
for (const [,region] of selected('transport','balance')) table(region,1,'region');
const tips = tsv(out('contact.tips.tsv'));
for (const side of ['leftTips','rightTips']) table(side,tips.filter(([key]) => key===side).length,'row tip span');
table('meeting',selected('measures','meeting').length,'row k left right contacts beatsA beatsB pressure lag attention applied before after');
table('proposals',selected('measures','proposals').length,'map id k leftId rightId endCut vertex returned');
table('operands',folds.length,'map id leftWord rightWord leftAxis rightAxis');
table('foldTimes',folds.length,'map id pressure emitA emitB receiveA receiveB hinge endCut leftOpening rightOpening');
const lifts = out('tower.tsv').trimEnd().split('\n').filter(s=>s.startsWith('map=')).map(row=>{
  const attrs = Object.fromEntries(fields(row).map(pair=>pair.split('=')));
  return ['lifts',attrs.map,attrs.from,attrs.to,attrs.outer];
});
assert.equal(lifts.length,3);
compare('tower.maps.tsv',lifts);
table('towerMaps',lifts.length,'map ownerA ownerB outer');
const bench = tsv(out('port.tsv')).filter(([tag])=>tag==='bench');
assert.deepEqual(bench,[fields('bench 6 3 21 1')]);
table('bench',bench.length,'cost horizon alternatives delivered');
table('upperRows',selected('measures','upperRows').length,'map k attempts closed open');
table('delivery',delivery.length,'issued received amount branch pressure postCut sender recipient firstCut endCut route post boundary digest');
table('gates',gates.length,'bin single independent cross coupled');
table('screen',1,'lowCut highCut offsetA offsetB firstBin finalBin');

const dependencies = [['source','equation']];
const scopes = fields('origin wave flux shed spectral observer appendix');
const files = scopes.map(k => k+'.ao').sort();
assert.deepEqual(readdirSync(join(dir,'plans')).sort(),files);
assert.deepEqual(readdirSync(path).filter(k => k.endsWith('.ao')).sort(),files);
// Parse the original plans again from source, without trusting an R06 count
// or an R07 label. Track both namespaces in statement order. For the new
// edition also check all rows and receipts against the resulting dependency DAG.
function inspectPlans(folder,checkBook) {
  const reach = new Map();
  for (const scope of scopes) {
    const plan = read(folder+scope+'.ao');
    if (checkBook) assert(out('plans/'+scope+'.ao') === plan,scope+' plan');
    const rows = plan.split('\n').map(s => s.trim()).filter(s => s && !s.startsWith('//'));
    assert.equal(rows.shift(),'scope '+scope);
    assert.equal(rows.pop(),'end');
    const tables = new Map(inputs), terms = new Map();
    while (rows.length) {
      const head = rows.shift();
      const [,id,basis] = head.match(/^derive <([^>]+)> as (definition|native|identity|conditional|model)$/);
      const d = byId.get(id);
      assert(d && !reach.has(id),id);
      const meta = rows.splice(0,3);
      const end = rows.indexOf('end');
      assert(end>0,id);
      const statements = rows.splice(0,end);
      assert.equal(rows.shift(),'end',id);
      if (checkBook) {
        assert.deepEqual([d.scope,d.basis],[scope,basis],id);
        for (const [i,key] of ['name','premise','limit'].entries()) {
          assert(d[key].trim() && meta[i] === key+' "'+d[key]+'"',id+' '+key);
        }
        assert.equal(d.code,[head,...[...meta,...statements].map(s => '  '+s),'end',''].join('\n'),id);
        assert.deepEqual(d.results.map(r => r[0]),statements,id);
      }
      const uses = new Set(), sources = new Set();
      function prior(key) {
        if (key === id) return;
        assert(reach.has(key),id+' depends on '+key);
        uses.add(key);
      }
      function lookup(name) {
        const t = tables.get(name);
        assert(t,id+' table '+name);
        if (t.owner) prior(t.owner);
        else sources.add(name);
        return t;
      }
      function refs(text,cols=[]) {
        for (const key of text.match(/[A-Za-z][A-Za-z0-9]*/g) ?? []) {
          if (!cols.includes(key) && terms.has(key)) prior(terms.get(key));
        }
      }
      let checks = 0;
      for (const pair of checkBook ? d.results : statements.map(line=>[line])) {
        const [line,v] = pair;
        const [op,key,...args] = fields(line);
        const rhs = line.includes(' = ') ? line.slice(line.indexOf(' = ')+3) : line.slice(op.length+1);
        const label = id+' '+line;
        if (checkBook) assert(pair.length===2 && typeof v==='string' && v.trim().length,label);
        if (op === 'check' || op === 'require') {
          refs(rhs);
          if (checkBook) assert.equal(v,'pass',label);
          checks++;
          continue;
        }
        if (op === 'verify' || op === 'observe') {
          const {n,cols} = lookup(key);
          if (op === 'verify') {
            refs(args.join(' '),cols);
            if (!checkBook) continue;
            assert(n>0,label);
            assert.equal(v,'pass · '+n+' rows',label);
            checks++;
          } else {
            assert(args.every(col => cols.includes(col)),label);
            if (!checkBook) continue;
            const values = v === 'empty' ? [] : v.split('\n');
            assert.equal(values.length,n,label);
            for (const row of values) assert.equal(row.split('  ').length,args.length,label);
          }
          continue;
        }
        if (op === 'empty') {
          assert.equal(v,'0 rows',label);
          assert(!tables.has(key) && args.length,label);
          const cols = args.map(a=>a.split(':')[0]);
          assert.equal(new Set(cols).size,cols.length,label);
          tables.set(key,{owner:id,n:0,cols});
          continue;
        }
        if (op === 'relation') {
          const [left,method,...ops] = fields(rhs);
          const t = lookup(left);
          const n = checkBook ? Number(v.match(/^(0|[1-9]\d*) rows$/)[1]) : undefined;
          let cols = [...t.cols];
          if (['matching','link','zeroLink','pairs','cross'].includes(method)) {
            const other = lookup(ops[0]);
            if (method==='cross') assert.equal(n,t.n*other.n,label);
            if (method !== 'matching') cols.push(...ops.slice(ops.indexOf('take')+1).map(c => c.split('=')[0]));
          } else if (method === 'subsets') {
            assert.equal(ops[0],'by',label);
            assert.equal(ops.at(-3),'as',label);
            assert(ops.slice(1,-3).every(name=>t.cols.includes(name)),label);
            cols.push(...ops.slice(-2));
            assert(n>=t.n,label);
          } else if (method === 'fold') {
            const first = ops.findIndex(k => k==='count' || k==='sum');
            cols = [...ops.slice(1,first),...ops.filter((k,i) => ops[i-1] === 'as')];
          } else if (method === 'calc') {
            refs(ops.slice(2).join(' '),cols);
            cols.push(ops[0]);
          } else if (method === 'mark') cols.push(ops[2]);
          else if (method === 'where') {
            for (const token of ops) if (token.includes('.')) lookup(token.split('.')[0]);
          } else assert.equal(method,'first',label);
          if (checkBook) {
            if (method==='first') assert.equal(n,1,label);
            else if (['where','matching','fold'].includes(method)) assert(n<=t.n,label);
            else if (!['pairs','cross','subsets'].includes(method)) assert.equal(n,t.n,label);
          }
          assert(!tables.has(key),label);
          tables.set(key,{owner:id,n,cols});
          continue;
        }
        if (op === 'pick' || op === 'fact') {
          if (rhs.startsWith('count ')) {
            const {n} = lookup(rhs.slice(6));
            if (checkBook) assert.equal(v,String(n),label);
          } else {
            const [table,col] = rhs.split('.');
            const t = lookup(table);
            assert((!checkBook || t.n===1) && t.cols.includes(col),label);
          }
        } else if (op === 'given') {
          if (rhs.startsWith('@')) {
            sources.add(rhs);
            assert(premises.has(rhs),label);
            if (checkBook) assert.equal(v,premises.get(rhs),label);
          } else if (checkBook && rhs.startsWith('{')) {
            assert.equal(v,'{'+rhs.slice(1,-1).split(', ').sort().join(', ')+'}',label);
          } else if (checkBook) assert.equal(v,rhs,label);
        } else if (op === 'symbol') {
          if (checkBook) assert.equal(v,'formal '+[key,...args].join(', '),label);
        } else {
          assert(['part','record','without','select','arity','calc'].includes(op),label);
          refs(rhs);
        }
        for (const name of op==='symbol' ? [key,...args] : [key]) {
          assert(!terms.has(name),label);
          terms.set(name,id);
        }
      }
      if (checkBook) {
        assert(checks>0,id);
        assert.equal(d.checks,checks,id);
        assert.deepEqual(d.sources,sorted(sources),id+' inputs');
        assert.deepEqual(d.uses,sorted(uses),id+' prerequisites');
        for (const ref of sorted(uses)) dependencies.push([ref,id]);
      }
      const tags = [...sources].map(s=>s.includes('.') ? 'given' : 'observed');
      for (const ref of uses) tags.push(reach.get(ref));
      const kind = tags.includes('observed') ? 'observed' : tags.includes('given') ? 'given' : 'local';
      if (basis === 'native') assert.equal(kind,'observed',id);
      reach.set(id,kind);
    }
  }
  assert.equal(reach.size,byId.size);
  return reach;
}
const before = inspectPlans(previous,false);
const after = inspectPlans(path,true);
const targeted = new Map([...before].filter(([,v])=>v!=='observed'));
const [header,...rows] = tsv(read(path+'targets.tsv'));
assert.deepEqual(header,['equation','prior']);
assert.equal(rows.length,32);
assert.deepEqual(rows.map(row=>row.length),Array(32).fill(2));
assert.deepEqual(new Map(rows),targeted);
assert.equal(targeted.size,32);
assert.equal([...targeted.values()].filter(x=>x==='given').length,15);
assert.equal([...targeted.values()].filter(x=>x==='local').length,17);
for (const d of derivations) {
  assert.equal(d.prior,targeted.get(d.id) ?? '',d.id+' R06 ancestry');
  assert.equal(d.reach,after.get(d.id),d.id+' R07 ancestry');
}
compare('review.tsv',[fields('equation prior reach basis checks name limit'),
  ...derivations.filter(d=>targeted.has(d.id)).map(d =>
    [d.id,targeted.get(d.id),after.get(d.id),d.basis,d.checks,d.name,d.limit])]);
compare('dependencies.tsv',dependencies);
const coverage = [fields('unit line equation kind binding basis checks sources uses name')];
for (const b of equations) {
  const d = byId.get(b.id);
  coverage.push([b.unit,b.line,b.id,...(d ?
    ['derive',d.scope,d.basis,d.checks,d.sources.join(','),d.uses.join(','),d.name] :
    ['study',links(b).join(','),'','','','',''])]);
}
compare('coverage.tsv',coverage);
const checks = derivations.reduce((n,d) => n+d.checks,0);
compare('coverage-counts.tsv',[
  ['studied',71],['derived',217],['checks',checks],
  ...sorted(new Set(derivations.map(d => d.basis))).map(k => [k,derivations.filter(d => d.basis===k).length]),
]);
const ledger = derivations.flatMap(d => d.results.map(([s,v],i) => [d.id,i+1,s,v.replaceAll('\n','\\n')]));
compare('derivations.tsv',[fields('equation step operation value'),...ledger]);
console.log('PASS 288 equations, 71 prior bindings, 217 derivations, '+checks+' checks, '+ledger.length+' steps and '+(dependencies.length-1)+' dependency links');

// Pin independent control readings, including signs, multiplicities and
// nontrivial rationals. Observations below retain the occurrence namespace.
function result(id,key,observe=false) {
  const pairs = byId.get(id).results.filter(([s]) => observe ?
    s.startsWith('observe '+key+' ') : /^\w+ \w+ = /.test(s) && fields(s)[1]===key);
  assert.equal(pairs.length,1,id+' '+key);
  return pairs[0][1];
}
function expect(id,values) {
  for (const [key,value] of Object.entries(values)) assert.equal(result(id,key),String(value),id+' '+key);
}
const observed = (id,key) => result(id,key,true).split('\n').map(row => row.split('  '));
const example = (id,key,...rows) => assert.deepEqual(observed(id,key),rows.map(fields),id+' '+key);
const occurrences = new Map(recurrence.map(r => ['recurrence/'+r[4],r]));
assert.equal(occurrences.size,recurrence.length);
const history = selected('returns','history');
assert.deepEqual(history.map(([k,id]) => [k,id]),['3 225','7 3306429','12 532503831183'].map(fields));
const certified = history.map(([k,id,seal,,phase,,,,bip]) => {
  const row = occurrences.get('recurrence/'+id);
  assert.deepEqual([row[3],row[11],row[12],row[14],row[17]],[k,'1',bip,seal,phase]);
  return ['recurrence/'+id,'recurrence/'+seal,k,phase,bip];
});
assert.deepEqual(observed('eq:complete-wave-state','history'),certified);
example('eq:hinge-triad','roles','transition/1 transition/20 2 5');
expect('eq:cycle-rd-accessor',{modelDuration:9,comparedDuration:41});
expect('eq:hinge-saturation',{emptyCount:0,preservedCount:68,restrictedCount:198});
expect('eq:cadence-ratio',{beatsI:1,beatsJ:2,ratioIJ:'1/2',ratioJI:2});
for (const side of ['left','right']) {
  const rows = tips.filter(([key,row]) => key===side+'Tips' && row==='1').map(row => row.slice(1));
  assert.deepEqual(observed('eq:cadence-ratio',side+'Closures'),rows);
}
example('equation:4:21','answeredLater','3 10 1 0 -1 -1','4 10 1 0 1 1');
expect('eq:closure-residual',{lowResidual:3,highResidual:-3});
expect('eq:shedding-excess',{lowSurplus:3,highSurplus:0,highDeficit:3});
expect('eq:shed-continuation-witness',{issue:4,arrival:5,sent:3,seal:'Id[delivery/'+delivery[0].at(-1)+']'});
expect('eq:fusion-closure',{pairedCount:330,sealedCount:166,openCount:164});
example('eq:awareness-carriage','chosen','folds/0 folds/193 3 folds/93 folds/123 9 0 1');
assert.deepEqual(folds.filter(([id,map]) => id==='193' && map==='0').map(row => [2,4,5,6,7,20,21,22].map(i => row[i])),
  [fields('3 93 123 +1/H/-1 -1/H/+1 9 0 9')]);
console.log('PASS distinct histories, return seals, contact and response cuts, delivery, inner operands and outer return');

// The §5 audit and the observation law use the same moving window.
const audit = observed('eq:stokes-audit-sums','twoReads');
assert.deepEqual(audit,selected('transport','balance').map(row => [0,1,3,4,7,8].map(i => row[i])));
assert.deepEqual(audit.find(row => row[1]==='moving'),fields('3 moving 6 6 -1 7'));
example('eq:stokes-audit-internal','pairedAudit','3 core 14 7 0','3 exterior 16 8 0','3 moving 14 7 0','3 system 42 21 0');
expect('eq:stokes-audit-residual',{omitted:1,totalDivergence:6,measuredCut:6,incomplete:5,defectAfterOmission:1});
example('eq:sadar-operator-beat-coupling','values','9 1 2 1 2 9 -9 -9','9 2 2 2 1 9 9 9');
expect('eq:awareness-operative-set',{shortCount:0,longCount:1,error:0});
expect('eq:awareness-operative-set',{shortFamily:'Family()',longFamily:result('eq:awareness-state-factorization','kept')});
expect('eq:operative-source-removal',{bothActive:result('eq:operative-source-removal','family')});
expect('eq:operative-source-removal',{aEffect:'3/2',bEffect:'-3/2',active:2});
expect('eq:m3-finite-law',{mass:21,xSum:6,ySum:-1,xxSum:6,xySum:0,yySum:3,outward:7,
  mx:'2/7',my:'-1/21',vx:'10/49',cov:'2/147',vy:'62/441'});
example('eq:m3-finite-law','centered','3 30/7 2/7 62/21 20/3');
expect('eq:m3-observation-map',{offset:'1/4',turnsA:'19/12',turnsB:'11/4',restoredCount:2});
expect('eq:m3-cs133-tau-interface',{duration:'1/1532105295',rate:'9703333535/4',reverse:'-9703333535/4',
  theta:'19/12*tau',angular:'9703333535/4*tau'});
console.log('PASS four boundary audits, omitted outlet, opposite channels, removal trials, covariance and calibrated examples');

// Compare all eleven bins against fixed ring controls. Retain empty pairs,
// signed contributions and their individual bin keys even at equal values.
const fixture = [
  '-5 4 8 0 8','-4 9 18 -8 10','-3 16 32 -12 20','-2 25 50 8 58','-1 31 62 18 80',
  '0 35 70 26 96','1 31 62 18 80','2 25 50 8 58','3 16 32 -12 20','4 9 18 -8 10','5 4 8 0 8',
].map(fields);
assert.deepEqual(gates,fixture);
assert.equal(out('gates.csv').split('\n')[0],'bin,single,independent,cross,coupled');
const bins = (id,key) => observed(id,key).sort(([a],[b]) => Number(a)-Number(b));
assert.deepEqual(bins('eq:frg-gate-contribution','singleRead').map(([k,,,v,a]) => [k,v,a]),
  fixture.map(([k,s]) => [k,s,s]));
const counts = fields('0 5 12 21 24 25 24 21 12 5 0');
assert.deepEqual(bins('eq:frg-cross-return-contribution','pairedCheck'),fixture.map(([k,,,q],i) => [k,counts[i],q,q]));
assert.deepEqual(bins('eq:frg-recurrent-ring-value','totalRead'),fixture.map(([k,,b,q,v]) => [k,b,q,v]));
expect('eq:frg-return-relation',{candidatePairs:4,selectedPairs:1,returnFrom:4,returnTo:2});
expect('eq:frg-adjacent-only-condition',{keptNeighbors:0});
expect('eq:frg-value-map',{totalMass:448,moment:0});
const samples = observed('eq:fourier-transform','samples');
assert.deepEqual(samples,[
  '0 9 recurrence/400078009 1 0','1 10 recurrence/4400858108 0 0',
  '2 11 recurrence/48409439198 0 0','3 12 recurrence/532503831183 -1 1',
].map(fields));
for (const [i,[,k,id,,bip]] of samples.entries()) {
  const row = occurrences.get(id);
  assert.deepEqual([row[3],row[6],row[12]],[k,['+1','0_H','0_D','-1'][i],bip]);
  if (i) assert.equal('recurrence/'+row[5],samples[i-1][2],id);
}
const spectrum = observed('eq:fourier-transform','spectrum');
assert.deepEqual(spectrum.map(row => row.slice(0,3)),['0 0 1/4','1 0 -1/4','2 1/2 -1/4','3 1/2 1/4'].map(fields));
assert.deepEqual(spectrum[1].slice(3),['1/4*ar + 1/4*bi - 1/4*cr - 1/4*di','1/4*ai - 1/4*br - 1/4*ci + 1/4*dr']);
assert.deepEqual(observed('eq:fourier-inversion','recovery'),samples.map(([g,,id,x,y]) => [g,id,x,y]));
expect('eq:fourier-orthogonality',{modesChecked:16,positionsChecked:16});
example('eq:fourier-recurrence-support','annihilator','0 1 0','2 1 0');
expect('eq:fourier-product-factorization',{evaluatedModes:4});
console.log('PASS independent and coupled ring bins, signed cross returns, four spectral modes and recovery of each occurrence');

// Every crown carries an attached family. A later return in the unresolved
// family must not be counted as a return on the earlier cut.
const family = observed('equation:C:01','family');
assert.deepEqual(sorted(family.map(row => row[0])),sorted(recurrence.filter(r => r[3]==='4').map(r => 'recurrence/'+r[4])));
for (const [id,parent,token,tip] of family) {
  const row = occurrences.get(id);
  assert.deepEqual(['recurrence/'+row[5],row[6],row[11]],[parent,token,tip]);
}
example('equation:C:03','projection','3 recurrence/221 1','3 recurrence/225 1','3 recurrence/230 3');
expect('equation:C:04',{alphaCount:1});
expect('equation:C:05',{omegaCount:1});
expect('equation:C:06',{unresolvedCount:3,laterCount:1});
expect('equation:C:07',{population:5,advantage:0});
example('equation:C:12','alphaRetained','recurrence/2440 recurrence/221');
example('equation:C:13','omegaExcluded','recurrence/2484 recurrence/225');
expect('equation:C:14',{retainedTotal:1,retainedAdvantage:1});
expect('equation:C:16',{populationRead:5,burdenSum:18,signedSum:0,meanBurden:'18/5'});
expect('equation:H:03',{fullSupport:4,visibleSupport:3,hingeTime:1,waitingTime:1});
expect('app:rd:eq:single-hinge-return',{reflected:137,repeatedHinge:138});
expect('equation:I:04',{freeWords:531441,admitted:1365});
expect('equation:J:01',{clip:12,overhang:125});
console.log('PASS crown multiplicities, retention, temporal burden, cropped support, path counts and clipping');

// All 32 target readings have controls. The local cases are allowed to
// inspect the empty schema and its products, with no observed ancestors.
const baseline = ['equation:Title:02','eq:null-axiom','eq:null-presentation'];
assert.deepEqual(sorted([...after.keys()].filter(id=>after.get(id)!=='observed')),sorted(baseline));
for (const id of baseline) {
  const d=byId.get(id);
  assert.equal(d.basis,'definition',id);
  assert.deepEqual(d.sources,[],id);
  assert(d.uses.every(up=>baseline.includes(up)),id);
}
expect('equation:Title:02',{distinctions:0,nullName:'Null()',slots:0});
expect('eq:null-axiom',{orderedPairs:0,x:'Null()',unbounded:'Null()',chiLabel:'Null()'});
expect('eq:null-presentation',{orderedTriples:0,collapse:'Null()'});
example('equation:Title:01','titleEnd','recurrence/1 recurrence/20 recurrence/225 1');
expect('equation:Title:01',{alpha:1,mu:'Token[0_H]',omega:-1});
const siblings = observed('eq:cut-running-form','runningPeers');
assert.equal(siblings.length,2);
for (const [k,id,parent,token,site,tip] of siblings) {
  const r = occurrences.get(id);
  assert.deepEqual([k,parent,token,site,tip],[r[3],'recurrence/'+r[5],r[6],r[8],r[11]]);
}
assert.deepEqual(sorted(siblings.map(r=>r[5])),['0','1']);
expect('eq:support-expression',{orderA:1,directionsA:2,orderB:2,directionsB:4,otherOrder:1});
expect('equation:3:19',{aFirst:1,aLast:-1,oFirst:-1,oLast:1,
  aHinge:'Id[recurrence/300584]',oHinge:'Id[recurrence/300628]'});
expect('eq:single-hinge-symmetric-fixture',{reducedWords:177,longerWords:196});
console.log('PASS empty domain, distinct return evidence, branch and hinge order and dwell-bearing words');

const weighted = observed('eq:path-history-compression','weighted');
const split = observed('eq:duration-overhang','split');
assert.equal(weighted.length,10);
assert.deepEqual(weighted.map(r=>r[0]),split.map(r=>r[0]));
for (const [i,[id,start,k]] of weighted.entries()) {
  const r=occurrences.get(id);
  assert.deepEqual([k,start,split[i][1],split[i][2]],[r[3],'recurrence/'+r[9],r[3],r[15]]);
}
expect('eq:path-history-compression',{pathCount:10,totalLoad:180,weightedMean:6,directPressure:33});
expect('eq:raw-capacity-crossing-count',{stepCount:12,pathStepsCount:60,cutsCrossed:6,signedCrossings:-4});
expect('eq:magnitude-current',{hingeWaits:1,dwellWaits:5,visibleMagnitude:36,visibleSigned:-12});
expect('equation:5:43',{used:7,unused:2,shortPressure:21,beyond:6});
example('equation:5:45','fluxDelta','9 1 2 9 2 18');
expect('eq:duration-overhang',{horizon:7,suffixCount:2});
example('eq:cluster-chiral-parity-split','earliest','folds/193 +1/H/-1 -1/H/+1 1 -1 9');
expect('eq:cluster-chiral-parity-split',{signedPair:0,heldPair:18});
expect('equation:5:55',{declaredCost:6,portBudget:3,portRemainder:0});
example('equation:5:56','exoByCut','1 4 exo/E2 3');
expect('equation:5:59',{lowerCut:6,upperCut:8});
expect('eq:packet-recipient-three-outcomes',{countedAmount:3,mapped:'183/280',offResonance:'183/140'});
expect('equation:5:72',{faster:2,slower:1,requiredRatio:8});
example('eq:fusion-rung-residual','outcomes','3 9 -15 166');
example('eq:fusion-rung-shedding-surplus','tariff','3 0 0 166');
example('eq:link-closure-ladder','viaBoth','tower/2 tower/4 tower/5 tower/6 tower/0 tower/1');
expect('eq:link-closure-ladder',{sharedMiddle:0});
const union = observed('equation:5:106','unionFlags');
assert.equal(union.length,2);
for (const [k,left,right,...flags] of union) {
  assert.deepEqual(flags,['1','1','1']);
  assert(selected('measures','meeting').some(([,cut,l,r])=>k===cut && left===l && right===r));
}
console.log('PASS histories, pending capacities, two conversions, signed openings, certified fold times and distinct tower inputs');

expect('equation:B:01',{north:'Vertex[0001]',east:'Vertex[0011]',south:'Vertex[0111]',west:'Vertex[0101]'});
expect('equation:B:02',{alternativeEast:'Vertex[0101]',alternativeWest:'Vertex[0011]'});
expect('equation:B:03',{copies:4,trion:3,expanded:12});
expect('equation:B:04',{trioCopies:3,monon:1,pairCount:2});
expect('equation:B:05',{sizeA:9,sizeB:12});
expect('equation:B:06',{hexonWidth:6,oneSide:3});
expect('app:rd:eq:path-support',{firstLetters:4,secondLetters:16,thirdLetters:64,constrained:36,shell:4});
expect('app:rd:eq:single-hinge-return',{reflectedWords:64,returnBranch:68,oneHinge:1});
console.log('PASS oriented square, ordered multiplicities, free and constrained support and retained hinge');

// This is a measure of where an input can be traced. It does not certify
// a model, justify an assignment or require any new axioms to get a higher count.
for (const prior of ['given','local']) {
  const ids = [...targeted.keys()].filter(id=>targeted.get(id)===prior);
  const groups = ['observed','given','local'].map(k => ids.filter(id=>after.get(id)===k).length+' '+k);
  console.log('PASS R06 '+prior+' '+ids.length+' rechecked independently, R07 '+groups.join(', '));
}
