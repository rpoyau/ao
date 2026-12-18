// Corrupt a disposable paper only, using the production parser and read scope.
import {readFileSync,writeFileSync,mkdtempSync,rmSync,existsSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';
const [ao,paper]=process.argv.slice(2);
const original=readFileSync(paper,'utf8');
const dir=mkdtempSync(join(tmpdir(),'r08-trial-')),path=join(dir,'trial.ao');
function test(name,src,err){
    assert.notEqual(src,original);
    writeFileSync(path,src);
    const destination=join(dir,name);
    const run=spawnSync(ao,['book',path,destination],{encoding:'utf8',timeout:60000});
    assert.equal(run.error,undefined);assert.notEqual(run.status,0);
    assert.match(run.stderr,err);assert(!existsSync(join(destination,'Main.html')));
    assert(!existsSync(join(destination,'book.json')));
    console.log('PASS refused '+name);
}
function reverse(source,p,q){
    const block=id=>source.match(new RegExp('^[a-z]+ '+id+' at .*?\\n[\\s\\S]*?^end\\n','m'))[0];
    const a=block(p),b=block(q);assert(source.indexOf(a)<source.indexOf(b));
    return source.replace(a,'__PAUSE__').replace(b,a).replace('__PAUSE__',b);
}
try{
    test('duad-before-duon',reverse(original,'duon','duad'),/verify dependencies start < finish/);
    test('term-before-parent',reverse(original,'boundary','event'),/forwardLinks == 0/);
    test('reused-artwork',original.replace('../lib/figures/main/null_four_edge_x_witness.typ','../lib/figures/main/fractal_tesseract_q4_witness.typ'),/frequency uses == 1/);
    test('wrong-orientation',original.replace('divergence = sent - received','divergence = received - sent'),/net == exits - entries/);
    test('missing-cut',original.replace('where origin != target','where origin == target'),/starts == internal \+ exits/);
    test('unavailable-event',original.replace('= prerequisites fold by parent','= occurrences fold by parent'),/unknown relation occurrences/);
    test('drift-in-print',original.replace('in brace.l 1\\, 2 brace.r','in brace.l 1, 2 brace.r'),/display changed or unbound/);
    test('duplicate-scope',original.replace('inspect manuscript """','inspect manuscript """\nscope manuscript\nend\n"""\n\ninspect manuscript """'),/duplicate inspect/);
}finally{
    rmSync(dir,{recursive:true,force:true});
}
