//! Declarative, bounded native execution. A local measurement receives
//! committed snapshots only. No read term can request an edge or an event.
use super::{frontier::inputs, gates, live, weighted, Bound};
use ao_runtime::mapped::{Action, Fabric, Input};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

type Result<T> = std::result::Result<T, String>;

#[derive(Default)]
struct Read {
    region: Option<(u16, u16)>,
    projection: Option<(Vec<usize>, i32)>,
}

pub(super) fn vertices(word: &str) -> Result<u16> {
    let mut set = 0;
    let list = word
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or("expected a vertex set")?;
    if list.is_empty() {
        return Ok(set);
    }
    for member in list.split(',') {
        if member.len() != 4 || !member.bytes().all(|x| matches!(x, b'0' | b'1')) {
            return Err("expected four binary digits".into());
        }
        let v = u8::from_str_radix(member, 2).map_err(|_| "vertex")?;
        if set & (1 << v) != 0 {
            return Err("duplicate vertex".into());
        }
        set |= 1 << v;
    }
    Ok(set)
}

fn setup(src: &str) -> Result<(String, BTreeMap<String, Read>)> {
    let mut body = String::new();
    let mut reads: BTreeMap<String, Read> = BTreeMap::new();
    for line in src.lines() {
        let words: Vec<_> = line.split_whitespace().collect();
        match words.as_slice() {
            ["region", name, set] | ["move", name, set, "->", _] => {
                let read = reads.entry(name.to_string()).or_default();
                let old = vertices(set)?;
                let new = if words.len() == 3 {
                    old
                } else {
                    vertices(words[4])?
                };
                if read.region.replace((old, new)).is_some() {
                    return Err("duplicate region".into());
                }
            }
            ["view", name, axes @ .., "mod", m] => {
                let modulus = m.parse::<i32>().map_err(|_| "invalid modulus")?;
                if modulus <= 0 || !(1..=4).contains(&axes.len()) {
                    return Err("invalid projection".into());
                }
                let mut order = Vec::new();
                for e in axes {
                    let idx = ["E1", "E2", "E3", "E4"]
                        .iter()
                        .position(|x| x == e)
                        .ok_or("invalid view axis")?;
                    if order.contains(&idx) {
                        return Err("reused view axis".into());
                    }
                    order.push(idx);
                }
                if reads
                    .entry(name.to_string())
                    .or_default()
                    .projection
                    .replace((order, modulus))
                    .is_some()
                {
                    return Err("duplicate view".into());
                }
            }
            _ => {
                body.push_str(line);
                body.push('\n');
            }
        }
    }
    Ok((body, reads))
}

#[derive(Default, Copy, Clone)]
struct Point {
    vertex: u8,
    charge: [i32; 4],
    retained: bool,
    bip: bool,
    flip: bool,
    hinge: bool,
    dwell: bool,
}

#[derive(Default)]
struct Census {
    prefixes: u64,
    hinges: u64,
    dwells: u64,
    retained: u64,
    bips: u64,
    flips: u64,
    origin: u64,
    joint: BTreeMap<(u8, u8), u64>,
}

struct Window {
    name: String,
    lo: usize,
    hi: usize,
    read: Read,
    phase: BTreeMap<(i32, i32, i32, u8), u64>,
    crossing: BTreeMap<(i32, i32, i32), u64>,
    closures: u64,
    bips: u64,
    endpoints: u64,
}

impl Window {
    fn accept(&mut self, history: &[Point]) {
        let k = history.len() - 1;
        if k <= self.lo || k > self.hi {
            return;
        }
        let last = history[k];
        self.closures += u64::from(last.retained);
        self.bips += u64::from(last.bip);
        if k != self.hi {
            return;
        }
        self.endpoints += 1;
        let start = history[self.lo];
        if let Some((old, new)) = self.read.region {
            // Signed unit occupancy. A moving read uses a single transition.
            // The old membership is applied to both endpoints for crossing.
            let inside = |mask: u16, v: u8| i32::from((mask >> v) & 1);
            let cross = inside(old, start.vertex) - inside(old, last.vertex);
            let sweep = inside(new, last.vertex) - inside(old, last.vertex);
            let change = inside(old, start.vertex) - inside(new, last.vertex);
            *self.crossing.entry((cross, sweep, change)).or_default() += 1;
        }
        self.project(std::array::from_fn(|i| last.charge[i] - start.charge[i]), 1);
    }
    fn project(&mut self, d: [i32; 4], n: u64) {
        if let Some((axes, modulus)) = &self.read.projection {
            let full = d.iter().map(|v| v * v).sum::<i32>();
            let shown = axes.iter().map(|&i| d[i] * d[i]).sum::<i32>();
            let direction = axes
                .iter()
                .enumerate()
                .fold(0u8, |s, (bit, &i)| s | (u8::from(d[i] < 0) << bit));
            *self
                .phase
                .entry((full, shown, shown % modulus, direction))
                .or_default() += n;
        }
    }
}

