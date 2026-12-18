// Exercise the packaged client as code, isolated from network and browser.
// This double records DOM writes. It does not simulate CSS or paint timing.
import {readFileSync,writeFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import {performance} from 'node:perf_hooks';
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
var controls={read,move,draw,select,model:()=>d,cut:()=>k,choice:()=>path};
`;
const context={document,setInterval(fn){advance=fn;return 1},clearInterval(){advance=undefined}};
runInNewContext(script+test,context);
const {read,draw,select,model,move,cut,choice}=context.controls;
const d=model();
const click=(dataset={},id='')=>element('main').click({target:{closest:()=>({dataset,id})}});
const panel=()=>element('panel').innerHTML;
const map=()=>element('map').innerHTML;
const snapshot=name=>{
    if(prefix)writeFileSync(prefix+'-'+name+'.svg','<svg xmlns="http://www.w3.org/2000/svg" viewBox="-410 -285 840 580" width="840" height="580" font-family="DejaVu Sans Mono"><style>.tag{paint-order:stroke;stroke:#101c29;stroke-width:4px}.scan{stroke-dasharray:2 19}</style><rect x="-410" y="-285" width="840" height="580" fill="#0d1723"/>'+map()+'</svg>');
};
snapshot('law');
assert.equal(element('status').textContent,'Local snapshot');
if(d.pair){
    assert.equal(choice(),d.pair[0]);
    click({},'compare');assert.notEqual(choice(),d.pair[0]);
    click({weight:'1'});assert.match(panel(),/data-weight="1" aria-pressed="true"/);
    click({weight:'0'});
}
let total=0,measurements=[];
for(let k=1;k<=d.H;k++){
    for(const g of d.levels[k].values()){
        const before=performance.now();select(g.path);draw();
        measurements.push(performance.now()-before);
        assert.equal(map().match(/data-vertex=/g).length,16);
        assert.doesNotMatch(map()+panel(),/undefined|NaN|Infinity/);
        assert.equal(panel().match(/class="event"/g).length,g.events.length);
        if(g.form)assert.equal(panel().match(/class="law"/g)?.length||0,g.laws.size);
        for(const e of g.events){
            click({event:e.no});assert.match(panel(),new RegExp('data-ancestor="'+e.no+'"'));
            if(e.parent!=='0'){
                click({ancestor:e.parent});assert.equal(cut(),k-1);
                assert.equal(choice(),d.id.get(e.parent).path);select(g.path);
            }
            total++;
        }
        click({mode:'causal'});
        if(k<d.H){
            assert.doesNotMatch(panel(),/id="formula"|class="law"|Signed terminal|>Paths</);
            const next=g.events.find(e=>d.levels[k+1].has(g.path+','+e.after));
            if(next){click({mode:"full"});click({site:next.after});assert.equal(choice(),g.path+','+next.after);move(k)}
        }
        click({mode:'full'});
    }
    click({view:'boundary'});
    for(const v of d.points.keys()){
        click({site:v});
        const [,,cross]=d.balance.get(k+'/'+v);
        assert.equal((panel().match(/data-ancestor=/g)||[]).length,Number(cross));
        click({filter:"pairs"});assert.equal((panel().match(/data-ancestor=/g)||[]).length,Number(d.balance.get(k+"/"+v)[4])/2);click({filter:"cross"});
        if(k===4&&v==='0011')snapshot('boundary');
    }
    click({view:'law'});
}
click({},'play');assert.equal(cut(),1);
for(let k=2;k<=d.H;k++){advance();assert.equal(cut(),k)}
assert.equal(advance,undefined);
const raw=JSON.parse(embedded);
for(const bad of [raw.feed.slice(0,raw.feed.lastIndexOf('commit')),raw.feed.replace('seal\t','unknown\t'),raw.feed.replace('horizon\t','unknown\t')]){
    assert.throws(()=>read({...raw,feed:bad}))
}
measurements.sort((a,b)=>a-b);
console.log('PASS client logic',total,'event traces,',measurements.length,'charts,',16*d.H,'region selections and playback');
console.log('Median chart string assembly (ms)',measurements[Math.floor(measurements.length/2)].toFixed(3),'excluding DOM and paint');
