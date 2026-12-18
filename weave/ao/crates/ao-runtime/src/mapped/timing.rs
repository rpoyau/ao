//! Factorized DIRECT comparison for a longer observation. Every local alternative is committed natively. The product
//! merges only after each local cut, by complete sequences of retained tips
//! and their durations. Cuts, reclosure counts, pressures and next responses
//! are constant on each product cell. Never use this quotient to fold an
//! owner or to infer axes, chirality, packet placement or a probability.
//! Optional structural examples retain actual complete live owners in a
//! separate bank before pairing and use those full owners exclusively.
//! Lift outcomes make no claim about unsampled members of a class.
use super::relational::{Evaluation, Interface, Run, Tip};
use super::{Fabric, Input, SelfOwner, State};
use crate::coincident::{Direct, Hit, Source};
use crate::motion::Return;
use crate::relations::horizon::{Alternative, Horizon};
use afc_core::HalfOpenWindow;
use afc_core::{BoundaryAdmissibility, CarrierAtom, DwellZero, HingeZero, StepOutcome};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Example {
    pub cut: usize,
    pub words: [String; 2],
    pub hits: Vec<Hit>,
    pub before: i128,
    pub after: i128,
    pub applied: bool,
}
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Count {
    pub left: u64,
    pub right: u64,
    pub hits: u64,
    pub signed: [u64; 3],
    pub applied: [u64; 3],
    pub evidence: BTreeMap<i8, Example>,
}
struct Captured {
    tip: Tip,
    live: (Source, Option<Return>),
}
struct Cell {
    // Full owner per incoming axis. The first native representative is
    // retained before any contact, sign of lag, or receiver can be known.
    captured: BTreeMap<usize, Captured>,
    count: u64,
    live: (Source, Option<Return>),
    word: String,
}
type Classes = BTreeMap<u64, Cell>;
struct Stream {
    capture: bool,
    next_id: usize,
    boundary: BoundaryAdmissibility,
    window: HalfOpenWindow,
    observe: bool,
    word: Vec<i8>,
    levels: Vec<Classes>,
}
impl Stream {
    fn visit(
        &mut self,
        owner: &SelfOwner,
        s: State,
        mut key: u64,
        previous: Option<Source>,
    ) -> Result<(), String> {
        let k = s.cut as usize;
        let live = Source::advance(previous, &s, self.window)?;
        if s.tip.is_some_and(|t| t.cut == s.cut) {
            // The ten-cut comparison admits m <= 7. A nibble stores
            // zero for absence, or 1 + m for the exact fresh duration.
            key |= (1 + u64::from(s.completed_dwell)) << (4 * (k - 1));
        }
        let cell = self.levels[k - 1].entry(key).or_insert_with(|| Cell {
            captured: BTreeMap::new(),
            count: 0,
            live,
            word: if self.observe {
                self.word
                    .iter()
                    .map(|&c| match c {
                        0 => "H".to_owned(),
                        9 => "D".to_owned(),
                        _ => format!("{c:+}"),
                    })
                    .collect::<Vec<_>>()
                    .join("/")
            } else {
                String::new()
            },
        });
        cell.count += 1;
        if self.capture && live.1.is_some() {
            let axis = s.incoming.axis().ok_or("fresh tip lacks an axis")?.index();
            if let std::collections::btree_map::Entry::Vacant(slot) = cell.captured.entry(axis) {
                slot.insert(Captured {
                    tip: Tip {
                        id: self.next_id,
                        state: s,
                        owner: Box::new(*owner),
                    },
                    live,
                });
                self.next_id += 1;
            }
        }
        if k < self.levels.len() {
            let h =
                Horizon::from_owner(owner, &self.boundary).map_err(|_| "invalid shell prefix")?;
            for a in h.iter() {
                let mut child = *owner;
                let id = child.scope();
                let (step, code, outcome) = match a {
                    Alternative::Edge(axis, sign) => (
                        Input::Edge(axis, sign),
                        sign.sign_i8() * (1 + axis.index() as i8),
                        child.step_edge(id, &self.boundary, axis, sign),
                    ),
                    Alternative::Hinge => (
                        Input::Hinge,
                        0,
                        child.step_hinge(id, &self.boundary, HingeZero),
                    ),
                    Alternative::Dwell => (
                        Input::Dwell,
                        9,
                        child.step_dwell(id, &self.boundary, DwellZero),
                    ),
                };
                if outcome != Ok(StepOutcome::Committed) {
                    return Err("local refusal".into());
                }
                self.word.push(code);
                self.visit(
                    &child,
                    s.local(&child, step, self.boundary).after,
                    key,
                    Some(live.0),
                )?;
                self.word.pop();
            }
        }

        Ok(())
    }
    fn run(
        f: &Fabric,
        i: usize,
        n: usize,
        observe: bool,
        capture: bool,
    ) -> Result<Vec<Classes>, String> {
        let o = f.owners.get(i).ok_or("unknown seed")?;
        let s = f.states[i];
        let [CarrierAtom::Contrast(sign)] = o.node().carrier.as_slice() else {
            return Err("need one seeded edge".into());
        };
        if s.cut != 1 || s.tip.is_some() || s.channel.is_some() {
            return Err("need a fresh seed".into());
        }
        let axis = s.incoming.axis().ok_or("seed axis")?;
        let mut x = Self {
            capture,
            next_id: 0,
            boundary: f.sites[i].boundary,
            window: HalfOpenWindow::new(0, n as i64).ok_or("empty comparison")?,
            observe,
            word: vec![(1 + axis.index() as i8) * sign.sign_i8()],
            levels: (0..n).map(|_| BTreeMap::new()).collect(),
        };
        x.visit(o, s, 0, None)?;
        Ok(x.levels)
    }
}
fn band(n: i128) -> usize {
    (n.signum() + 1) as usize
}

