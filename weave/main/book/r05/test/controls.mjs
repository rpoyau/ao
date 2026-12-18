// Challenge both directions of the read barrier in fresh processes.
import {readFileSync,writeFileSync,existsSync,copyFileSync,mkdtempSync,rmSync} from 'node:fs';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';
const [ao,ref]=process.argv.slice(2),room=mkdtempSync(join(tmpdir(),'aod-controls-'));
const load=(root,name)=>readFileSync(join(root,name),'utf8');
const input=readFileSync('AOD.ao','utf8'),native=join(room,'ao');
const baseline=JSON.parse(load(ref,'book.json'));
copyFileSync(ao,native);
function run(src,name,ok){
    assert.notEqual(src,input);
    writeFileSync(join(room,'test.ao'),src);
    const out=join(room,name);
    const r=spawnSync(native,['book','test.ao',name],{cwd:room,env:{LC_ALL:'C'},timeout:40000,encoding:'utf8'});
    assert.equal(r.signal,null);
    if(!ok){
        assert.notEqual(r.status,0,name);
        assert(!existsSync(join(out,'book.json'))&&!existsSync(join(out,'Main.html')),name);
        assert.equal(r.stdout,'');
        return;
    }
    assert.equal(r.status,0,r.stderr);
    for(const file of ['transition.tsv','transition.read.tsv','motion.prefixes.tsv','motion.tsv','transport.read.tsv','facts.tsv','returns.read.tsv','measures.read.tsv']){
        assert.equal(load(out,file),load(ref,file),file);
    }
    const result=JSON.parse(load(out,'book.json'));
    assert.equal(result.atlas,baseline.atlas);
    return result;
}
try{
    const metadata=input.replaceAll("nullSameness","nullPresentation").replace("Repeated presentations of x","Two occurrences of x")
        .replace(/AFC begins with Null sameness\.[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*/,'</script><img src=x>\nnative transition at <unbound> via kernel\nnot a scene\nend');
    const renamed=run(metadata,"metadata",true);
    assert.equal(renamed.receipts,baseline.receipts);
    assert(!load(join(room,"metadata"),"Main.html").includes("</script><img src=x>"));
    const changed=run(input.replace("given internal = {first: 2, second: -1}","given internal = {first: 4, second: -1}"),"vector",true);
    const other=s=>s.split("\n").filter(l=>!l.includes("\tstokesVector\t"));
    assert.deepEqual(other(changed.receipts),other(baseline.receipts));
    assert.notEqual(changed.receipts,baseline.receipts);
    const residual=s=>s.split('\n').find(l=>l.startsWith('calc\tstokesVector\tresidual\t'));
    assert(residual(changed.receipts));
    assert.equal(residual(changed.receipts),residual(baseline.receipts));
    for (const [tag,from,to] of [
        ["sign","calc divergenceJ = (-internal) + outletJ","calc divergenceJ = internal + outletJ"],
        ["missing","calc boundarySum = outletI + outletJ","calc boundarySum = outletI"],
        ["fact","given crossing = @movingCross","given crossing = @unobserved"],
        ["constant","given crossing = @movingCross","given crossing as integer = 6"],
        ["cycle","from nullSameness","from distinction"],
        ["empty","native motion at","native removed at"],
    ])run(input.replace(from,to),tag,false);
    console.log("PASS inert concept rename and printed declarations, changed internal vector with zero residual, six refused changes without a published page");
} finally {rmSync(room,{recursive:true,force:true})}
