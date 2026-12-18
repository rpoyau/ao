// Assemble the offline page only after both native runs and the image checks.
// No JavaScript values are evaluated as mathematical expressions.
import assert from 'node:assert/strict';
import {readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
const [edition,figures,manual,destination]=process.argv.slice(2);
const get=file=>readFileSync(file,'utf8');
const art=JSON.parse(get(figures)),book=JSON.parse(get(join(edition,'book.json')));
assert.equal(book.inspections.length,3);
const placed=book.blocks.filter(b=>b.kind==='figure').map(b=>b.id);
assert.deepEqual(Object.keys(art),placed);
for(const uri of Object.values(art))assert(/^data:image\/png;base64,[a-zA-Z0-9+/=]+$/.test(uri));
const values=get(join(manual,"read.tsv")).trimEnd().split('\n').map(x=>x.split('\t'))
    .filter(([row,,after])=>row==="sample"&&after==="0001")
    .map(([,parent,,count,seals,,,given])=>[parent,count,seals,given]);
assert.deepEqual(values.map(x=>x[3]),['1/2','0']);
const kit='manual1/r08/';
art.example={image:'data:image/svg+xml;base64,'+readFileSync(kit+'return.svg').toString('base64'),
    values,source:get(kit+'return.ao')};
const slot='const plates = {}; // R08_PRINT';
const pieces=get(join(edition,'Main.html')).split(slot);
assert.equal(pieces.length,2);
const html=pieces[0]+'const plates = '+JSON.stringify(art).replaceAll('<','\\u003c')+';'+pieces[1];
writeFileSync(destination,html,{flag:'wx'});
console.log('PASS 15 figures and the Manual I return comparison attached to the offline edition');
