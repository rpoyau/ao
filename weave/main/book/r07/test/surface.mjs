// This constrained DOM exercises interaction and escaping offline.
// It cannot measure the browser's layout or paint timing.
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import assert from 'node:assert/strict';

const html=readFileSync(process.argv[2],'utf8');
const data=html.split('<script type="application/json" id="book">')[1].split('</script>')[0];
assert.equal((html.match(/<script(?: |>)/g)||[]).length,2);
assert.doesNotMatch(data,/<\/script/i);
assert.doesNotMatch(html,/<(?:script|iframe|img)\s[^>]*\bsrc=/i);
const script=html.split('<script>')[1].split('</script>')[0];
const elements=new Map();
const $=id=>{
    if(!elements.has(id))elements.set(id,{
        id,innerHTML:'',value:'',textContent:'',dataset:{},scrollTop:0,
        setAttribute(k,v){this[k]=v},querySelector(){return null},
        focus(){this.focused=true},scrollIntoView(){},click(){this.clicked=true},
        showModal(){this.open=true},close(){this.open=false}
    });
    return elements.get(id);
};
const document={getElementById:$,addEventListener(name,fn){this[name]=fn},createElement:$};
$('book').textContent=data;
let exported;
const context={
    document,matchMedia:()=>({matches:true}),Blob,setTimeout(){},
    URL:{createObjectURL(blob){exported=blob;return 'blob:book'}}
};
runInNewContext(script+'\nvar ui={blocks,studies,concepts,labels,receipts,data,openBlock,visible:()=>visible,current:()=>current};',context);
const {blocks,studies,concepts,labels,receipts,data:book,openBlock,visible,current}=context.ui;
const panel=()=>$('entry').innerHTML;
const click=dataset=>document.click({target:{closest:()=>({dataset})}});
const count=(s,re)=>(s.match(re)||[]).length;
const go=b=>click({go:String(b.index)});
const trigger=type=>{$('type').value=type;$('type').onchange()};

