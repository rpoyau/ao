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
console.log('PASS offline R06 · '+readings.length+' readings · '+checks+' checks · '+edges+' dependencies · '+observed+' observations');
