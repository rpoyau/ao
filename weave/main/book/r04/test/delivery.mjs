// Compare captures to the independent CLI summary of the existing frontier.
// A matching token prefix is evidence for comparison only. Neither owner's
// commitment IDs, clock nor pressure are imported into the other scope.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
const [bin,out,states]=process.argv.slice(2);
const kit='main/book/r04', fixture=kit+'/port.ao', plan=kit+'/emissions.ao';
const run=(...args)=>execFileSync(bin,args,{encoding:'utf8',maxBuffer:8*1024*1024});
const main=JSON.parse(readFileSync(join(out,'section4.json'),'utf8'));
const base=main.atlas.split('bench\t')[0];
const labels=main.feed.split('\n').map(r=>r.split('\t')).filter(r=>r[0]==='event');
const byID=new Map(labels.map(r=>[r[2],r]));
const pathOf=e=>e[3]==='0'?e[4]:pathOf(byID.get(e[3]))+','+e[4];
const state=['--state',join(states,'section4.aor'),'31:4'];
const data=(...args)=>JSON.parse(run('jitui','data',kit+'/atlas.ao',...args,...state));
const plain=data();
assert.equal(plain.feed,main.feed);
assert.equal(plain.atlas,base);
for(const [tag,file,site,depth,cost] of [
    ['port',fixture,'seeds',3,6],['covered',fixture,'seeds',3,9],
    ['unbound',fixture,'seeds',3,'unbound'],['dwell',fixture,'seeds',4,9],
    ['longer',fixture,'seeds',5,12],['slit','ao/fixtures/binding/slit.ao','/incident/current',3,6]]){
    const args=[file,site,String(depth)];
    const summary=cost==='unbound'?run('support',...args):run('probe',...args,String(cost));
    const capture=run('delivery',...args,String(cost));
    const tsv=join(out,tag+'.tsv');
    if(tag==='port')assert.equal(capture,readFileSync(tsv,'utf8'));
    else writeFileSync(tsv,capture);
    const atlas=data('--receipts',tsv,plan);
    assert.equal(atlas.feed,main.feed);
    assert(atlas.atlas.startsWith(base+capture));
    const [header,...receipts]=capture.trimEnd().split('\n').map(line=>line.split('\t'));
    const [,total,delivered]=summary.match(/terminal_histories=(\d+) with_receipts=(\d+)/);
    assert.deepEqual(header,['bench',String(cost),String(depth),total,delivered]);
    assert.equal(receipts.length,+delivered);
    const index=new Set(),counts=new Map(),perTarget=new Map();
    for(const row of receipts){
        assert.equal(row.length,18);
        const [key,branch,first,end,issue,receive,channel,target,p,x,post,v,w,boundary,sender,hinge,tokens,digest]=row;
        assert.equal(key,'receipt');assert(!index.has(branch));index.add(branch);
        assert.equal(+end,depth);assert.equal(+issue,depth+1);
        assert.equal(post,issue);assert(+receive>+issue);assert.notEqual(sender,target);
        assert.equal(channel,'exo/E2');assert.match(digest,/^[0-9a-f]{16}$/);
        assert.equal(+p,3*(depth-Number(first)+1));assert.equal(+x,+p-cost);
        assert(+x>0&&+first<+hinge&&+hinge<depth&&boundary);
        assert.match(v,/^[01]{4}$/);assert.match(w,/^[01]{4}$/);
        const recipient=[issue,receive,target].join('\t');
        const [n,amount]=counts.get(recipient)||[0,0];
        counts.set(recipient,[n+1,amount+Number(x)]);
        perTarget.set(target,(perTarget.get(target)||0)+1);
        if(tag==='port'){
            const matched=labels.filter(e=>pathOf(e)===tokens);
            assert.equal(matched.length,1);assert.equal(matched[0][7],'1');
            const different=labels.find(e=>e[3]===matched[0][3]&&e[6]===matched[0][6]&&e[7]==='0');
            assert(different);
            console.log('Same prefix as §4 event',matched[0][2],'but separate scopes. Same-endpoint non-tip',different[2]);
        }
    }
    const published=atlas.atlas.slice((base+capture).length);
    assert.equal(published,[...counts].sort().map(([key,[n,x]])=>['emission',key,n,x].join('\t')+'\n').join(''));
    for(const [target,count] of perTarget)assert(summary.includes('recipient='+target+' terminal_histories='+count+'\n'));
    console.log('PASS',tag,depth,cost,receipts.length,'receipts among',total,'terminal alternatives');
}
const unit=readFileSync(join(out,'current.txt'),'utf8').split('\n');
const cols=name=>unit.filter(r=>r.startsWith('occupancy name='+name+' ')).map(r=>r.split(' ').slice(2).map(x=>+x.split('=')[1]));
const sums=name=>cols(name).reduce((s,[c,w,o,n])=>[s[0]+c*n,s[1]+w*n,s[2]+o*n,s[3]+n],[0,0,0,0]);
assert.deepEqual(sums('moving'),[6,-1,7,21]);
assert.deepEqual(sums('exterior'),[-6,1,-7,21]);
assert.deepEqual(sums('system'),[0,0,0,21]);
assert(main.atlas.includes('\ncontrol\t8\t3\t2\t7\n'));
console.log('PASS Manual I moving and exterior, same total from different terms, isolated receipt scope');