const escapeText=s=>String(s).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;').replaceAll("'",'&#39;');
const eq=blocks.filter(b=>b.kind==='equation');
const byId=new Map(eq.map(b=>[b.id,b]));
const linked=b=>panel().includes('data-go="'+b.index+'"');
const set=(key,value)=>{$(key).value=value;$(key).onchange()};
const readings=eq.filter(b=>b.reading);
if(blocks.some(b=>b.kind==='baseline')){
    assert.equal(current().id,'eq:null-axiom');
    assert.equal(visible().length,17);
    assert.match(panel(),/N ≡ ∞ ≡ χ/);
    click({start:'movingAccount'});
}
assert.equal(current().id,'movingAccount');
assert.ok(linked(byId.get('eq:stokes-audit-residual')));
assert.equal(readings.length,217);
assert.equal(eq.length,288);
assert.equal(readings.length,book.derivations.length);
assert.match($('coverage').textContent,/71 .*217 .*288/);
trigger('linked');
assert.equal(visible().length,71);
assert.ok(visible().every(b=>!b.reading));
assert.equal($('readFilters').hidden,true);
click({browse:''});
assert.equal($('readFilters').hidden,false);
assert.equal(visible().length,217);
assert.equal(current(),readings[0]);
assert.ok(linked(readings[1]));
// Historical group, evidence path and claim basis are independent controls.
const revisited=readings.filter(b=>b.reading.prior);
assert.equal(revisited.length,32);
assert.match($("revisit").textContent,/32 revisited/);
assert.match(html,/data-prior="both"/);
assert.match(html,/data-first="eq:null-axiom"/);
assert.match(html,/data-first="eq:afc-stokes-used"/);
for(const [key,n] of [["both",32],["given",15],["local",17]]){
    click({prior:key});
    const population=revisited.filter(b=>key==="both"||b.reading.prior===key);
    assert.equal(population.length,n);
    assert.deepEqual(Array.from(visible()),Array.from(population));
    assert.equal(current(),population[0]);
    assert.ok(panel().includes('data-prior="'+key+'" data-first="'+current().id+'" aria-pressed="true"'));
    for(const item of population){
        go(item);
        assert.match(panel(),/class="lineage"/);
        assert.match(panel(),/15 from studies/);
        assert.match(panel(),/17 local/);
        const lineage=panel().split('class="lineage">')[1].split('</section>')[0];
        assert.match(lineage,item.reading.prior==='given'?/earlier study inputs in R06/:/only local declarations in R06/);
        assert.ok(['observed','given','local'].includes(item.reading.reach));
        assert.equal(lineage.includes('class="tagset"'),item.reading.reach!=='local');
        assert.match(lineage,item.reading.reach==='observed'?/observation now enters/:item.reading.reach==='given'?/from study premises/:/local definitions/);
    }
    for(const reach of ['observed','given','local']){
        set('reach',reach);
        const expected=population.filter(b=>b.reading.reach===reach);
        assert.deepEqual(Array.from(visible()),Array.from(expected));
        for(const basis of new Set(expected.map(b=>b.reading.basis))){
            set('basis',basis);
            assert.deepEqual(Array.from(visible()),Array.from(expected.filter(b=>b.reading.basis===basis)));
        }
        set('basis','');
    }
}
click({prior:'local',first:'eq:null-axiom'});
assert.equal(current().id,'eq:null-axiom');
assert.equal(visible().length,17);
assert.match(panel(),/N ≡ ∞ ≡ χ/);
const chain=[current(),concepts.get('distinction'),studies.get('memoryIncidence'),byId.get('eq:afc-stokes-used'),byId.get('eq:stokes-audit-residual')];
for(const [i,b] of chain.entries()){
    if(i){
        assert.ok(linked(b));
        go(b);
    }
    assert.match(panel(),/aria-current="step"/);
    assert.ok(chain.every(x=>x===b||linked(x)));
}
for(let j=chain.length-2;j>=0;j--){
    $('back').onclick();
    assert.equal(current(),chain[j]);
}
assert.equal($("prior").value,"local");
assert.equal(visible().length,17);
$('forward').onclick();
assert.equal(current(),chain[1]);
click({browse:'flux',first:'eq:afc-stokes-used'});
assert.match(panel(),/Each internal pair cancels/);
assert.match(panel(),/id="cutLab"/);
assert.equal($('cutTime').value,'8');
assert.equal(count($('cutLab').innerHTML,/<option /g),5);
assert.equal(count($('cutResult').innerHTML,/<strong>-1\/11<\/strong>/g),2);
assert.equal(count($('cutResult').innerHTML,/<strong>163\/7740<\/strong>/g),2);
const afc=current().reading;
const observedTable=label=>afc.results.find(([key])=>key.startsWith('observe '+label+' '))[1].split('\n').map(s=>s.split('  '));
const regions=observedTable('regions'), agreements=observedTable('agreements');
const alternatives=observedTable('reversedMemory');
assert.equal(alternatives.length,40);
assert.equal(agreements.length,40);
for(const [k,cut,n,volume,internal,outgoing] of agreements){
    set('cutTime',k);
    const subset=regions.filter(r=>r[0]===k&&r[1]===cut);
    for(const [i,v] of ['0000','0001','0011'].entries()){
        const input=$('cutSite'+i);
        input.checked=subset.find(r=>r[2]===v)[3]==='1';
        input.onchange();
    }
    const result=$('cutResult').innerHTML;
    assert.ok(result.includes('Cut '+cut+' · '+n+' of 3'));
    const alternative=alternatives.find(([f,c])=>f===k&&c===cut);
    assert.equal(alternative[2],volume);
    assert.match(result,/Equal weight per site/);
    assert.deepEqual(Array.from(result.matchAll(/<strong>(.*?)<\/strong>/g),m=>m[1]),[volume,internal,outgoing,alternative[3],alternative[4]]);
}
const original=afc.results;
afc.results=original.filter(([key])=>!key.startsWith('observe agreements '));
go(current());
assert.match($('cutLab').innerHTML,/No matching cut record/);
afc.results=original;
go(current());
console.log('PASS two memory choices on 40 AFC cut selections across five frames and a missing observation');

