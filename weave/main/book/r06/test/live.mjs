// Only the disposable copy of observer.ao is edited. The reader has no write route.
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {copyFileSync, readFileSync, writeFileSync, renameSync, mkdtempSync, rmSync, readdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as pause} from 'node:timers/promises';
import {isDeepStrictEqual} from 'node:util';
import assert from 'node:assert/strict';

const [ao,file,plans]=process.argv.slice(2);
const src=readFileSync(file,'utf8');
const original=readFileSync(join(plans,'observer.ao'),'utf8');
const altered=original.replace('given start as share = 1/4','given start as share = 1/8');
const invalid=altered.replace('check restoredCount == count','check restoredCount != count');
assert.notEqual(altered,original);
assert.notEqual(invalid,altered);
const dir=mkdtempSync(join(tmpdir(),'ao-derive-watch-'));
const input=join(dir,'AOD.ao'),observer=join(dir,'observer.ao');
function change(text){
    writeFileSync(observer+'.next',text);
    renameSync(observer+'.next',observer);
}
const map='eq:m3-observation-map',clock='eq:m3-cs133-tau-interface';
const reading=(b,id)=>b.derivations.find(r=>r.id===id);
const value=(r,key)=>r.results.find(([s])=>s.startsWith('calc '+key+' = '))[1];

let child,alarm,errors='';
try{
    writeFileSync(input,src);
    for(const name of readdirSync(plans).filter(name=>name.endsWith('.ao'))){
        copyFileSync(join(plans,name),join(dir,name));
    }
    child=spawn(ao,['book','serve',input,'--derive',dir],{cwd:dir,stdio:['ignore','pipe','pipe']});
    child.stderr.on('data',s=>errors+=s);
    alarm=setTimeout(()=>child.kill(),90000);
    const line=await Promise.race([
        once(child.stdout,'data').then(([s])=>String(s).trim()),
        once(child,'exit').then(()=>null)
    ]);
    assert.match(line||'',/^http:\/\/127\.0\.0\.1:\d+\/$/,errors||'No local reader URL');
    const get=(path='')=>fetch(line+path,{signal:AbortSignal.timeout(20000)});
    const page=async()=>{
        const response=await get();
        assert.equal(response.status,200);
        const html=await response.text();
        assert.ok(html.includes("connect-src 'self'"));
        return JSON.parse(html.split('id="book">')[1].split('</script>')[0]);
    };
    const next=async(rev,status)=>{
        for(let i=0;i<120;i++){
            const response=await get('changes?since='+rev);
            const body=await response.text();
            if(response.status===status)return status===200?JSON.parse(body).rev:null;
            assert.ok([204,503].includes(response.status),'Unexpected status '+response.status);
            await pause(65);
        }
        throw Error('Watcher did not publish status '+status+' '+errors);
    };
    const first=await page();
    assert.ok(first.live);
    assert.equal(first.source,src);
    assert.equal(first.derivations.length,217);
    assert.equal((await get('changes?since='+first.rev)).status,204);

    change(altered);
    const revision=await next(first.rev,200);
    const second=await page();
    assert.equal(second.rev,revision);
    assert.notEqual(second.rev,first.rev);
    // Compare every R05 field, including all four raw observation streams,
    // study receipts, the native plans, atlas, manuscript and block ordering.
    for(const key of ['transition','returns','measures','transport']){
        assert.ok(first.reads[key].length>0);
        assert.equal(second.reads[key],first.reads[key],key);
    }
    assert.ok(first.receipts.length>0);
    for(const key of Object.keys(first).filter(k=>!['rev','derivations'].includes(k))){
        assert.ok(isDeepStrictEqual(first[key],second[key]),'Unexpected change in '+key);
    }
    assert.deepEqual(second.derivations.map(r=>r.id),first.derivations.map(r=>r.id));
    const changed=second.derivations.filter((r,i)=>!isDeepStrictEqual(r,first.derivations[i]));
    assert.deepEqual(changed.map(r=>r.id),[map,clock]);
    const a=reading(first,map),b=reading(second,map),c=reading(first,clock),d=reading(second,clock);
    assert.ok(d.uses.includes(map));
    assert.equal(c.code,d.code);
    assert.equal(a.code.replace('given start as share = 1/4','given start as share = 1/8'),b.code);
    assert.deepEqual([value(a,'offset'),value(b,'offset')],['1/4','3/8']);
    assert.deepEqual([value(a,'turnsA'),value(b,'turnsA')],['19/12','41/24']);
    assert.deepEqual([value(a,'turnsB'),value(b,'turnsB')],['11/4','23/8']);
    assert.equal(value(a,'restoredCount'),value(b,'restoredCount'));
    assert.equal(value(c,'duration'),value(d,'duration'));
    assert.deepEqual([value(c,'theta'),value(d,'theta')],['19/12*tau','41/24*tau']);
    assert.deepEqual([value(c,'rate'),value(d,'rate')],['9703333535/4','20938772365/8']);

    change(invalid);
    await next(second.rev,503);
    assert.ok(isDeepStrictEqual(await page(),second),'Invalid edit displaced the last verified page');
    change(original);
    assert.equal(await next(second.rev,200),first.rev);
    assert.ok(isDeepStrictEqual(await page(),first),'Recovery did not reproduce the original page');
    console.log('PASS live observer 1/4 → 1/8 · only 2 of 217 readings changed · all R05 data unchanged · invalid check rejected and recovered');
}finally{
    clearTimeout(alarm);
    if(child?.pid&&child.exitCode===null&&child.signalCode===null){
        child.kill();
        await once(child,'exit');
    }
    rmSync(dir,{recursive:true,force:true});
}
