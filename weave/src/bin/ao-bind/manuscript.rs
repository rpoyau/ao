//! Single bare owner. Inputs come from the native horizon after the one seed.
//! Run the register step alongside the retained owner; freeze before any read.
use super::{frontier::inputs, scene};
use afc_core::{
    adm_mask_from_boundary, encode_reg_step_op, step_state_word_safe, BlindRegPair,
    BoundaryAdmissibility, LocalContrast, Q4Axis, RelationBinding, ScopeId, REG_STEP_DWELL,
    REG_STEP_HINGE, REG_STEP_NEG, REG_STEP_POS,
};
use ao_runtime::mapped::{Action, Fabric, Input, Site};
use ao_target_x86_64::{sha256_bytes, sha256_hex, JitTier, StatefulStepRxKernel};
use ao_tiny::distinction::{compile, Kind, Setup, View, MAX_READS};
use std::fmt::Write;

type Result<T> = std::result::Result<T, String>;
#[derive(Clone)]
struct Event {
    id: u64,
    parent: u64,
    cut: usize,
    input: Input,
    first: usize,
    dwell: u32,
    before: u8,
    after: u8,
    start: u64,
    hinge: u64,
    bip: bool,
    flip: bool,
    local_returns: u64,
}

pub(super) fn token(x: Input) -> String {
    match x {
        Input::Edge(a, s) => format!("{:+}", s.sign_i8() * (a.index() as i8 + 1)),
        Input::Hinge => "0_H".into(),
        Input::Dwell => "0_D".into(),
    }
}
fn encoding(x: Input) -> u64 {
    match x {
        Input::Edge(a, LocalContrast::Neg) => encode_reg_step_op(REG_STEP_NEG, a),
        Input::Edge(a, LocalContrast::Pos) => encode_reg_step_op(REG_STEP_POS, a),
        Input::Hinge => REG_STEP_HINGE,
        Input::Dwell => REG_STEP_DWELL,
    }
}
// A run-local prefix key. Root 0, then one nonzero base-11 digit per cut.
// Scope, coordinate and owner remain separate. Twelve cuts fit in u64.
pub(super) fn extend(id: u64, x: Input) -> u64 {
    id * 11
        + match x {
            Input::Edge(a, s) => 1 + a.index() as u64 + 4 * u64::from(s == LocalContrast::Neg),
            Input::Hinge => 9,
            Input::Dwell => 10,
        }
}

