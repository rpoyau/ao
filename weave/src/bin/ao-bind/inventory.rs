//! Separate the structural projection, finite internal preparation and
//! between-owner evidence. No callbacks in this module can write to Fabric.
use super::Bound;
use ao_runtime::{basis::measure, loops::Ring};
use ao_tiny::topology::Node;
use std::collections::BTreeSet;

// This translates completed rows for comparison to the Manual II table.
// It never occurs in an orientation, duration or lag comparison.
const REFERENCE_OFFSET: i64 = 1004;

impl Bound<'_> {
    fn declared(&self) -> impl Iterator<Item = (usize, &str, &Node)> {
        let mut seen = BTreeSet::new();
        self.plan
            .topology
            .declarations
            .iter()
            .enumerate()
            .filter_map(move |(i, (_, name, root))| {
                let site = self.owners[i];
                seen.insert(site)
                    .then(|| (site, name.as_str(), &self.plan.topology.nodes[*root]))
            })
    }
    pub fn inventory(&self) -> Result<(), String> {
        for (site, name, node) in self.declared() {
            let carrier = &self.initial.owners()[site].node().carrier;
            let id = self.roots[site];
            let e = &self.table[id];
            if carrier.binding().root != e.key || carrier.terms() != e.counts {
                return Err("inventory mismatch".into());
            }
            let terms = carrier.terms();
            println!("owner={name} coordinate={} site={site} descriptor={id} key={:016x} extent={} inputs={:?} terms={terms:?} parity={:?}",e.coordinate,e.key,e.extent,e.inputs,terms.map(|t|t.map(|v|v%2)));
            if let (Node::Counts { enclosure, .. }, Some(t)) = (node, terms) {
                let m = measure(t, *enclosure)?;
                println!("single={name} width={enclosure} branch={} rd={} p_sup={} q_sup={} p3={} q3={} c6_ref_delta={:?} c6_ref_excess={:?}",m.branch,m.rd,m.p_sup,m.q_sup,m.p3,m.q3,m.c6_delta,m.c6_delta.map(|x|x.max(0)));
            }
        }
        Ok(())
    }
    pub fn internal(&self, rounds: usize, edges: bool) -> Result<(), String> {
        let mut jobs = Vec::new();
        let mut rows = 0usize;
        for (site, name, node) in self.declared() {
            let Node::Counts { enclosure, .. } = node else {
                continue;
            };
            let owner = &self.initial.owners()[site];
            let ring = Ring::mounted(owner, *enclosure, rounds)?;
            rows = rows
                .checked_add(ring.history_count())
                .ok_or("orientation count overflow")?;
            if rows > 1 << 17 {
                return Err("combined orientation budget exceeded".into());
            }
            jobs.push((name, *enclosure, ring));
        }
        if jobs.is_empty() {
            return Err("no direct single-centre inventories".into());
        }
        if edges {
            println!("owner,word,round,sender,receiver,sign,previous_response,previous_rcd,emitted,other_commit,end,duration,lag,response,width,pressure,attention,flux,burden");
        } else {
            println!("owner,word,mass,branch,rd,start,outer,j,c,contacts,returns,div");
        }
        for (name, width, ring) in jobs {
            for h in ring.histories() {
                if edges {
                    for e in h.edges {
                        // A conditional incidence-basis projection of this one
                        // internal contact, clipped to the literal enclosure.
                        let pressure = 3 * width.min(e.duration as u64) as i64;
                        let direction = e.sign * e.lag;
                        let flux = pressure * direction;
                        println!("{name},{},{},{},{},{},{},{},{},{},{},{},{},{},{width},{pressure},{direction},{flux},{}",h.word,e.round,e.sender,e.receiver,e.sign,e.previous_response,e.previous_rcd,e.emitted+REFERENCE_OFFSET,e.other_commit+REFERENCE_OFFSET,e.end+REFERENCE_OFFSET,e.duration,e.lag,e.response,flux.abs());
                    }
                } else {
                    let div = h
                        .div
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("/");
                    println!(
                        "{name},{},{}/{},{},{},{},{},{},{},{},{},{div}",
                        h.word,
                        h.mass.0,
                        h.mass.1,
                        ring.structure.branch,
                        ring.structure.rd,
                        h.start + REFERENCE_OFFSET,
                        h.outer + REFERENCE_OFFSET,
                        h.j,
                        h.c,
                        h.contacts,
                        h.returns
                    );
                }
            }
        }
        Ok(())
    }
}
