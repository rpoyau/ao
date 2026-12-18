// Exercise the packaged client as code, isolated from network and browser.
// This double records DOM writes. It does not simulate CSS or paint timing.
import {readFileSync,writeFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import assert from 'node:assert/strict';
const [file,prefix]=process.argv.slice(2);
const html=readFileSync(file,'utf8');
const script=html.split('<script>')[1].split('</script>')[0];
const embedded=html.split('id="embedded">')[1].split('</script>')[0];
const elements=new Map();
function element(id){
    if(!elements.has(id))elements.set(id,{
        id,style:{},innerHTML:'',textContent:'',dataset:{},scrollTop:0,
        setAttribute(k,v){this[k]=v},classList:{toggle(){}},
        querySelector:element,querySelectorAll(){return []},
        addEventListener(name,fn){this[name]=fn}
    });
    return elements.get(id)
}
const document={getElementById:element,querySelector:element,addEventListener(){}};
element('embedded').textContent=embedded;
element('rate').value='1200';
let advance;
const test=String.raw`
var controls={read,move,accept,route:()=>route,view:()=>view,model:()=>d,cut:()=>k,choice:()=>path};
`;
const context={document,setInterval(fn){advance=fn;return 1},clearInterval(){advance=undefined}};
runInNewContext(script+test,context);
const {read,accept,route,view,model,move,cut,choice}=context.controls;
const d=model();
const click=(dataset={},id='')=>element('main').click({target:{closest:()=>({dataset,id})}});
const panel=()=>element('panel').innerHTML;
const map=()=>element('map').innerHTML;
const snapshot=name=>{
    if(prefix)writeFileSync(prefix+'-'+name+'.svg','<svg xmlns="http://www.w3.org/2000/svg" viewBox="-410 -285 840 580" width="840" height="580" font-family="DejaVu Sans Mono"><style>.tag{paint-order:stroke;stroke:#101c29;stroke-width:4px}.scan{stroke-dasharray:2 19}</style><rect x="-410" y="-285" width="840" height="580" fill="#0d1723"/>'+map()+'</svg>');
};
const change=(key,value)=>element(key).onchange({target:{value}});
const count=(s,r)=>(s.match(r)||[]).length;
const ids=()=>[...panel().matchAll(/data-ancestor="(\d+)"/g)].map(m=>m[1]);
const shown=n=>n==='0'?'0':n.startsWith('-')?'−'+n.slice(1):'+'+n;
const raw=JSON.parse(embedded);
const m=d.moving;
assert(m);
assert.equal(cut(),4);
assert.equal(view(),'motion');
assert.equal(element('status').textContent,'Local snapshot');
snapshot('moving');
click({},'ref');
for(const [kind,rows] of m.supply)for(const [i,n] of rows){
    assert(panel().includes('data-supply="'+kind+'-'+i+'">#'+i+' · '+n+'</span>'));
}
assert.equal(count(panel(),/data-supply="shed-/g),2);
click({},'ref');
if(m.bench){
    click({},'bench');
    assert.equal(count(panel(),/<article class="records">/g),m.receipts.length);
    if(m.bench[0]==='unbound')assert.match(panel(),/no allocation bound/);
    for(const [,first,end,issued,received] of m.receipts){
        assert(panel().includes('Parent '+first+'–'+end));
        assert(panel().includes('Issued '+issued+' by '));
        assert(panel().includes('received '+received+' by '));
    }
    click({},'bench');
}
let selections=0,opened=0;
for(let k=1;k<=d.H;k++){
    move(k);
    const events=[...d.levels[k].values()].flatMap(g=>g.events);
    assert.equal(cut(),k);
    // Exercise every old / new choice including all stationary centres.
    for(const a of d.points.keys()){
        change('prior',a);
        for(const b of d.points.keys()){
            click({site:b});
            const [,x,y,z,e]=m.motion.get(k+'/'+a+'/'+b);
            assert.equal(route()[k-1],a);
            assert.equal(route()[k],b);
            assert.equal(count(map(),/data-membership=/g),16);
            assert.equal(count(panel(),/data-ancestor=/g),events.length);
            assert(panel().includes('Crossing<b>'+shown(x)+'</b>'));
            assert(panel().includes('Sweep<b>'+shown(y)+'</b>'));
            assert(panel().includes('Relative<b>'+shown(z)+'</b>'));
            assert(panel().includes('Exterior <b class="mono">'+shown(e)+'</b>'));
            assert.match(panel(),/Unwitnessed/);
            assert.doesNotMatch(panel()+map(),/undefined|NaN|Infinity/);
            for(const v of d.points.keys()){
                const was=d.regions.get(a).has(v),now=d.regions.get(b).has(v);
                const role=was&&now?'Retained':was?'Leaving':now?'Entering':'Outside';
                assert(map().includes('data-site="'+v+'" data-membership="'+role+'"'));
            }
            selections++;
        }
    }
    click({},'resetRoute');
    assert.deepEqual([...route()],[...m.route]);
    const [a,b]=[route()[k-1],route()[k]];
    const old=d.regions.get(a),now=d.regions.get(b);
    const crosses=e=>old.has(e.before)!==old.has(e.after);
    const swept=e=>now.has(e.after)!==old.has(e.after);
    for(const [filter,fn] of [
        ['still',e=>e.before===e.after],['cross',crosses],['sweep',swept],
        ['both',e=>crosses(e)&&swept(e)],['pairs',e=>old.has(e.before)&&old.has(e.after)],['all',()=>true]
    ]){
        change('channel',filter);
        assert.deepEqual(ids(),Array.from(events.filter(fn),e=>e.no));
    }
    click({},'fixed');
    assert.equal(view(),'boundary');
    assert(panel().includes('class="mono mint">'+a+'</span>'));
    click({view:'motion'});
    click({mode:'causal'});
    assert.equal(count(element('path').innerHTML,/data-cut=/g),k+1);
    const e=events.at(-1);
    click({ancestor:e.no});
    assert.equal(view(),'law');assert.equal(choice(),e.path);opened++;
    assert.match(panel(),/id="trail"/);assert(panel().includes('Relative<b>'+shown(e.trail[4])+'</b>'));
    if(k<d.H)assert.doesNotMatch(panel(),/id="formula"|class="law"|Signed terminal|>Paths</);
    click({mode:'full'});click({view:'motion'});
}
change('nextCentre','1111');
move(d.H-1);change('nextCentre','0101');move(d.H);
assert.equal(route()[d.H-1],'0101');assert.equal(route()[d.H],'1111');
accept(raw);
assert.equal(route()[d.H-1],'0101'); // same route, keep local selections
click({},'resetRoute');
click({},'play');assert.equal(cut(),1);
for(let i=2;i<=d.H;i++){advance();assert.equal(cut(),i)}
assert.equal(advance,undefined);
for(const tag of ['route','motion','transport','controlRegion','control','trail']){
    const atlas=raw.atlas.replace(new RegExp('^'+tag+'\\t.*\\n','m'),'');
    assert.throws(()=>accept({...raw,atlas}));
    assert.equal(view(),'motion');assert.equal(cut(),d.H);
}
console.log('PASS moving client',selections,'centre pairs,',opened,'lineage links, all filters, playback, route continuity and incomplete revision refusals');