// For the displacement projection only, the next allowed input depends on
// this vertex and the final signed axis, or the zero fibre. Each level
// generates transitions from actual native representatives. No such merge
// is valid for a return certificate, a reclosure, a flip or a transfer.
struct Class {
    owner: Fabric,
    displacements: BTreeMap<[i32; 4], u64>,
}
fn projection_only(
    site: usize,
    f: &Fabric,
    signed: i8,
    mut windows: Vec<Window>,
    end: usize,
) -> Result<String> {
    if windows
        .iter()
        .any(|w| w.lo != 0 || w.read.region.is_some() || w.read.projection.is_none())
    {
        return Err("support requires endpoint views from cut zero only".into());
    }
    // There are at most 9^19 continuations after the seed in this profile.
    let mut d = [0; 4];
    d[usize::from(signed.unsigned_abs()) - 1] = i32::from(signed.signum());
    let mut classes = BTreeMap::from([(
        (f.states()[site].vertex.bits(), signed),
        Class {
            owner: f.clone(),
            displacements: BTreeMap::from([(d, 1u64)]),
        },
    )]);
    let mut out = String::new();
    for k in 1..=end {
        let mut total = 0u64;
        let mut next: BTreeMap<(u8, i8), Class> = BTreeMap::new();
        for c in classes.values() {
            let m = c.displacements.values().sum::<u64>();
            total += m;
            for w in windows.iter_mut().filter(|w| w.hi == k) {
                for (&d, &n) in &c.displacements {
                    w.project(d, n);
                }
            }
            if k == end {
                continue;
            }
            for event in inputs(&c.owner, site)? {
                let mut advanced = c.owner.clone();
                advanced
                    .commit(Action::Local(site, event))
                    .map_err(|e| format!("support refusal {e:?}"))?;
                let code = match event {
                    Input::Edge(axis, sign) => (axis.index() as i8 + 1) * sign.sign_i8(),
                    Input::Dwell | Input::Hinge => 0,
                };
                let key = (advanced.states()[site].vertex.bits(), code);
                let target = next.entry(key).or_insert_with(|| Class {
                    owner: advanced,
                    displacements: BTreeMap::new(),
                });
                for (&d, &n) in &c.displacements {
                    let mut dest = d;
                    if let Input::Edge(a, s) = event {
                        dest[a.index()] += i32::from(s.sign_i8())
                    }
                    *target.displacements.entry(dest).or_default() += n;
                }
            }
        }
        writeln!(
            out,
            "support k={k} prefixes={total} classes={}",
            classes.len()
        )
        .unwrap();
        classes = next;
    }
    for w in windows {
        for ((full, shown, phase, dir), n) in &w.phase {
            writeln!(
                out,
                "projection name={} q4={full} q={shown} phase={phase} sign_bits={dir} count={n}",
                w.name
            )
            .unwrap();
        }
    }
    Ok(out)
}

struct Scan {
    ledger: Option<String>,
    site: usize,
    cuts: Vec<Census>,
    reads: Vec<Window>,
    history: Vec<Point>,
    union: u64,
    union_bips: u64,
}