impl Fabric {
    /// The 10-cut limit bounds per-site support by 9^9 and any cross
    /// multiplicity by 9^18, within u64. Both directions use local cuts.
    pub fn timing(&self, map: Interface, observe: bool) -> Result<Vec<Count>, String> {
        Ok(self.compare(map, observe, false)?.0)
    }

    /// Evaluate one actual structural alternative per pair of retained timing
    /// signatures and incoming axes. Never expand a fold over its multiplicity.
    pub fn representatives(
        &self,
        map: Interface,
        observe: bool,
    ) -> Result<(Vec<Count>, Evaluation), String> {
        let d = map.outer.ok_or("ordered outer relation required")?;
        if d >= self.states.len()
            || map.from >= self.states.len()
            || map.to >= self.states.len()
            || self.states[d].cut != 0
            || self.sites[d].anchor == self.sites[map.from].anchor
        {
            return Err("invalid representative destination".into());
        }
        self.compare(map, observe, true)
    }

    fn compare(
        &self,
        map: Interface,
        observe: bool,
        capture: bool,
    ) -> Result<(Vec<Count>, Evaluation), String> {
        if !self.ports.is_empty()
            || map.from == map.to
            || map.window.0 != 0
            || !(1..=10).contains(&map.window.1)
        {
            return Err("direct projection requires a fresh pair and (0,v], 1 <= v <= 10".into());
        }
        let n = map.window.1 as usize;
        let mut forks = Run::new(self, observe);
        let a = Stream::run(self, map.from, n, observe, capture)?;
        let b = Stream::run(self, map.to, n, observe, capture)?;
        if capture {
            // Count the actual retained classes and their occupied axes.
            // Never reserve space proportional to the number of full walks.
            let axes = |level: &Classes| level.values().map(|c| c.captured.len()).sum::<usize>();
            let count = a.iter().zip(&b).try_fold(0usize, |n, (left, right)| {
                n.checked_add(axes(left).checked_mul(axes(right))?)
            });
            forks.reserve_representatives(count.ok_or("representative count overflow")?)?;
        }
        let mut result = Vec::new();
        // Each compatible pair inherits the response of its actual prefix
        // class. Neither the numeric contact nor its application is replayed.
        let mut previous = BTreeMap::from([((0u64, 0u64), Direct::new(map.window, 3)?)]);
        for (i, (left, right)) in a.iter().zip(&b).enumerate() {
            let mut row = Count {
                left: left.values().map(|c| c.count).sum(),
                right: right.values().map(|c| c.count).sum(),
                ..Count::default()
            };
            let mut following = BTreeMap::new();
            let prior_mask = (1u64 << (4 * i)) - 1;
            for (&ka, x) in left {
                for (&kb, y) in right {
                    let multiplicity = x.count * y.count;
                    let mut cmp = previous
                        .get(&(ka & prior_mask, kb & prior_mask))
                        .ok_or("missing coupled predecessor")?
                        .clone();
                    // The prior register is invariant on the two prefix
                    // classes. Each fork sees its own two exact tips and
                    // original bindings. The numeric comparison is recorded
                    // for evidence only and never gates a fold.
                    if capture {
                        for l in x.captured.values() {
                            for r in y.captured.values() {
                                let hit = cmp
                                    .clone()
                                    .accept(i as i64 + 1, l.live, r.live)?
                                    .ok_or("missing representative contact")?;
                                forks.branch(map, [&l.tip, &r.tip], hit)?;
                            }
                        }
                    }
                    let before = cmp.current;
                    let applied = cmp.applied;
                    let hit = cmp.accept(i as i64 + 1, x.live, y.live)?;
                    if let Some(h) = hit {
                        row.hits += multiplicity;
                        if let Some(lag) = h.lag {
                            row.signed[band(lag)] += multiplicity;
                        }
                        if observe {
                            cmp.history.push(h);
                        }
                    }
                    let applied = cmp.applied != applied;
                    let value = if applied {
                        let increment = cmp.current - before;
                        row.applied[band(increment)] += multiplicity;
                        Some(increment)
                    } else {
                        hit.and_then(|h| h.lag)
                    };
                    if observe {
                        if let Some(v) = value.filter(|v| *v != 0) {
                            row.evidence
                                .entry(v.signum() as i8)
                                .or_insert_with(|| Example {
                                    cut: i + 1,
                                    words: [x.word.clone(), y.word.clone()],
                                    hits: cmp.history.clone(),
                                    before,
                                    after: cmp.current,
                                    applied,
                                });
                        }
                    }
                    following.insert((ka, kb), cmp);
                }
            }
            previous = following;
            result.push(row);
        }
        Ok((result, forks.finish()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapped::{Action, Site};
    use afc_core::{LocalContrast, OctalAnchor, Q4Axis, RelationBinding, ScopeId};

    #[test]
    fn last_cut_keys_separate_every_admissible_dwell_length() {
        let site = Site {
            scope: ScopeId::new(1),
            anchor: OctalAnchor::ROOT,
            boundary: BoundaryAdmissibility {
                adm_e4: [1, 1, 0, 0],
                ..BoundaryAdmissibility::UNIFORM_OPEN
            },
        };
        let binding = RelationBinding {
            arena: 1,
            site: 1,
            root: 1,
            parents: 0,
        };
        let mut f = Fabric::bound(&[site], &[], &[], &[binding]).unwrap();
        f.commit(Action::Local(
            0,
            Input::Edge(Q4Axis::E1, LocalContrast::Pos),
        ))
        .unwrap();
        let levels = Stream::run(&f, 0, 10, false, true).unwrap();
        let mut lengths = std::collections::BTreeSet::new();
        for (key, cell) in &levels[9] {
            for sample in cell.captured.values() {
                let s = sample.tip.state;
                let t = s.tip.unwrap();
                assert_eq!(t.cut, 10);
                assert_eq!(t.cut - t.hinge - 1, i64::from(s.completed_dwell));
                assert_eq!(key >> 36, 1 + u64::from(s.completed_dwell));
                lengths.insert(s.completed_dwell);
            }
        }
        assert_eq!(lengths, (0..=7).collect());
    }
}
