// Test only a new local server with throwaway copies of the view and states.
import assert from 'node:assert/strict';
import {readFileSync,writeFileSync,renameSync,mkdtempSync,rmSync} from 'node:fs';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {performance} from 'node:perf_hooks';
const [bin,layout,original,square]=process.argv.slice(2);
const scratch=mkdtempSync(join(tmpdir(),'atlas-'));
const state=join(scratch,'input.aor'),view=join(scratch,'view.ao');
const put=(file,data)=>{writeFileSync(file+'.next',data);renameSync(file+'.next',file)};
const text=readFileSync(layout,'utf8');
put(state,readFileSync(original));put(view,text);
const child=spawn(bin,['jitui','serve',view,'--state',state,'31:4'],{stdio:['ignore','pipe','inherit']});
const alarm=setTimeout(()=>{child.kill();throw Error('server timeout')},30000);
try{
 const base=String((await once(child.stdout,'data'))[0]).trim();
 assert(/^http:\/\/127\.0\.0\.1:\d+\/$/.test(base));
 const get=(route='',options={})=>fetch(base+route,{...options,signal:AbortSignal.timeout(4500)});
 const page=async()=>JSON.parse((await (await get()).text()).split('id="embedded">')[1].split('</script>')[0]);
 const first=await page();
 assert(first.live);
 const next=async(rev,code)=>{
   const start=performance.now();
   while(performance.now()-start<6000) {
     const res=await get('changes?since='+rev);
     if(res.status===code){console.log('HTTP',code,'observed after',Math.round(performance.now()-start),'ms');return res}
     assert([204,503].includes(res.status));await wait(40)
   }
   throw Error('expected status '+code)
 };
 await next(first.rev,204);
 assert.equal((await get('changes?since=',{headers:{Origin:'https://other.invalid'}})).status,403);
 assert.equal((await get('missing')).status,404);
 put(view,text.replace('radix 24','radix 2'));
 await next(first.rev,503);
 assert.deepEqual(await page(),first);
 put(view,text.replace('hops < 2','hops < 1'));
 const singleton=await (await next(first.rev,200)).json();
 assert.equal(singleton.feed,first.feed);
 assert.notEqual(singleton.atlas,first.atlas);
 assert.equal(singleton.atlas.match(/^regions\t/gm).length,16);
 put(view,text.replace('radix 24','radix 28'));
 const zoom=await (await next(singleton.rev,200)).json();
 assert(zoom.atlas.startsWith('radix\t28\n'));
 assert.equal(zoom.feed,first.feed);
 put(state,readFileSync(original).subarray(0,180));
 await next(zoom.rev,503);
 assert.deepEqual(await page(),zoom);
 put(state,readFileSync(square));
 const second=await (await next(zoom.rev,200)).json();
 assert.notEqual(second.feed,first.feed);
 assert(second.feed.includes('\nhorizon\t7\n'));
 assert.equal((await page()).rev,second.rev);
 put(state,readFileSync(original));put(view,text);
 assert.deepEqual(await (await next(second.rev,200)).json(),first);
 console.log('PASS loopback isolation, passive view edits, rejected overlap and truncation, fallback, replacement and exact restoration');
}finally{clearTimeout(alarm);child.kill();rmSync(scratch,{recursive:true,force:true})}
