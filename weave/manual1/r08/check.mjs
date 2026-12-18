// Verify the finished a|Ω receipts against an independent prefix export.
// No arithmetic or annotation here supplies an input to the carrier.
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const dir = process.argv[2]
const table = name => readFileSync(join(dir, name+'.tsv'), 'utf8')
  .trimEnd().split('\n').map(line => line.split('\t'))
const receipt = name => {
  const entries = table(name)
  return tag => entries.filter(row => row[0] === tag).map(row => row.slice(1))
}
const rows = receipt('read')
const prefixes = table('prefixes').slice(1)
const index = new Map(prefixes.map(row => [row[1], row]))
assert.equal(index.size, prefixes.length)
assert.deepEqual(rows('scope'), [['transition','8',String(index.size)]])
assert.deepEqual(rows('firstSplit'), [['5','0000,0001,0001,0000,0000','0_H','-1','0001','2','1']])
assert.deepEqual(rows('audit'), [
  ['vertex','18','14','13'], ['tagged','61','41','0'], ['flags','325','235','66']
])
assert.deepEqual(rows('shown').map(r => r.slice(1)), [
  ['3','x + 2*y','y','1/3*x + 2/3*y','1/3*y'],
  ['3','x + 2*y','0','1/3*x + 2/3*y','0']
])
assert.deepEqual(rows('sample').map(r => r[6]), ['0','1/2','0','0'])
const pair = rows('pair')
assert.equal(pair.length, 2)
const chains = pair.map(([id,parent,token,tip]) => {
  const step = index.get(id)
  assert.deepEqual([step[2],step[3],step[6]], [parent,token,tip])
  const path = []
  for (let p = id; p !== '0';) {
    const [k,,prev,action,from,to,hit,bip,flip] = index.get(p)
    path.unshift([id,k,action,from,to,hit,bip,flip])
    p = prev
  }
  assert.deepEqual(path, rows('trace').filter(r => r[0] === id))
  const children = prefixes.filter(r => r[2] === parent)
  const cells = rows('sample').filter(r => r[0] === parent)
  assert.deepEqual(cells.map(r => r[1]), ['0000','0001'])
  for (const [,dest,m,hits] of cells) {
    const cell = children.filter(r => r[5] === dest)
    assert.equal(String(cell.length), m)
    assert.equal(String(cell.filter(r => r[6] === '1').length), hits)
  }
  assert.equal(children.length, 3)
  return path
})
assert.deepEqual(chains.map(path => path.map(r => r[5]).join('')), ['00001','00100'])
assert.deepEqual(chains[0].map(r => r.slice(3,5)), chains[1].map(r => r.slice(3,5)))
const short = receipt('shorter')
for (const tag of ['firstSplit','pair','trace','shown','sample']) assert.deepEqual(short(tag), rows(tag))
const mirror = receipt('mirror')
assert.equal(mirror('firstSplit')[0][3], '+1')
assert.deepEqual(mirror('shown').map(r => r.slice(1)).reverse(), rows('shown').map(r => r.slice(1)))
const wider = receipt('wider')
assert.equal(wider('scope')[0][2], '2460')
assert.deepEqual(wider('shown').map(r => r[5]), ['1/5*y','0'])

// Draw the two matched histories. The title and legend describe this fixture.
const ink = '#163046', teal = '#006E69', quiet = '#486272'
const art = [`<svg xmlns="http://www.w3.org/2000/svg" width="940" height="368" viewBox="0 0 940 368" role="img" aria-labelledby="title desc">
<title id="title">Two histories with one visible path</title>
<desc id="desc">At cut three A takes positive one and B negative one. B certifies a return there. Both take the hinge and then negative one. A alone certifies at cut five.</desc>
<rect width="940" height="368" rx="14" fill="#F4F7F7"/>
<g font-family="DejaVu Sans, sans-serif">`]
function label(x,y,word,size=17,color=ink,anchor='middle',weight=400) {
  art.push(`<text x="${x}" y="${y}" font-size="${size}" fill="${color}" text-anchor="${anchor}" font-weight="${weight}">${word}</text>`)
}
label(34,45,'Two histories with one visible path',27,ink,'start',700)
label(906,43,'MANUAL I   /   §4',15,quiet,'end',700)
label(34,89,'Cut',16,quiet,'start')
label(34,120,'Vertex',16,quiet,'start')
label(146,89,'0',16,quiet)
label(146,120,chains[0][0][3],19)
const x = k => 146+137*k
for (const [,k,,,to] of chains[0]) {
  label(x(k),89,k,16,quiet)
  label(x(k),120,to,19)
}
chains.forEach((path,i) => {
  const y = 181+75*i
  label(34,y+7,i ? 'B' : 'A',23,ink,'start',700)
  art.push(`<path d="M146 ${y}H831" stroke="#9AB5B7" stroke-width="2"/>
<circle cx="146" cy="${y}" r="6" fill="${ink}"/>`)
  for (const [,k,token,,,tip] of path) {
    const hit = tip === '1'
    art.push(`<rect x="${x(k)-45}" y="${y-24}" width="90" height="48" rx="9" fill="${hit ? teal : '#FFFFFF'}" stroke="${hit ? teal : '#A4B8BE'}"/>`)
    label(x(k),y+7,token.replace('-','−'),20,hit?'white':ink,'middle',700)
  }
})
art.push(`<rect x="34" y="312" width="23" height="23" rx="5" fill="${teal}"/>`)
label(72,330,'Fresh return',17,teal,'start',700)
label(283,330,'0_H marks the structural hinge. Both rows end with the same input.',16,quiet,'start')
art.push('</g></svg>\n')
writeFileSync(join(dir,'return.svg'),art.join('\n'))