struct Scan {
    kernel: Option<StatefulStepRxKernel>,
    end: usize,
    records: Vec<Event>,
}
impl Scan {
    fn visit(
        &mut self,
        f: &Fabric,
        state: BlindRegPair,
        id: u64,
        depth: usize,
        input: Input,
    ) -> Result<()> {
        let mut branch = f.clone();
        branch
            .commit(Action::Local(0, input))
            .map_err(|e| format!("native refusal {e:?}"))?;
        let [m] = branch.motions() else {
            return Err("one transition expected".into());
        };
        let mask = adm_mask_from_boundary(&m.mask);
        let op = encoding(input);
        let expected = step_state_word_safe(state, op, mask);
        let next = if let Some(kernel) = &self.kernel {
            kernel.step(state, op, mask)
        } else {
            expected
        };
        if next != expected
            || m.before.vertex.bits() != state.vertex_bits()
            || m.after.vertex.bits() != next.vertex_bits()
            || m.after.cut != depth as i64 + 1
        {
            return Err("register and retained owner diverged".into());
        }
        if self.records.len() >= 40000 {
            return Err("prefix limit exceeded, narrow the domain or window".into());
        }
        let eid = extend(id, input);
        let mut record = Event {
            id: eid,
            parent: id,
            cut: depth + 1,
            input,
            first: 0,
            dwell: 0,
            before: state.vertex_bits(),
            after: next.vertex_bits(),
            start: 0,
            hinge: 0,
            bip: false,
            flip: false,
            local_returns: m.after.local_returns,
        };
        if let Some(tip) = m.after.tip.filter(|r| r.cut == m.after.cut) {
            if !(0 < tip.first && tip.first < tip.hinge && tip.hinge < tip.cut)
                || tip.scope != m.after.scope
                || tip.anchor != m.after.anchor
                || tip.retained_start != m.after.vertex
            {
                return Err("unbound native tip".into());
            }
            record.first = tip.first as usize;
            record.dwell = m.after.completed_dwell;
            record.start = eid / 11u64.pow((tip.cut - tip.first) as u32);
            record.hinge = eid / 11u64.pow((tip.cut - tip.hinge) as u32);
            record.bip = tip.reclosures > 0;
            record.flip = tip.flipped;
        }

        self.records.push(record);
        if depth + 1 < self.end {
            for x in inputs(&branch, 0)? {
                self.visit(&branch, next, eid, depth + 1, x)?;
            }
        }
        Ok(())
    }
}
fn execute(setup: &Setup, end: usize, jit: bool) -> Result<Vec<Event>> {
    let site = Site {
        scope: ScopeId::ROOT,
        anchor: setup.anchor,
        boundary: BoundaryAdmissibility::UNIFORM_OPEN,
    };
    let binding = RelationBinding {
        arena: 1,
        site: 1,
        root: 1,
        parents: 0,
    };
    let mut f = Fabric::bound_terms(&[site], &[], &[], &[binding], &[None])
        .map_err(|e| format!("binding {e:?}"))?;
    if let Some(vertices) = &setup.domain {
        f.bind_domain(scene::vertices(vertices)?)
            .map_err(|e| format!("domain {e:?}"))?;
    }
    let kernel = if jit {
        let k = StatefulStepRxKernel::compile_for_tier(JitTier::Tier0Portable)
            .map_err(|e| format!("JIT {e:?}"))?;
        let proof = k.proof();
        if !proof.never_rwx || proof.perm_after != "r-xp" {
            return Err("missing W^X proof".into());
        }
        eprintln!(
            "AO RX {} {} {} -> {}",
            proof.tier.name(),
            proof.sha256_hex,
            proof.perm_before,
            proof.perm_after
        );
        Some(k)
    } else {
        None
    };
    let mut scan = Scan {
        kernel,
        end,
        records: vec![],
    };
    let seed = Input::Edge(
        Q4Axis::ALL[setup.signed.unsigned_abs() as usize - 1],
        if setup.signed > 0 {
            LocalContrast::Pos
        } else {
            LocalContrast::Neg
        },
    );
    scan.visit(&f, BlindRegPair::ZERO, 0, 0, seed)?;
    Ok(scan.records)
}
// Only the frozen, parent-before-child event stream is visible here. The
// stack contains one summary per active ancestor, never a second walk.
#[derive(Clone, Copy, Default)]
struct History {
    id: u64,
    origin: u64,
    last: u64,
    last_cut: usize,
    phase: usize,
    counts: [usize; MAX_READS],
    traversals: usize,
    // Whole-prefix sign language: after the first edge, H then D*.
    open: bool,
}
fn tabulate(setup: &Setup, view: &View, events: &[Event]) -> Result<String> {
    use Kind::*;
    let mut out = String::from(
        "anchor\tscope\towner\tk\tid\tparent\ttoken\tbefore\tafter\tstart\thinge\ttip\tbip\tflip",
    );
    for p in &view.readings {
        write!(out, "\tread.{}", p.label).unwrap()
    }
    for (n, ty) in &view.projections {
        match ty {
            Closure => write!(out, "\t{n}.id\t{n}.dwell\t{n}.traversals\t{n}.phase"),
            Reclosure => write!(out, "\t{n}\t{n}.previous\t{n}.separation"),
            Wave => write!(out, "\t{n}.origin"),
            _ => write!(out, "\t{n}"),
        }
        .unwrap()
    }
    out.push('\n');
    let domain = setup
        .domain
        .as_deref()
        .map(scene::vertices)
        .transpose()?
        .unwrap_or(u16::MAX);
    let binding = format!(
        "AO/return/v1/{}/{}/{}/{domain}/{}",
        setup.anchor.raw(),
        view.scope,
        setup.owner,
        setup.signed
    );
    let mut stack = vec![History::default()];
    for r in events {
        let k = r.cut;
        stack.truncate(k);
        let prev = *stack.last().ok_or("missing root")?;
        if stack.len() != k || prev.id != r.parent {
            return Err("broken parent chain".into());
        }
        let fresh = r.start != 0;
        let mut h = prev;
        h.id = r.id;
        h.traversals += usize::from(matches!(r.input, Input::Edge(..)));
        h.open = match k {
            1 => true,
            2 => r.input == Input::Hinge,
            _ => prev.open && r.input == Input::Dwell,
        };
        let mut seal = String::new();
        let mut legs = 0;
        if fresh {
            // Summary just before the certified opening, excluding earlier legs.
            let at = r.first;
            if at == 0
                || at + 1 >= k
                || stack[at].id != r.start
                || stack[at + 1].id != r.hinge
                || (k - at - 2) != r.dwell as usize
                || r.bip != (prev.last != 0)
            {
                return Err("tip disagrees with retained ancestry".into());
            }
            legs = h.traversals - stack[at - 1].traversals;
            if legs < 2 {
                return Err("closure without two witnessed legs".into());
            }
            h.phase += 1;
            if h.origin == 0 {
                h.origin = r.id
            }
            h.last = r.id;
            h.last_cut = k;
            // Base-11 keys encode the complete ordered prefix injectively
            // at this bounded depth. Clips and labels never enter identity.
            let trace = format!(
                "{binding}/{}/{}/{}/{}/{}",
                r.start, r.hinge, r.id, r.after, r.dwell
            );
            seal = sha256_hex(&sha256_bytes(trace.as_bytes()));
        }
        write!(
            out,
            "{:02o}_8\t{}\t{}\t{k}\t{}\t{}\t{}\t{:04b}\t{:04b}\t{}\t{}\t{}\t{}\t{}",
            setup.anchor.raw(),
            view.scope,
            setup.owner,
            r.id,
            r.parent,
            token(r.input),
            r.before,
            r.after,
            r.start,
            r.hinge,
            u8::from(fresh),
            u8::from(r.bip),
            u8::from(r.flip)
        )
        .unwrap();
        for p in &view.readings {
            let ok = prev.open
                && k >= 3
                && (k == 3 || p.extra_dwell)
                && matches!(r.input,Input::Edge(_,sgn) if (sgn.sign_i8()!=setup.signed.signum())==p.mirror);
            write!(out, "\t{}", u8::from(ok)).unwrap()
        }
        for (j, (_, ty)) in view.projections.iter().enumerate() {
            match ty {
                Closure if fresh => write!(out, "\t{seal}\t{}\t{legs}\t{}", r.dwell, h.phase),
                Closure => write!(out, "\t-\t-\t-\t{}", h.phase),
                Monon => write!(out, "\t{}", u8::from(fresh && legs == 2)),
                Reclosure if r.bip => write!(out, "\t1\t{}\t{}", prev.last, k - prev.last_cut),
                Reclosure => write!(out, "\t0\t-\t-"),
                Wave if h.phase >= 2 => write!(out, "\t{}", h.origin),
                Wave => write!(out, "\t-"),
                Wavelet => write!(
                    out,
                    "\t{}",
                    u8::from(r.bip && prev.last_cut < k && h.phase >= 2)
                ),
                Bip(w) => {
                    h.counts[j] += usize::from(r.bip && w.contains(k as i64));
                    write!(out, "\t{}", h.counts[j])
                }
            }
            .unwrap()
        }
        stack.push(h);
        out.push('\n');
    }
    Ok(out)
}
pub fn run(code: &str, jit: bool) -> Result<()> {
    let (setup, view) = compile(code)?;
    let frozen = execute(&setup, view.window.end() as usize, jit)?;
    print!("{}", tabulate(&setup, &view, &frozen)?);
    Ok(())
}

// Optional observer. Commit exactly the same prefixes, then append the
// existing native counter to each frozen row, including off-origin pairs.
pub fn local_returns(code: &str) -> Result<()> {
    let (setup, view) = compile(code)?;
    let frozen = execute(&setup, view.window.end() as usize, true)?;
    let table = tabulate(&setup, &view, &frozen)?;
    let mut lines = table.lines();
    println!("{}\tlocal_returns", lines.next().ok_or("missing header")?);
    for event in frozen {
        let row = lines.next().ok_or("missing row")?;
        println!("{row}\t{}", event.local_returns);
    }
    Ok(())
}