for(const x of ["prior","reach","basis"])assert.equal($(x).value,"");
console.log("PASS 32 revisited · 15 from studies · 17 local · input paths, claim basis, Null through Stokes, browser history");
const scopes=new Set(readings.map(b=>b.reading.scope));
const bases=new Set(readings.map(b=>b.reading.basis));
for(const scope of scopes){
    click({browse:scope});
    assert.equal(current().reading.scope,scope);
    assert.equal($('focus').value,scope);
    for(const basis of bases){
        set('basis',basis);
        const expected=readings.filter(b=>b.reading.scope===scope&&b.reading.basis===basis);
        assert.deepEqual(Array.from(visible()),Array.from(expected));
        assert.ok($('basis').innerHTML.includes('value="'+basis+'"'));
    }
}
for(const basis of bases){
    click({base:basis});
    assert.equal(current().reading.basis,basis);
    assert.equal(visible().length,readings.filter(b=>b.reading.basis===basis).length);
}
for(const [scope,first] of [['flux','eq:stokes-audit-residual'],['spectral','eq:fourier-transform'],['observer',undefined]]){
    assert.ok(html.includes('data-browse="'+scope+'"'));
    click({browse:scope,first});
    assert.equal(current().reading.scope,scope);
    if(first)assert.equal(current().id,first);
}
click({browse:''});
$('search').value='eq:fourier-transform';
$('search').oninput();
assert.ok(visible().includes(byId.get('eq:fourier-transform')));
$('reset').onclick();
assert.equal(visible().length,blocks.length);
let checks=0,edges=0,observed=0,trace;
for(const b of readings){
    go(b);
    const r=b.reading;
    assert.equal(current(),b);
    assert.equal(b.id,r.id);
    assert.ok(panel().includes('id="derivation"'));
    for(const text of [r.name,r.premise,r.limit,b.raw,r.code])assert.ok(panel().includes(escapeText(text)),r.id);
    assert.equal(count(panel(),/class="assertion"/g),r.checks);
    assert.equal(count(panel(),/data-operation=/g),r.results.length);
    checks+=r.checks;
    let pos=0;
    for(const [statement,result] of r.results){
        const start=panel().indexOf('<code>'+escapeText(statement)+'</code>',pos);
        assert.ok(start>=pos,statement);
        const end=panel().indexOf('</li>',start);
        const row=panel().slice(start,end);
        assert.ok(row.includes(escapeText(result)),statement);
        if(statement.startsWith('observe ')){
            assert.match(row,/Observed rows/);
            observed++;
        }
        if(/^(require|check|verify) /.test(statement))assert.match(result,/^pass(?: · \d+ rows)?$/);
        pos=end;
    }
    for(const id of r.uses){
        assert.ok(linked(byId.get(id)),id);
        edges++;
    }
    for(const dependent of readings.filter(item=>item.reading.uses.includes(r.id)))assert.ok(linked(dependent),dependent.id);
    for(const s of r.sources){
        assert.ok(panel().includes(escapeText(s)),s);
        if(s.startsWith('@')){
            const fact=s.slice(1);
            if(fact.includes('.'))assert.ok(linked(studies.get(fact.split('.')[0])));
            else{
                const read=book.origins[fact];
                assert.ok(panel().includes('data-read="'+read+'" data-fact="'+fact+'"'),s);
                trace={read,fact};
            }
        }
    }
}
assert.ok(observed>0&&edges>0&&checks>0);
click(trace);
assert.ok($('trace').open);
assert.ok($('rows').innerHTML.includes('<mark>fact\t'+trace.fact+'\t'));
click({close:'trace'});
const parent=readings.find(b=>b.reading.uses.length);
go(parent);
const dependency=byId.get(parent.reading.uses[0]);
go(dependency);
assert.ok(linked(parent));
$('back').onclick();
assert.equal(current(),parent);
const hostile='<img src=x onerror="attack()">';
parent.reading.premise=hostile;
parent.reading.results.push(['observe data',hostile]);
go(parent);
assert.doesNotMatch(panel(),/<img src=x/);
assert.ok(panel().includes(escapeText(hostile)));
console.log('PASS offline R07 · '+readings.length+' readings · '+checks+' checks · '+edges+' dependencies · '+observed+' observations');
