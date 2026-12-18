// Run the complete stored interface in an isolated DOM substitute.
import assert from 'node:assert/strict';
import {runInNewContext} from 'node:vm';
import {readFileSync} from 'node:fs';
const html=readFileSync(process.argv[2],'utf8');
const map=new Map(),get=id=>{
    if(!map.has(id))map.set(id,{id,value:'',hidden:false,innerHTML:'',setAttribute(){},focus(){},querySelector(){return null},
        scrollIntoView(){},showModal(){this.open=true},close(){this.open=false},click(){}});
    return map.get(id);
};
get('book').textContent=html.split('id="book">')[1].split('</script>')[0];
const document={getElementById:get,createElement:get,addEventListener(k,f){this[k]=f}};
const ctx={document,matchMedia:()=>({matches:false}),setTimeout(){},Blob,URL:{createObjectURL(){return 'blob:book'}}};
runInNewContext(html.split('<script>')[1].split('</script>')[0]+'\nvar app={figures,plates,current:()=>current};',ctx);
const click=dataset=>document.click({target:{closest:()=>({dataset})}});
get('self').onclick();
assert.equal(ctx.app.current().kind,'inspect');
const panel=()=>get('entry').innerHTML;
assert.match(panel(),/8 − 9 = -1/);
assert.match(panel(),/Motif order/);
assert.match(panel(),/Duon current/);
click({stage:'relation'});
assert.match(get('balance').innerHTML,/30 − 16 = 14/);
get('pictures').onclick();
assert.equal(ctx.app.current().id,ctx.app.figures[0].id);
for(const b of ctx.app.figures){
    click({go:b.index});
    assert.equal(ctx.app.current().id,b.id);
    if(process.argv[3]==='illustrated'){
        assert.match(get('plateImage').src,/^data:image\/png;base64,iVBOR/);
        assert.equal(get('plateImage').src,ctx.app.plates[b.id]);
        click({enlarge:b.index});
        assert(get('expand').open);assert.equal(get('large').src,ctx.app.plates[b.id]);
        click({close:'expand'});assert(!get('expand').open);
    }
}
click({start:'conditionHOne'});
if(process.argv[3]==='illustrated'){
   assert.match(panel(),/Manual I · Which return/);
   assert.match(panel(),/1 of 2/);
   assert.match(panel(),/0 of 2/);
   assert.match(get('lessonImage').src,/^data:image\/svg\+xml;base64,/);
}
get('save').onclick();assert.equal(get('a').download,'Main.ao');
console.log('PASS manuscript links, cut selector, motif and figure navigation, source export · '+(process.argv[3]||'native'));
