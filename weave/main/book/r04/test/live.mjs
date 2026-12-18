// Exercise the real HTTP observer. Replace only private, temporary copies.
import {readFileSync,writeFileSync,mkdtempSync,renameSync,rmSync} from 'node:fs';
import {spawn,execFileSync} from 'node:child_process';
import {once} from 'node:events';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';

const [bin,layout,observer,fixture,original,square]=process.argv.slice(2);
const dir=mkdtempSync(join(tmpdir(),'moving-'));
const [view,ledger,fold,state]=['view.ao','e2.tsv','fold.ao','active.aor'].map(n=>join(dir,n));
function set(file,body){writeFileSync(file+'.new',body);renameSync(file+'.new',file)}
const sample=(depth,cost)=>execFileSync(bin,['delivery',fixture,'seeds',String(depth),String(cost)],{encoding:'utf8'});
const primary=sample(3,6),text=readFileSync(layout,'utf8'),plan=readFileSync(observer,'utf8');
set(view,text);set(ledger,primary);set(fold,plan);set(state,readFileSync(original));
const proc=spawn(bin,['jitui','serve',view,'--receipts',ledger,fold,'--state',state,'31:4'],{stdio:['ignore','pipe','inherit']});
const alarm=setTimeout(()=>{proc.kill();throw Error('watch timeout')},50000);
try{
    const url=(await once(proc.stdout,'data'))[0].toString().trim();
    assert.match(url,/^http:\/\/127\.0\.0\.1:\d+\/$/);
    const get=path=>fetch(url+path,{signal:AbortSignal.timeout(5000)});
    const load=async()=>JSON.parse((await (await get('')).text()).split('id="embedded">')[1].split('</script>')[0]);
    const first=await load();
    assert(first.live&&first.atlas.endsWith(primary+'emission\t4\t5\t2\t1\t3\n'));
    let current=first;
    async function change(file,body,valid=true){
        set(file,body);
        const begin=performance.now(),expected=valid?200:503;
        while(performance.now()-begin<8000){
            const response=await get('changes?since='+current.rev);
            if(response.status===expected){
                if(valid){
                    const next=await response.json();
                    assert.notEqual(next.rev,current.rev);
                    current=next;
                }
                assert.deepEqual(await load(),current);
                console.log('HTTP',expected,'after',Math.round(performance.now()-begin),'ms');
                return;
            }
            assert([204,503].includes(response.status));
            await wait(40);
        }
        assert.fail('missing HTTP revision or refusal');
    }
    assert.equal((await get('changes?since='+first.rev)).status,204);
    await change(view,text.replace(/move route through .+/,'move route through 0010 0011'),false);
    await change(view,text.replace(/move route through .+/,'move route through '+Array(9).fill('0011').join(' ')));
    assert.equal(current.feed,first.feed);
    for(const row of current.atlas.split('\n').filter(r=>r.startsWith('trail\t')))assert.equal(row.split('\t')[5],'0');
    await change(view,text);
    assert.deepEqual(current,first);
    await change(ledger,primary.split('receipt')[0],false);
    for(const [depth,cost] of [[3,9],[3,'unbound'],[4,9],[5,12]]){
        const captured=sample(depth,cost);
        await change(ledger,captured);
        assert.equal(current.feed,first.feed);
        assert.equal(current.atlas.split('bench\t')[0],first.atlas.split('bench\t')[0]);
        assert(current.atlas.includes(captured));
        if(depth===3)assert(!current.atlas.includes('\nemission\t'));
        else assert(current.atlas.includes(['emission',depth+1,depth+2,2,1,3].join('\t')));
    }
    await change(fold,plan.replace('sum exo','sum pressure'),false);
    await change(ledger,primary,false);
    await change(fold,plan);
    assert.deepEqual(current,first);
    await change(state,readFileSync(square));
    assert(current.feed.includes('\nhorizon\t7\n'));
    assert(current.atlas.includes(primary));
    await change(state,readFileSync(original));
    assert.deepEqual(current,first);
    console.log('PASS watched memberships, E2 issue/receipt, matched cost and unbound controls, refusal, new horizon and exact restoration');
}finally{
    clearTimeout(alarm);
    proc.kill();
    rmSync(dir,{recursive:true,force:true});
}