impl Scan {
    fn visit(&mut self, f: &Fabric, event: Input, parent: u64) -> Result<()> {
        let s = &f.states()[self.site];
        let k = self.history.len();
        if s.cut != k as i64 {
            return Err("nonconsecutive local cut".into());
        }
        let prev = self.history[k - 1];
        let tip = s.tip.filter(|t| t.cut == s.cut);
        let mut pt = Point {
            vertex: s.vertex.bits(),
            charge: prev.charge,
            retained: tip.is_some(),
            bip: tip.is_some_and(|v| v.reclosures > 0),
            flip: tip.is_some_and(|v| v.flipped),
            ..Point::default()
        };
        match event {
            Input::Edge(axis, sign) => {
                pt.charge[axis.index()] += i32::from(sign.sign_i8());
            }
            Input::Hinge => pt.hinge = true,
            Input::Dwell => pt.dwell = true,
        }
        // This optional ledger reads the same committed snapshots as the
        // census. IDs index outcomes and never enter the native frontier.
        let id = if let Some(log) = &mut self.ledger {
            let id = super::manuscript::extend(parent, event);
            writeln!(log, "{k}\t{id}\t{parent}\t{}\t{:04b}\t{:04b}\t{}\t{}\t{}",
                     super::manuscript::token(event), prev.vertex, pt.vertex,
                     u8::from(pt.retained), u8::from(pt.bip), u8::from(pt.flip)).unwrap();
            id
        } else {
            0
        };
        self.history.push(pt);
        let row = &mut self.cuts[k];
        row.prefixes += 1;
        row.hinges += u64::from(pt.hinge);
        row.dwells += u64::from(pt.dwell);
        row.retained += u64::from(pt.retained);
        row.bips += u64::from(pt.bip);
        row.flips += u64::from(pt.flip);
        row.origin += u64::from(pt.vertex == 0);
        *row.joint.entry((prev.vertex, pt.vertex)).or_default() += 1;
        // Each visited prefix is the occurrence. Union reads count it once.
        if pt.retained && self.reads.iter().any(|r| r.lo < k && k <= r.hi) {
            self.union += 1;
            self.union_bips += u64::from(pt.bip);
        }
        for read in &mut self.reads {
            read.accept(&self.history);
        }
        if k + 1 < self.cuts.len() {
            for input in inputs(f, self.site)? {
                let mut next = f.clone();
                next.commit(Action::Local(self.site, input))
                    .map_err(|e| format!("native refusal {e:?}"))?;
                self.visit(&next, input, id)?;
            }
        }
        self.history.pop();
        Ok(())
    }

    fn summary(&self) -> String {
        let mut out = String::new();
        for (k, r) in self.cuts.iter().enumerate().skip(1) {
            writeln!(
                out,
                "cut k={k} prefixes={} hinge={} dwell={} retained={} bips={} flips={} at_origin={}",
                r.prefixes, r.hinges, r.dwells, r.retained, r.bips, r.flips, r.origin
            )
            .unwrap();
            let mut den = [0u64; 16];
            for (&(x, _), &count) in &r.joint {
                den[x as usize] += count;
            }
            for (&(x, y), &count) in &r.joint {
                writeln!(
                    out,
                    "transition k={k} from={x:04b} to={y:04b} count={count} total={}",
                    den[x as usize]
                )
                .unwrap();
            }
        }
        for w in &self.reads {
            writeln!(
                out,
                "window name={} start={} end={} endpoints={} retained={} bips={}",
                w.name, w.lo, w.hi, w.endpoints, w.closures, w.bips
            )
            .unwrap();
            for ((cross, sweep, net), n) in &w.crossing {
                writeln!(
                    out,
                    "occupancy name={} cross={cross} sweep={sweep} outward={net} count={n}",
                    w.name
                )
                .unwrap();
            }
            for ((full, shown, phase, dir), n) in &w.phase {
                writeln!(out,"projection name={} q4={full} q={shown} phase={phase} sign_bits={dir} count={n}",w.name).unwrap();
            }
        }
        writeln!(
            out,
            "union retained={} bips={}",
            self.union, self.union_bips
        )
        .unwrap();
        out
    }
}

