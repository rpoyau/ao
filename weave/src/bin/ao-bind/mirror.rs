//! Detached orientation audit. Enumerate the two domains independently.
//! The first domain predicts a *set* of admissible mirror continuations.
//! No predicted step or comparator is passed into the second experiment.
use super::{
    frontier::{inputs, Policy},
    lower::Bound,
};
use afc_core::{CarrierAtom, LocalContrast, Q4Axis, Q4Vertex};
use ao_runtime::{
    mapped::{Action, Input},
    motion::Return,
};
use ao_tiny::wiring::Plan;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Letter {
    Edge(Q4Axis, i8),
    Hinge,
    Dwell,
}
impl Letter {
    fn read(i: Input, reverse: bool) -> Self {
        match i {
            Input::Edge(q, s) => Self::Edge(q, if reverse { s.mirror() } else { s }.sign_i8()),
            Input::Hinge => Self::Hinge,
            Input::Dwell => Self::Dwell,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct View {
    vertex: Q4Vertex,
    word: Vec<CarrierAtom>,
    active: u32,
    completed: u32,
    count: u64,
    tip: Option<Return>,
    next: Vec<Letter>,
}

fn domain(
    b: &Bound<'_>,
    site: usize,
    depth: usize,
    predict: bool,
) -> Result<BTreeMap<Vec<Letter>, View>, String> {
    if !b.seeds.is_empty() || b.initial.states().len() > 64 || !(1..=6).contains(&depth) {
        return Err("use an unseeded owner and a mirror depth from 1 to 6".into());
    }
    let mut table = BTreeMap::new();
    let mut stack = vec![(b.initial.clone(), Vec::<Letter>::new())];
    while let Some((f, path)) = stack.pop() {
        for input in inputs(&f, site)? {
            if path.is_empty() && matches!(input, Input::Edge(_, LocalContrast::Pos)) != predict {
                continue;
            }
            let mut child = f.clone();
            child
                .commit(Action::Local(site, input))
                .map_err(|e| format!("mirror {e:?}"))?;
            let s = child.states()[site];
            // Build the held-out signature only after this native cut.
            let mut key = path.clone();
            key.push(Letter::read(input, predict));
            let mut next: Vec<_> = inputs(&child, site)?
                .into_iter()
                .map(|x| Letter::read(x, predict))
                .collect();
            next.sort();
            let view = View {
                vertex: s.vertex,
                active: s.active_dwell,
                completed: s.completed_dwell,
                count: s.local_returns,
                tip: s.tip.map(|mut t| {
                    if predict {
                        t.outward = t.outward.mirror()
                    }
                    t
                }),
                word: child.owners()[site]
                    .node()
                    .carrier
                    .as_slice()
                    .iter()
                    .map(|&x| if predict { x.mirror() } else { x })
                    .collect(),
                next,
            };
            if table.insert(key.clone(), view).is_some() {
                return Err("duplicate prefix".into());
            }
            if key.len() < depth {
                stack.push((child, key))
            }
        }
    }
    Ok(table)
}

pub fn local(p: &Plan, path: &str, depth: usize) -> Result<(), String> {
    let b = Bound::mount(p)?;
    let site = b.site(path)?;
    let expected = domain(&b, site, depth, true)?;
    let actual = domain(&b, site, depth, false)?;
    if expected != actual {
        return Err("mirror prediction mismatch".into());
    }
    println!("cut,matched_pairs,new_return_pairs,reclosure_pairs,singleton_next_sets");
    for k in 1..=depth {
        let mut counts = [0usize; 4];
        for (key, v) in &actual {
            if key.len() != k {
                continue;
            }
            counts[0] += 1;
            if let Some(t) = v.tip.filter(|t| t.cut == k as i64) {
                counts[1] += 1;
                counts[2] += usize::from(t.reclosures > 0);
            }
            counts[3] += usize::from(v.next.len() == 1);
        }
        println!(
            "{k},{},{},{},{}",
            counts[0], counts[1], counts[2], counts[3]
        );
    }
    println!(
        "prefix_pairs={} checked=carrier,hinge,dwell,vertex,tip,chirality,next_set",
        expected.len()
    );
    Ok(())
}

// Compare the same paired placement experiment under global seed reversal.
// Compare multiplicity by event structure, independent of enumeration order.
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Fold {
    scope: u32,
    legs: [(usize, i64, i64, i64, i8); 2],
    outer: (i64, i64, i64, i8),
    pressure: u64,
    lag: Option<i128>,
    attention: Option<i128>,
    next: Vec<(usize, i64, i64, i128)>,
}
fn folded(p: &Plan, depth: usize, cost: u64, reverse: bool) -> Result<Vec<Fold>, String> {
    let b = Bound::mount(p)?;
    let mut rows = Vec::new();
    b.explore(
        None,
        depth,
        Policy::ExclusiveE2 { cost },
        reverse,
        |_, links, f| {
            for state in f.states() {
                if let Some(c) = state.contact {
                    let legs = c.legs.map(|l| {
                        let r = l.child.expect("bound pair");
                        (l.port, r.cut, l.emitted, l.received, r.outward.sign_i8())
                    });
                    let t = c.outer;
                    rows.push(Fold {
                        scope: t.scope.raw(),
                        legs,
                        outer: (t.first, t.hinge, t.cut, t.outward.sign_i8()),
                        pressure: c.pressure,
                        lag: c.lag,
                        attention: c.attention,
                        next: links
                            .iter()
                            .filter(|x| x.parent == t)
                            .map(|x| (x.route, x.leg.emitted, x.leg.received, x.path.x_exo))
                            .collect(),
                    });
                }
            }
        },
    )?;
    rows.sort();
    Ok(rows)
}
pub fn pair(p: &Plan, depth: usize, cost: u64) -> Result<(), String> {
    let mut other = p.clone();
    for seed in &mut other.seeds {
        seed.1 = -seed.1;
    }
    let mut a = folded(p, depth, cost, false)?;
    let b = folded(&other, depth, cost, true)?;
    if a.is_empty() || b.is_empty() {
        return Err("no joined contacts for this comparison".into());
    }
    println!("actual_a={:?}", a[0]);
    println!("actual_b={:?}", b[0]);
    println!("joined_a={} joined_b={}", a.len(), b.len());
    // Test both hypotheses on the same witnesses. The two child signs
    // invert, while the receiving turnstile has its own local orientation.
    for x in &mut a {
        for leg in &mut x.legs {
            leg.4 = -leg.4
        }
    }
    a.sort();
    println!("mirrored_parents_same_outer={}", a == b);
    for x in &mut a {
        x.outer.3 = -x.outer.3;
    }
    a.sort();
    println!("mirrored_parents_inverted_outer={}", a == b);
    Ok(())
}
