//! A four-input profile of the live engine. The readout sees the committed
//! receipts of a fresh run. Only a partition and anonymous counts survive.
use super::super::{live, reading::ports::Projection, Bound};
use afc_core::{LocalContrast, Q4Axis};
use ao_runtime::{
    mapped::{
        relational::{Candidate, Evaluation, Interface},
        Action, Fabric, Input,
    },
    motion::Return,
};
use std::collections::BTreeSet;

pub(super) struct Channel {
    observer: Projection,
    empty: Fabric,
    maps: [Interface; 3],
    leaves: [usize; 4],
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Proof {
    pub mates: [u8; 4],
    pub alternatives: usize,
    pub first: i64,
    pub last: i64,
    pub hits: usize,
    pub open: usize,
    pub products: usize,
}

impl Channel {
    pub(super) fn compile(source: &str) -> Result<Self, String> {
        // ±1 is an unbound E1 input. Parse with the ordinary wiring checks,
        // then remove all placeholders *before* mounting any owners.
        let (source, plan) = source
            .split_once("\nscope ")
            .ok_or("missing return projection")?;
        let observer = Projection::compile(&format!("scope {plan}"))?;
        let mut text = String::new();
        let mut slots = 0;
        for line in source.replace('⊢', "|-").replace("|−", "|-").lines() {
            let line = line.trim_end();
            if line.split_once("|-").is_some_and(|(_, body)| {
                matches!(
                    body.split_whitespace().collect::<Vec<_>>().as_slice(),
                    ["initial", _, "±1"]
                )
            }) {
                slots += 1;
                text.push_str(&line.replace("±1", "+1"));
            } else {
                text.push_str(line);
            }
            text.push('\n');
        }
        let mut program = live::Program::compile(&text)?;
        let seeds = std::mem::take(&mut program.plan.seeds);
        if slots != 4 || seeds.len() != slots {
            return Err("expected four distinct initial ±1 inputs and no literal seeds".into());
        }
        let plan = &program.plan;
        if plan.contacts.len() != 3 || plan.relations.len() != 3 || !plan.routes.is_empty() {
            return Err("receiver requires three contacts, three RCDs and no routes".into());
        }
        let b = Bound::mount_with(plan, Some(&program.mask))?;
        let maps: [Interface; 3] = program
            .interfaces(&b)?
            .try_into()
            .map_err(|_| "incomplete receiver contact and RCD mapping")?;
        let [first, second, top] = maps;
        // The two ordered ++ inputs of the final fold determine port order.
        // Neither declaration order nor an owner's spelling carries data.
        let [left, right] = if first.outer == Some(top.from) && second.outer == Some(top.to) {
            [first, second]
        } else if second.outer == Some(top.from) && first.outer == Some(top.to) {
            [second, first]
        } else {
            return Err("receiver needs two independent inner folds".into());
        };
        let leaves = [left.from, left.to, right.from, right.to];
        let bound = seeds
            .iter()
            .map(|&(i, _)| b.owners[i])
            .collect::<BTreeSet<_>>();
        let target = top.outer.ok_or("missing outer fold")?;
        if bound != BTreeSet::from(leaves)
            || bound.len() != 4
            || top.from == top.to
            || target == top.from
            || target == top.to
            || [target, top.from, top.to].iter().any(|i| bound.contains(i))
            || b.roots.len() != 7
        {
            return Err("receiver ports and three return owners must be distinct".into());
        }
        Ok(Self {
            observer,
            empty: b.initial,
            maps,
            leaves,
        })
    }

    fn run(&self, positive: [bool; 4], observe: bool) -> Result<Evaluation, String> {
        let mut fresh = self.empty.clone();
        for (site, pos) in self.leaves.into_iter().zip(positive) {
            let sign = if pos {
                LocalContrast::Pos
            } else {
                LocalContrast::Neg
            };
            fresh
                .commit(Action::Local(site, Input::Edge(Q4Axis::ALL[0], sign)))
                .map_err(|e| format!("receiver input {e:?}"))?;
        }
        fresh.relational(&self.maps, observe)
    }

    pub(super) fn transmit(&mut self, positive: [bool; 4]) -> Result<Proof, String> {
        self.read(&self.run(positive, false)?)?.proof()
    }

    pub(super) fn census(&mut self, positive: [bool; 4]) -> Result<String, String> {
        Ok(self.read(&self.run(positive, false)?)?.row())
    }

