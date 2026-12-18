// Each child sees a private paper and plan set. A refusal must reach the
// intended check and leave both publication files absent.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {copyFileSync,existsSync,mkdirSync,mkdtempSync,readFileSync,readdirSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';

const [ao,paper,folder,...extra] = process.argv.slice(2);
assert(ao && paper && folder && !extra.length,'usage: node challenges.mjs AO AOD.ao main/book/r06');
const room = mkdtempSync(join(tmpdir(),'aod-r06-'));
const native = join(room,'ao');
const plans = join(room,'plans');
const inputs = new Map();
let refused = 0;
function challenge(name,file,pattern,replacement,diagnostic) {
    const original = inputs.get(file);
    assert.equal(typeof original,'string',file);
    const edited = original.replace(pattern,replacement);
    assert.notEqual(edited,original,'missing edit in '+name);
    const path = join(room,file);
    writeFileSync(path,edited);
    const r = spawnSync(native,['book','paper.ao',name,'--derive','plans'],{
        cwd:room,env:{LC_ALL:'C'},timeout:40000,encoding:'utf8'
    });
    writeFileSync(path,original);
    assert.ifError(r.error);
    assert.equal(r.signal,null,name);
    assert.notEqual(r.status,0,name);
    assert.equal(r.stdout,'',name);
    assert(r.stderr.includes(diagnostic),name+' expected '+diagnostic+' but received '+r.stderr);
    for (const output of ['Main.html','book.json']) assert(!existsSync(join(room,name,output)),name+' published '+output);
    refused++;
}

try {
    copyFileSync(ao,native);
    mkdirSync(plans);
    inputs.set('paper.ao',readFileSync(paper,'utf8'));
    for (const file of readdirSync(folder).filter(s=>s.endsWith('.ao'))) {
        inputs.set(join('plans',file),readFileSync(join(folder,file),'utf8'));
    }
    for (const [file,source] of inputs) writeFileSync(join(room,file),source);

    // Delete a leaf so that completeness itself must reject the edit.
    challenge('omitted','plans/origin.ao',/^derive <eq:free-seat-hinge-provenance>[^]*?^end\n/m,'',
        'no derivation for eq:free-seat-hinge-provenance');
    challenge('display','paper.ao','A scripts(arrow.l.r)_mu Omega','A scripts(arrow.l.r)_mu A',
        'display changed or unbound at equation:Title:01');
    challenge('macro','paper.ao','#let aod-curl-support = ($Pi (p":"q) = q^p + q.$).body','#let aod-curl-support = ($Pi (p":"q) = q^p - q.$).body',
        'display changed or unbound at typst/preamble.typ');

    challenge('schema','paper.ao','#let SADARop = $frak(S)$','#let SADARop = $frak(T)$',
        'display changed or unbound at typst/lib/aod_schema.typ');

    // Preserve the amount, cut and vertex while substituting another owner.
    challenge('owner','plans/shed.ao','Post(sender, postCut, postVertex)','Post(portReceiver, postCut, postVertex)',
        "eq:shed-continuation-witness at 'require beforeOwner == afterOwner': failed structural comparison");
    challenge('stokes','plans/flux.ao','relation surface = cutEnds fold by k region sum side as boundary',
        'relation reversedEnds = cutEnds calc oppositeSide = -side\n  relation surface = reversedEnds fold by k region sum oppositeSide as boundary',
        "eq:afc-stokes-used at 'verify stokes divergence == within + boundary': failed relation check");
    challenge('fourier','plans/spectral.ao','calc vx = A*c - B*s','calc vx = A*c + B*s',
        "eq:fourier-inversion at 'verify recovery x == vr': failed relation check");

    // Distinguish conservation of scalar pressure from reversal of incidence.
    challenge('pressure','plans/shed.ao','part loadBack = reflected.2','part preservedLoad = reflected.2\n  calc loadBack = -preservedLoad',
        "eq:packet-recipient-three-outcomes at 'check loadBack > 0': failed equality or bound");
    challenge('direction','plans/shed.ao','calc reverseIncidence = -directionIn','calc reverseIncidence = directionIn',
        "eq:packet-recipient-three-outcomes at 'check reflectedSadar + incidentSadar == 0': failed equality or bound");
    challenge('role','plans/shed.ao','Packet(openRole, offResonance, incidence)','Packet(seatedRole, offResonance, incidence)',
        "eq:packet-recipient-three-outcomes at 'require seatPass == openRole': failed structural comparison");

    challenge('removal','plans/observer.ao','without onlyB = family except linkA','without onlyB = family except linkB',
        "eq:operative-source-removal at 'without emptyB = onlyB except linkB': removal requires one matching member");
    challenge('effect','plans/observer.ao','calc aEffect = both - withoutA','calc aEffect = both - neither',
        "eq:operative-source-removal at 'check active == candidates': failed equality or bound");
    console.log('PASS '+refused+' refused edits with targeted diagnostics and no published page or book');
} finally {
    rmSync(room,{recursive:true,force:true});
}
