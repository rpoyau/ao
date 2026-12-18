// Mutate one statement at a time in disposable copies. A missing input,
// syntax failure or unrelated downstream error cannot satisfy a control.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {copyFileSync,existsSync,mkdirSync,mkdtempSync,readFileSync,readdirSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';

const [ao,paper,folder,...extra] = process.argv.slice(2);
assert(ao && paper && folder && !extra.length,'usage: node challenges.mjs AO AOD.ao main/book/r07');
const room = mkdtempSync(join(tmpdir(),'aod-r07-'));
const native = join(room,'ao');
const inputs = new Map();
const passed = [];
function challenge(name,file,pattern,replacement,diagnostic) {
    const original = inputs.get(file);
    assert.equal(typeof original,'string',file);
    const edited = original.replace(pattern,replacement);
    assert.notEqual(edited,original,'missing edit in '+name);
    const path = join(room,file);
    const target = join(room,name);
    assert(!existsSync(target),'output already exists for '+name);
    writeFileSync(path,edited);
    const result = spawnSync(native,['book','paper.ao',name,'--derive','plans'],{
        cwd:room,env:{LC_ALL:'C'},timeout:45000,encoding:'utf8'
    });
    writeFileSync(path,original);
    assert.ifError(result.error);
    assert.equal(result.signal,null,name);
    assert.notEqual(result.status,0,name+' unexpectedly passed');
    assert.equal(result.stdout,'',name);
    assert(result.stderr.includes(diagnostic),name+' expected '+diagnostic+' but received '+result.stderr);
    for(const output of ['Main.html','book.json']){
        assert(!existsSync(join(target,output)),name+' published '+output);
    }
    passed.push(name);
}

function change(scope,id,name,from,to,claim) {
    const failure = {check:'failed equality or bound',require:'failed structural comparison',verify:'failed relation check'}[claim.split(' ')[0]];
    assert(failure,claim);
    challenge(name,join('plans',scope+'.ao'),from,to,scope+' '+id+" at '"+claim+"': "+failure);
}

try {
    copyFileSync(ao,native);
    mkdirSync(join(room,'plans'));
    inputs.set('paper.ao',readFileSync(paper,'utf8'));
    for(const file of readdirSync(folder).filter(s=>s.endsWith('.ao'))){
        inputs.set(join('plans',file),readFileSync(join(folder,file),'utf8'));
    }
    for(const [file,source] of inputs) writeFileSync(join(room,file),source);

    // Omit a leaf. No dependent statement should fail before the coverage check.
    challenge('omitted','plans/origin.ao',/^derive <eq:free-seat-hinge-provenance>[^]*?^end\n/m,'',
        'no derivation for eq:free-seat-hinge-provenance');
    challenge('display','paper.ao','A scripts(arrow.l.r)_mu Omega','A scripts(arrow.l.r)_mu A',
        'display changed or unbound at equation:Title:01');
    challenge('schema','paper.ao','#let SADARop = $frak(S)$','#let SADARop = $frak(T)$',
        'display changed or unbound at typst/lib/aod_schema.typ');

    // A nullary name carries no coordinate, even one with value zero.
    change('origin','equation:Title:02','zero-as-mark',
        'record nullName = Null()','record nullName = Null(distinctions)',
        'check slots == distinctions');
    change('origin','equation:Title:02','early-event',
        'empty unmarked vertex:Vertex','relation unmarked = occurrences where k == 1',
        'check distinctions == 0');

    // Equal hinge roles do not make the occurrences interchangeable.
    change('origin','eq:support-expression','other-depth',
        'longB = depthsB first -steps','longB = depthsB first steps',
        'check orderB == proposedOrderB');
    change('origin','equation:3:19','hinge-id',
        'pick oHinge = omegaFirst.hinge','pick oHinge = alphaFirst.hinge',
        'require aHinge != oHinge');
    change('origin','eq:single-hinge-symmetric-fixture','drop-hinge',
        'units - (2 * minusSize + 1)','units - (2 * minusSize)',
        'verify deviation extra == dwell');

    // Independently damage normalization, paired sign and symbolic incidence.
    // The last change leaves every measured flux and its numeric sum intact.
    change('flux','eq:afc-stokes-used','row-mass',
        'stochastic = complete calc P = n / rowN','stochastic = complete calc P = n / population',
        'verify rowCheck total == 1');
    change('flux','eq:afc-stokes-used','paired-sign',
        'calc phi = joint - opposite','calc phi = joint + opposite',
        'verify antisymmetric phi + reversed == 0');
    change('flux','eq:afc-stokes-used','formal-cut',
        'calc term = inside * (1-there) * oriented','calc term = inside * there * oriented',
        'verify agreements leftForm == rightForm');

    // Lose crossing orientation, exclude waiting commitments, or ignore membership.
    change('flux','eq:raw-capacity-crossing-count','absolute-flow',
        'orientation = outFlag - inFlag','orientation = outFlag + inFlag',
        'verify slices crossings - signed == 2 * entering');
    change('flux','eq:magnitude-current','skip-pending',
        'loads = partitioned calc unitLoad = unitCapacity','loads = partitioned calc unitLoad = unitCapacity * (1 - waitingFlag)',
        'verify pressures magnitude == unitCapacity * (crossings + pending)');
    change('wave','equation:5:106','lost-role',
        'hasCurrent = 1 - eq(copies,0)','hasCurrent = eq(copies,0)',
        'verify unionFlags included == 1');

    // Shift a cut, duplicate an opening sign, then charge the rung without its hinge.
    change('shed','eq:duration-overhang','rim',
        'future = times where cut > aperture.k','future = times where cut != aperture.k',
        'verify split late == max(0,k - horizon)');
    change('shed','eq:cluster-chiral-parity-split','handedness',
        'secondHand = earliest.rightOpening','secondHand = earliest.leftOpening',
        'check firstHand * secondHand == -1');
    change('shed','eq:fusion-rung-residual','rung',
        'durationUnits = legA + pivotCuts + legB','durationUnits = legA + legB',
        'verify occupied durationUnits == endCut - receiveA - 1');

    // Preserve the vertices while changing incidence, multiplicity or support.
    change('appendix','equation:B:01','square',
        'squares = loops where after != via and far != before','squares = loops where far != before',
        'verify diagonals orders == 2');
    change('appendix','app:rd:eq:path-support','free-words',
        'thirdLetters = count uniqueWords','thirdLetters = count restricted',
        'check thirdLetters == wordCount');
    change('appendix','app:rd:eq:single-hinge-return','dwell-as-hinge',
        'oneHinge = hingeTime','oneHinge = hingeTime + waitingTime',
        'check oneHinge == 1');
    console.log('PASS '+passed.length+' targeted R07 refusals without publication · '+passed.join(', '));
} finally {
    rmSync(room,{recursive:true,force:true});
}