    // Fabric has verified envelope integrity and certified the outer tip.
    // Check each receipt against the declared incidence during the backward
    // walk. Tip equality by cut alone cannot identify its supplying owner.
    fn children(&self, c: &Candidate) -> Result<[Return; 2], String> {
        let m = self.maps.get(c.map).ok_or("unknown comparison")?;
        let target = m.outer.ok_or("absent receiver")?;
        let states = self.empty.states();
        let legs = c.legs.ok_or("missing receipt pair")?;
        let end = c.outer_cut.ok_or("open receiver")?;
        let hinge = c.hinge.ok_or("missing receiver hinge")?;
        if c.end != Some(end) || hinge <= c.cut || hinge >= end {
            return Err("missing fresh receiver return".into());
        }
        let [Some(x), Some(y)] = legs.map(|l| l.child) else {
            return Err("uncertified child".into());
        };
        for (i, site) in [m.from, m.to].into_iter().enumerate() {
            let leg = legs[i];
            let tip = [x, y][i];
            if leg.port != 2 * c.map + i
                || leg.from != states[site].scope
                || leg.to != states[target].scope
                || tip.scope != leg.from
                || tip.cut != c.cut
                || leg.emitted != tip.cut + 1
                || leg.received <= leg.emitted
                || leg.received >= hinge
                || leg.source_binding.site != states[site].binding.site
            {
                return Err("mislinked receipt".into());
            }
        }
        Ok([x, y])
    }

    fn read(&self, out: &Evaluation) -> Result<Census, String> {
        let mut stats = Census::default();
        let mut expected = 0;
        for (&(r, _), row) in &out.rows {
            if r < 2 {
                stats.products += row.left * row.right;
                stats.hits += row.hits;
                stats.open += row.open;
            } else {
                stats.nested_open += row.open;
                expected += row.closed;
            }
        }
        for top in out.candidates.iter().filter(|c| c.map == 2) {
            let Some(cut) = top.outer_cut else { continue };
            let [x, y] = self.children(top)?;
            let pair = |i: usize, receipt: Return| -> Result<_, String> {
                let id = top.source[i];
                let inner = out.candidates.get(id).ok_or("missing inner history")?;
                let hit = inner.direct.ok_or("expected direct contact")?;
                if inner.id != id
                    || inner.map >= 2
                    || inner.outer_cut != Some(receipt.cut)
                    || inner.hinge != Some(receipt.hinge)
                    || receipt.first <= inner.cut
                    || self.maps[inner.map].outer != Some([self.maps[2].from, self.maps[2].to][i])
                {
                    return Err("unrelated inner history".into());
                }
                let received = self.children(inner)?;
                if received != [hit.a, hit.b] {
                    return Err("receipt disagrees with the contact".into());
                }
                Ok(received.map(|tip| tip.outward))
            };
            let [a, b] = pair(0, x)?;
            let [c, d] = pair(1, y)?;
            let signs = [a, b, c, d].map(|s| s == LocalContrast::Pos);
            stats.record(cut, self.observer.read(signs)?);
        }
        if stats.alternatives != expected {
            return Err("missing nested alternatives".into());
        }
        Ok(stats)
    }
}

#[derive(Default)]
struct Census {
    products: usize,
    hits: usize,
    open: usize,
    nested_open: usize,
    alternatives: usize,
    first: i64,
    last: i64,
    mates: Option<[u8; 4]>,
    // Index zero counts histories with no 2+2 split. Other indices are
    // the observed partner of port zero, which fixes the entire partition.
    counts: [usize; 4],
}

impl Census {
    fn record(&mut self, cut: i64, links: Option<[u8; 4]>) {
        if self.alternatives == 0 || cut < self.first {
            self.first = cut;
        }
        self.last = self.last.max(cut);
        self.alternatives += 1;
        let Some(mates) = links else {
            self.counts[0] += 1;
            return;
        };
        self.counts[mates[0] as usize] += 1;
        self.mates.get_or_insert(mates);
    }

    fn unanimous(&self) -> Option<[u8; 4]> {
        self.mates.filter(|m| {
            self.open == 0
                && self.nested_open == 0
                && self.counts[m[0] as usize] == self.alternatives
        })
    }

    fn status(&self) -> &'static str {
        if self.alternatives == 0 {
            "no-return"
        } else if self.counts[0] == self.alternatives {
            "unbalanced"
        } else if self.unanimous().is_some() {
            "paired"
        } else if self.counts[1..].contains(&self.alternatives) {
            "incomplete"
        } else {
            "ambiguous"
        }
    }

    fn proof(&self) -> Result<Proof, String> {
        Ok(Proof {
            mates: self
                .unanimous()
                .ok_or_else(|| format!("receiver refused {}", self.status()))?,
            alternatives: self.alternatives,
            first: self.first,
            last: self.last,
            hits: self.hits,
            open: self.open,
            products: self.products,
        })
    }