fn local(
    p: &live::Program,
    b: &Bound<'_>,
    mut views: BTreeMap<String, Read>,
    support: bool,
    ledger: bool,
) -> Result<String> {
    let [site] = b.seeds.as_slice() else {
        return Err("one initial owner required".into());
    };
    if b.roots.len() != 1
        || !p.plan.routes.is_empty()
        || !p.plan.contacts.is_empty()
        || !p.plan.relations.is_empty()
    {
        return Err("incomplete or unmatched local relations".into());
    }
    let (decl, signed) = p.plan.seeds[0];
    let coord = &p.plan.topology.declarations[decl].0;
    let mut reads = Vec::new();
    let mut end = 0;
    for (name, (a, u, v)) in &p.plan.windows {
        if a != coord || *u < 0 || *v > (if support { 20 } else { 8 }) {
            return Err("outside local cut bounds (8 full, 20 support)".into());
        }
        let read = views.remove(name).unwrap_or_default();
        if read.region.is_some_and(|(a, b)| a != b) && v - u != 1 {
            return Err("a membership change needs adjacent snapshots".into());
        }
        end = end.max(*v as usize);
        reads.push(Window {
            name: name.clone(),
            lo: *u as usize,
            hi: *v as usize,
            read,
            phase: BTreeMap::new(),
            crossing: BTreeMap::new(),
            closures: 0,
            bips: 0,
            endpoints: 0,
        });
    }
    if end == 0 || reads.len() > 32 || !views.is_empty() {
        return Err("expected 1..32 resolved read windows".into());
    }
    if support {
        return projection_only(*site, &b.initial, signed, reads, end);
    }
    let mut scan = Scan {
        ledger: ledger.then(|| String::from("k\tid\tparent\ttoken\tbefore\tafter\ttip\tbip\tflip\n")),
        site: *site,
        cuts: (0..=end).map(|_| Census::default()).collect(),
        reads,
        history: vec![Point::default()],
        union: 0,
        union_bips: 0,
    };
    let state = &b.initial.states()[*site];
    let event = Input::Edge(
        state.incoming.axis().ok_or("seed missing")?,
        if signed > 0 {
            afc_core::LocalContrast::Pos
        } else {
            afc_core::LocalContrast::Neg
        },
    );
    scan.visit(&b.initial, event, 0)?;
    Ok(scan.ledger.take().unwrap_or_else(|| scan.summary()))
}

struct LocalSource {
    source: String,
    program: live::Program,
    domain: Option<u16>,
    support: bool,
    views: BTreeMap<String, Read>,
}

fn prepare(src: &str) -> Result<LocalSource> {
    let mut domain = None;
    let mut support = false;
    let mut declarations = String::new();
    for line in src.lines() {
        if line == "read support" {
            if support {
                return Err("duplicate support read".into());
            }
            support = true;
        } else if let Some(s) = line.strip_prefix("domain ") {
            if domain.replace(vertices(s.trim())?).is_some() {
                return Err("duplicate domain".into());
            }
        } else {
            declarations.push_str(line);
            declarations.push('\n');
        }
    }
    let (body, views) = setup(&declarations)?;
    let source = if body.starts_with("realize ") {
        body
    } else {
        format!("realize open\n{body}")
    };
    let p = live::Program::compile(&source)?;
    Ok(LocalSource { source, program: p, domain, support, views })
}

// Same native traversal as "prefixes". Consume the whole run before
// exposing anything to the read scope. There is no event callback to it.
/// Reuse the ordinary scene parser for a passive read of the declared
/// snapshots. No observer fields are added to a committed event.
pub(super) fn memberships(src: &str, end: usize) -> Result<BTreeMap<String, (u16, u16)>> {
    let data = prepare(src)?;
    data.views.into_iter().map(|(name, view)| {
        let (_, lo, hi) = data.program.plan.windows.get(&name).ok_or("unbound membership")?;
        if hi - lo != 1 || *hi as usize != end {
            return Err("the transport projection needs one common terminal cut".into());
        }
        Ok((name, view.region.ok_or("missing before/after memberships")?))
    }).collect()
}

pub(super) fn committed(src: &str) -> Result<(String, usize)> {
    let LocalSource { source: _, program: p, domain, support, views } = prepare(src)?;
    if support {
        return Err("full local cuts required".into());
    }
    let horizon = p.plan.windows.values().map(|w| w.2).max().ok_or("no window")?;
    let b = Bound::mount_domain(&p.plan, Some(&p.mask), domain)?;
    let ledger = local(&p, &b, views, false, true)?;
    Ok((ledger, horizon as usize))
}

