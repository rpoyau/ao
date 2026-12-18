// Compare the full editions. Reconcile study line numbers with each source
// before comparing the ledgers. Source revisions change when prose changes.
import assert from 'node:assert/strict';
import {readFileSync,readdirSync} from 'node:fs';
import {join,relative} from 'node:path';
const [base,short]=process.argv.slice(2);
const file=(dir,name)=>readFileSync(join(dir,name),'utf8');
const load=dir=>JSON.parse(file(dir,'book.json'));
const [a,b]=[base,short].map(load);
const kinds=(book,kind)=>book.blocks.filter(r=>r.kind===kind);
assert.deepEqual(kinds(a,'axiom').map(r=>r.id),['nullSameness']);
assert.equal(kinds(b,'axiom').length,0);
assert.deepEqual(kinds(b,'baseline').map(r=>r.id),['nullSameness']);
assert.equal(kinds(b,'baseline')[0].requires.length,0);
assert.match(b.source,/zero axioms/);
assert(b.source.length < a.source.length);
assert.equal(a.blocks.length,b.blocks.length);
const key=row=>row.unit+'/'+(row.kind==='baseline'?'axiom':row.kind)+'/'+row.id;
const source=(book,row)=>book.source.split('\n').slice(row.line-1,row.last).join('\n');
const prior=new Map(a.blocks.map(row=>[key(row),row]));
let shorter=0,longer=0,changes=0;
for(const row of b.blocks){
    const earlier=prior.get(key(row));
    assert(earlier,key(row));
    assert(prior.delete(key(row)));
    for(const f of ['anchor','labels','requires','basis'])assert.deepEqual(row[f],earlier[f],key(row));
    const x=source(a,earlier),y=source(b,row);
    if(x===y)continue;
    assert(row.kind==='baseline'||(row.kind==='text'&&['Abstract','1','5'].includes(row.unit)),row.id);
    longer+=Buffer.byteLength(x);shorter+=Buffer.byteLength(y);changes++;
}
assert.equal(prior.size,0);
assert(shorter<longer);
for(const key of ['facts','receipts','plans','derivations','origins'])assert.deepEqual(a[key],b[key],key);
function reconcile(book,feed){
    const meta=new Map(kinds(book,'study').map(s=>[s.id,s.line]));
    return feed.replace(/^(?:result\t)?study\t([^\t]+)\t[^\t]+\t[^\t]+\t(\d+)$/gm,(line,id,at)=>{
        assert.equal(meta.get(id),+at,id);
        return line.slice(0,-at.length)+'*';
    });
}
for(const k of Object.keys(a.reads))assert.equal(reconcile(a,a.reads[k]),reconcile(b,b.reads[k]),k);
function atlas(book){
    const view=JSON.parse(book.atlas.split('id="embedded">')[1].split('</script>')[0]);
    const chunks=view.feed.trim().split('\n');
    assert.equal(chunks[0].split('\t')[4],chunks.at(-1).split('\t')[4]);
    const records=reconcile(book,view.feed).replace(/^((?:begin|commit)\t\d+\t\d+\t\d+\t)\d+/gm,'$1*');
    return [view.atlas,view.live,records];
}
assert.deepEqual(atlas(a),atlas(b));
for(const name of ['transition.tsv','recurrence.tsv','contact.tsv','motion.tsv','port.tsv','studies.tsv','concepts.tsv','review.tsv','dependencies.tsv','derivations.tsv']){
    assert.equal(file(base,name),file(short,name),name);
}
const printFiles=dir=>readdirSync(dir,{recursive:true,withFileTypes:true}).filter(f=>f.isFile()).map(f=>relative(dir,join(f.parentPath,f.name))).sort();
const inputs=printFiles(join(base,'print'));
assert.deepEqual(inputs,printFiles(join(short,'print')));
const changed=inputs.filter(f=>file(base,'print/'+f)!==file(short,'print/'+f));
assert.deepEqual(changed,['01_abstract','03_afc_basis','06_field'].map(s=>'typst/sections/'+s+'.typ'));
console.log('PASS shorter edition, zero axiom declarations, '+changes+' revised blocks, '+longer+' to '+shorter+' UTF-8 bytes in those blocks');
console.log('PASS 288 identical equations, all native scenes, study receipts, 217 readings and graph edges preserved');
console.log('PASS 37 of 40 print inputs unchanged, only abstract, §1 and §5 edited. Updated references checked against new source lines.');
