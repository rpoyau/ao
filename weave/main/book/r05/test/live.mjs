// Exercise only a newly spawned, read-only local book watcher.
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {readFileSync,writeFileSync,renameSync,mkdtempSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as pause} from 'node:timers/promises';
import assert from 'node:assert/strict';
const [ao,file]=process.argv.slice(2),src=readFileSync(file,'utf8');
const dir=mkdtempSync(join(tmpdir(),'ao-main-watch-')),input=join(dir,'Main.ao');
function change(s){
    writeFileSync(input+'.next',s);
    renameSync(input+'.next',input);
}
change(src);
const child=spawn(ao,['book','serve',input],{cwd:dir,stdio:['ignore','pipe','pipe']});
let errors='';
child.stderr.on('data',s=>errors+=s);
const alarm=setTimeout(()=>{child.kill();throw Error('watch timeout '+errors)},90000);
try{
    const base=String((await once(child.stdout,'data'))[0]).trim();
    assert.match(base,/^http:\/\/127\.0\.0\.1:\d+\/$/);
    const get=(path='',opt={})=>fetch(base+path,{...opt,signal:AbortSignal.timeout(20000)});
    const page=async()=>{
        const r=await get();
        assert.equal(r.status,200);
        const html=await r.text();
        assert.match(html,/connect-src 'self'/);
        return JSON.parse(html.split('id="book">')[1].split('</script>')[0]);
    };
    const next=async(rev,status)=>{
        for(let i=0;i<120;i++){
            const r=await get('changes?since='+rev);
            if(r.status===status)return r;
            assert.ok([503,204].includes(r.status));
            await pause(65);
        }
        throw Error(errors);
    };
    const initial=await page();
    assert(initial.live);
    assert.equal(initial.source,src);
    assert.equal((await get('changes?since='+initial.rev)).status,204);
    assert.equal((await get('',{headers:{Origin:"https://other.invalid"}})).status,403);
    assert.equal((await get('AOD.ao')).status,404);
    const fixed=src.replace(/^move (moving|exterior) (\{[01,]+\}) -> .*$/gm,'region $1 $2');
    assert.notEqual(fixed,src);
    change(fixed);
    const update=await (await next(initial.rev,200)).json();
    const second=await page();
    assert.notEqual(second.rev,initial.rev);
    assert.equal(update.rev,second.rev);
    assert.equal(second.source,fixed);
    assert.equal(second.atlas,initial.atlas);
    for(const name of ['returns','transition'])assert.equal(second.reads[name],initial.reads[name]);
    assert.equal(second.facts.movingSweep,"0");
    assert.equal(second.facts.movingOutward,"6");
    assert.equal(second.facts.movingCross,initial.facts.movingCross);
    assert.equal(second.facts.movingCount,initial.facts.movingCount);
    const incidences=b=>b.reads.transport.split('\n').filter(s=>s.startsWith("incidences\t"));
    assert.deepEqual(incidences(second),incidences(initial));
    const unaffected=b=>b.receipts.split('\n').filter(s=>!s.includes('\tmovingAccount\t'));
    assert.deepEqual(unaffected(second),unaffected(initial));
    change(src.replace("check relativeOut == netRecorded","check relativeOut != netRecorded"));
    await next(second.rev,503);
    assert.equal((await page()).rev,second.rev);
    change(src);
    assert.equal((await (await next(second.rev,200)).json()).rev,initial.rev);
    console.log('PASS live source save, equal committed endpoints, fixed sweep 0 and outward 6, 90 unchanged studies, rejected edit and recovery');
}finally{
    clearTimeout(alarm);
    if(child.exitCode===null){child.kill();await once(child,'exit')}
    rmSync(dir,{recursive:true,force:true});
}