    fn row(&self) -> String {
        let show = |cut: i64| {
            if self.alternatives == 0 {
                "-".into()
            } else {
                cut.to_string()
            }
        };
        let mates = self
            .unanimous()
            .map(|p| p.map(|x| x.to_string()).join(""))
            .unwrap_or_else(|| "-".into());
        let [u, a, b, c] = self.counts;
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{u}\t{a}\t{b}\t{c}",
            self.products,
            self.hits,
            self.open,
            self.alternatives,
            show(self.first),
            show(self.last),
            mates,
            self.status(),
            self.nested_open
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = include_str!("../../../../main/book/r02/receiver.ao");
    const EXAMPLE: [bool; 4] = [true, true, false, false];

    #[test]
    fn anonymous_inputs_have_exactly_three_partitions_up_to_inversion() {
        let mut ch = Channel::compile(SOURCE).unwrap();
        let mut seen = [0; 4];
        for word in 0u8..16 {
            let inputs = std::array::from_fn(|i| word & (1 << i) != 0);
            let result = ch.transmit(inputs);
            assert_eq!(result, ch.transmit(inputs.map(|pos| !pos)));
            if word.count_ones() != 2 {
                assert_eq!(result.unwrap_err(), "receiver refused unbalanced");
                continue;
            }
            let p = result.unwrap();
            assert_eq!((p.products, p.hits, p.open), (72, 4, 0));
            assert_eq!((p.alternatives, p.first, p.last), (2, 15, 16));
            seen[p.mates[0] as usize] += 1;
            for i in 0..4 {
                let j = p.mates[i] as usize;
                assert_ne!(i, j);
                assert_eq!(inputs[i], inputs[j]);
                assert_eq!(p.mates[j] as usize, i);
            }
        }
        assert_eq!(seen, [0, 2, 2, 2]);
        assert!(ch
            .empty
            .states()
            .iter()
            .all(|s| s.cut == 0 && s.tip.is_none()));
    }

    #[test]
    fn no_branch_selection_by_observation_or_dwell() {
        let ch = Channel::compile(SOURCE).unwrap();
        let mut read = ch.run(EXAMPLE, true).unwrap();
        assert!(read.words.values().any(|word| word.contains("/D/")));
        assert!(read.words.values().any(|word| !word.contains("/D/")));
        let quiet = ch.run(EXAMPLE, false).unwrap();
        assert_eq!(
            ch.read(&read).unwrap().proof(),
            ch.read(&quiet).unwrap().proof()
        );
        read.words.clear();
        assert_eq!(quiet, read);
    }

    #[test]
    fn census_distinguishes_censorship_from_conflicting_receipts() {
        let trial = |src: &str| Channel::compile(src).unwrap().census(EXAMPLE).unwrap();
        assert_eq!(
            trial(&SOURCE.replace("(0,4]", "(0,2]")),
            "4\t0\t0\t0\t-\t-\t-\tno-return\t0\t0\t0\t0\t0"
        );
        assert_eq!(
            trial(&SOURCE.replace("(0,12]", "(0,8]")),
            "72\t4\t0\t0\t-\t-\t-\tno-return\t0\t0\t0\t0\t0"
        );
        assert_eq!(
            trial(&SOURCE.replace("(0,4]", "(0,5]")),
            "314\t12\t0\t18\t15\t17\t1032\tpaired\t0\t0\t18\t0\t0"
        );
        let wider = SOURCE.replace("1:1:6", "1;0;1:6").replace("(0,4]", "(0,5]");
        assert_eq!(
            trial(&wider),
            "89610\t308\t204\t772\t15\t17\t-\tambiguous\t1542\t276\t424\t36\t36"
        );
        assert!(Channel::compile(&wider).unwrap().transmit(EXAMPLE).is_err());
    }

    #[test]
    fn all_slots_and_contacts_are_required() {
        for damaged in [
            SOURCE.replacen("±1", "-1", 1),
            SOURCE.replace("initial x ±1", "initial y ±1"),
            SOURCE.replace("a ⋈_B b", ""),
            SOURCE.replace("ab --(RCD)--> xy", ""),
            SOURCE.replace("ab ++ xy", "xy ++ ab"),
        ] {
            assert!(Channel::compile(&damaged).is_err());
        }
        let reordered = SOURCE.replace(
            "initial a ±1\n0|- initial b ±1",
            "initial b ±1\n0|- initial a ±1",
        );
        let input = [false, true, false, true];
        assert_eq!(
            Channel::compile(&reordered)
                .unwrap()
                .transmit(input)
                .unwrap()
                .mates,
            [2, 3, 0, 1]
        );
    }

    #[test]
    fn open_alternatives_cannot_be_counted_as_consensus() {
        let ch = Channel::compile(SOURCE).unwrap();
        let mut c = ch.read(&ch.run(EXAMPLE, false).unwrap()).unwrap();
        assert!(c.proof().is_ok());
        c.open += 1;
        assert_eq!(c.status(), "incomplete");
        assert!(c.proof().is_err());
        c.open -= 1;
        c.nested_open += 1;
        assert!(c.proof().is_err());
    }

    #[test]
    fn simultaneous_alternative_owners_cannot_be_interchanged() {
        let ch = Channel::compile(SOURCE).unwrap();
        let mut out = ch.run(EXAMPLE, false).unwrap();
        let top = out.candidates.last_mut().unwrap();
        top.source.swap(0, 1);
        assert!(ch.read(&out).is_err());
        out.candidates.pop();
        assert!(ch.read(&out).is_err());
    }
}