pub fn run(src: &str, ledger: bool) -> Result<()> {
    if ledger && src.lines().any(|s| {
        s == "read support" || s.starts_with("Q4 ") || s.starts_with("screen ")
    }) {
        return Err("prefixes require a local scene with full native cuts".into());
    }
    // Dispatch only by grammar. No source name, record number or answer.
    if src.lines().any(|s| s.starts_with("Q4 ")) {
        return weighted::run(src);
    }
    if src.lines().any(|s| s.starts_with("screen ")) {
        return gates::run(src);
    }
    let LocalSource { source, program: p, domain, support, views } = prepare(src)?;
    let b = Bound::mount_domain(&p.plan, Some(&p.mask), domain)?;
    if p.plan.seeds.is_empty() {
        return Err("missing initial owner".into());
    }
    if b.seeds.len() == 1 {
        print!("{}", local(&p, &b, views, support, ledger)?);
        return Ok(());
    }
    if ledger || support || !views.is_empty() {
        return Err("local views require a single seeded site".into());
    }
    let maps = p.interfaces(&b)?;
    if maps.is_empty()
        || maps.len() != p.plan.contacts.len()
        || maps.len() != p.plan.relations.len()
    {
        return Err("bind each contact and comparison exactly once".into());
    }
    let mut participating = BTreeSet::new();
    for m in &maps {
        participating.extend([m.from, m.to]);
        participating.extend(m.outer);
    }
    if participating.len() != b.roots.len()
        || p.plan
            .windows
            .keys()
            .any(|name| !p.plan.relations.iter().any(|m| &m.scope == name))
    {
        return Err("unbound owner or unused window".into());
    }
    if let [m] = maps.as_slice() {
        if m.window.1 > 6 {
            if m.outer.is_some() {
                let (counts, witnesses) = b.initial.representatives(*m, false)?;
                let mut tried = vec![[0u64; 2]; counts.len()];
                for claim in witnesses.candidates {
                    tried[claim.cut as usize - 1][usize::from(claim.outer_cut.is_some())] += 1;
                }
                println!("k,left,right,hits,negative,zero,positive,applied_negative,applied_zero,applied_positive,samples_open,samples_closed");
                for (k, (row, pair)) in counts.iter().zip(tried).enumerate() {
                    println!(
                        "{},{},{},{},{},{},{},{},{},{},{},{}",
                        k + 1,
                        row.left,
                        row.right,
                        row.hits,
                        row.signed[0],
                        row.signed[1],
                        row.signed[2],
                        row.applied[0],
                        row.applied[1],
                        row.applied[2],
                        pair[0],
                        pair[1]
                    );
                }
                return Ok(());
            }
            return live::timing(&source, false);
        }
    }
    live::run(&source, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SINGLE: &str = "realize open\n0|- t = 3:4:6\n0|- initial t +1\n0 ⊢ (B, ∂_T B, (0,4])\n";
    fn result(src: &str) -> Result<String> {
        let (body, reads) = setup(src)?;
        let p = live::Program::compile(&body)?;
        local(
            &p,
            &Bound::mount_with(&p.plan, Some(&p.mask))?,
            reads,
            false,
            false,
        )
    }
    #[test]
    fn reads_cannot_steer() {
        let a = result(SINGLE).unwrap();
        let alt = result(&(SINGLE.to_owned() + "view B E4 E1 mod 7\nregion B {0000}\n")).unwrap();
        assert_eq!(
            a.lines()
                .filter(|s| !s.starts_with("union"))
                .collect::<Vec<_>>(),
            alt.lines()
                .filter(|s| !s.starts_with("union")
                    && !s.starts_with("projection")
                    && !s.starts_with("occupancy"))
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn reject_spurious_readers_and_events() {
        for s in [
            "lag +2",
            "view A E2 mod 3",
            "view B E2 E2 mod 5",
            "view B E3 mod 0",
            "region B {0000,0000}",
            "move B {0000} -> {0001}",
            "schedule +1",
            "trajectory +2",
            "transfer B at 3",
        ] {
            assert!(result(&format!("{SINGLE}{s}")).is_err(), "{s}");
        }
    }
}
