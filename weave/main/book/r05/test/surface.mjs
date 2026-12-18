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
assert.equal(current().id,'movingAccount');
assert.equal(visible().length,studies.size);
assert.equal($('frame').srcdoc,undefined);
assert.match(panel(),/data-read="transport"/);
assert.match(panel(),/data-fact="movingCross"/);
assert.ok(panel().includes('data-go="'+studies.get('stokesVector').index+'"'));
for(const row of book.reads.transport.split('\n').filter(r=>r.startsWith('balance\t'))){
    const [,,region,n,...measurements]=row.split('\t');
    $('region').value=region;
    $('region').onchange();
    const balance=$('balance').innerHTML;
    for(const value of measurements)assert.ok(balance.includes('<strong>'+value+'</strong>'));
    assert.equal(count(balance,/<tr(?: class="swept")?>/g),Number(n)+1);
}
click({read:'transport'});
assert.ok($('trace').open);
assert.match($('rows').innerHTML,/passage\t/);
$('record').value='balance\t';
$('record').oninput();
assert.match($('rows').innerHTML,/balance\t/);
assert.doesNotMatch($('rows').innerHTML,/passage\t/);
click({close:'trace'});
assert.ok(!$('trace').open);
click({start:'conditionHOne'});
assert.match(panel(),/data-read="transition" data-fact="kernelForward"/);
click({read:'transition',fact:'kernelForward'});
assert.ok($('evidence').innerHTML.includes('@kernelForward = '+book.facts.kernelForward));
assert.match($('rows').innerHTML,/<mark>fact\tkernelForward\t/);
click({close:'trace'});
$('back').onclick();
assert.equal(current().id,'movingAccount');
$('forward').onclick();
assert.equal(current().id,'conditionHOne');
go(concepts.get('fibreSplit'));
assert.ok(panel().includes('data-go="'+studies.get('conditionHOne').index+'"'));
go(labels.get('eq:continuation-domain-split'));
assert.match(panel(),/&lt;eq:continuation-domain-split&gt;/);
click({atlas:''});
assert.equal($('frame').srcdoc,book.atlas);
assert.ok($('atlas').open);
click({close:'atlas'});
$('appendix').onclick();
assert.equal(current().unit,'A');
$('reset').onclick();
assert.equal(visible().length,blocks.length);
for(const [kind,n] of [['linked',71],['unlinked',217],['basis-native',24],['basis-model',20],['basis-conditional',38],['basis-identity',9]]){
    trigger(kind);
    assert.equal(visible().length,n);
}
trigger('concept');
assert.equal(visible().length,concepts.size);
trigger('native');
assert.ok(visible().every(b=>b.kind==='native'));
$('reset').onclick();
$('search').value='@kernelForward';
$('search').oninput();
assert.ok(visible().includes(studies.get('conditionHOne')));
$('search').value='absent--test--query';
$('search').oninput();
assert.equal(visible().length,0);
$('reset').onclick();
$('unit').value='J';
$('unit').onchange();
assert.ok(visible().length>0&&visible().every(b=>b.unit==='J'));
$('save').onclick();
assert.equal(await exported.text(),book.source);
assert.equal($('a').download,'AOD.ao');
for(const b of blocks){
    assert.equal(b.raw.split('\n')[0],book.source.split('\n')[b.line-1]);
    if(b.anchor)assert.ok(labels.has(b.anchor),b.anchor);
    for(const c of b.requires)assert.ok(concepts.has(c),c);
    openBlock(b.index);
    assert.equal(current(),b);
    assert.doesNotMatch(panel(),/<script[ >]/i);
    if(b.kind==='study'){
        const r=receipts.get(b.id);
        assert.ok(r.calc.length>0&&r.check.length>0);
        assert.equal(count(panel(),/class="result"/g),r.calc.length);
        assert.equal(count(panel(),/class="check"/g),r.check.length);
        assert.equal(count(panel(),/class="input"/g),r.given.length);
        for(const [,value,rhs] of r.given){
            if(!rhs.startsWith('@'))continue;
            const key=rhs.slice(1);
            assert.equal(value,book.facts[key]);
            assert.ok(book.reads[book.origins[key]],key);
            assert.ok(panel().includes('data-fact="'+key+'"'),key);
        }
    }
}
// Reader values are literal text, even if an identifier or title looks like markup.
const hostile='<img src=x onerror="attack()">';
studies.get('movingAccount').title=hostile;
openBlock(studies.get('movingAccount').index);
assert.doesNotMatch(panel(),/<img src=x/);
assert.match(panel(),/&lt;img src=x/);
console.log('PASS offline Main navigation, receipts, transport, observer, iframe and source export · '+blocks.length+' blocks');
