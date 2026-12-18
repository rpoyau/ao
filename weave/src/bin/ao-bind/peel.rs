//! An explicit downward view. A symbolic child is addressable before any
//! history exists. A new child starts at cut zero, with no borrowed seed.
//! These support experiments cannot advance the enclosing owner.
use super::{frontier::inputs, Bound};
use afc_core::{BoundaryAdmissibility, OctalAnchor, RelationBinding, ScopeId};
use ao_runtime::mapped::{Action, Fabric, Site};
use ao_tiny::inventory::{expose, Slot};

impl Bound<'_> {
    pub fn child(&self, site: usize, ordinal: u128) -> Result<(Slot, Fabric), String> {
        let root = *self.roots.get(site).ok_or("unknown root")?;
        let parent = &self.initial.owners()[site].node().carrier;
        let entry = &self.table[root];
        if parent.terms() != entry.counts || parent.binding().root != entry.key {
            return Err("stale descriptor".into());
        }
        let slot = expose(&self.plan.topology, &self.table, root, ordinal)?;
        let leaf = &self.table[slot.leaf];
        let id = u32::try_from(ordinal)
            .ok()
            .and_then(|v| v.checked_add(1))
            .ok_or("child site outside native range")?;
        let mut terms = [0; 3];
        terms[slot.component] = 1;
        // This is a separate address space for each enclosing occurrence.
        // The exact dictionary is the (root, ordinal, ancestry) triple.
        let handle = RelationBinding {
            arena: entry.key,
            site: id,
            root: leaf.key,
            parents: 0,
        };
        let local = Site {
            scope: ScopeId::new(id),
            anchor: OctalAnchor::new(leaf.coordinate as u64),
            boundary: BoundaryAdmissibility::UNIFORM_OPEN,
        };
        let f = Fabric::bound_terms(&[local], &[], &[], &[handle], &[Some(terms)])
            .map_err(|e| format!("child {e:?}"))?;
        Ok((slot, f))
    }
    pub fn peel(&self, site: usize, ordinal: u128, depth: usize) -> Result<(), String> {
        let (slot, f) = self.child(site, ordinal)?;
        println!(
            "enclosing_site={site} ordinal={ordinal} leaf={} component={} local={} ancestry={:?}",
            slot.leaf, slot.component, slot.local, slot.ancestry
        );
        census(&f, 0, depth, false)
    }
}

#[derive(Default)]
struct Row {
    prefixes: u64,
    returns: u64,
    reclosures: u64,
    flips: u64,
}
/// Only a single site's local actions occur. A factorization of the raw
/// unbound experiment is valid because no branch delivers to another site.
pub fn census(f: &Fabric, site: usize, depth: usize, ledgers: bool) -> Result<(), String> {
    let initial = f.states().get(site).ok_or("unknown site")?;
    if f.owners()[site].node().carrier.terms() == Some([0; 3]) {
        return Err("cannot drive empty inventory".into());
    }
    let start = usize::try_from(initial.cut).map_err(|_| "invalid start")?;
    if depth < start || depth > 6 || f.states().len() > 64 {
        return Err("local census requires at most six cuts and 64 sites".into());
    }
    let mut rows: Vec<Row> = (0..=depth).map(|_| Row::default()).collect();
    if ledgers {
        println!(
            "scope,root,at_cut,prefix,from,hinge,reclosures,cut,event,previous,next,axis,atom"
        );
    }
    let mut branches = vec![f.clone()];
    while let Some(branch) = branches.pop() {
        let s = branch.states()[site];
        let k = s.cut as usize;
        let row = &mut rows[k];
        row.prefixes += 1;
        if let Some(t) = s.tip.filter(|t| t.cut == s.cut) {
            row.returns += 1;
            row.reclosures += u64::from(t.reclosures > 0);
            row.flips += u64::from(t.flipped);
            if t.flipped && ledgers {
                for e in branch.owners()[site].trace().as_slice() {
                    println!(
                        "{},{:016x},{k},{},{},{},{},{},{:?},{:?},{:?},{:?},{:?}",
                        s.scope.raw(),
                        s.binding.root,
                        row.prefixes,
                        t.first,
                        t.hinge,
                        t.reclosures,
                        e.cut,
                        e.kind,
                        e.prev_vertex,
                        e.vertex,
                        e.incoming.axis(),
                        e.atom
                    );
                }
            }
        }
        if k < depth {
            for input in inputs(&branch, site)? {
                let mut child = branch.clone();
                child
                    .commit(Action::Local(site, input))
                    .map_err(|e| format!("commit {e:?}"))?;
                branches.push(child);
            }
        }
    }
    if ledgers {
        return Ok(());
    }
    println!(
        "isolated site={site} initial={start} terms={:?} binding={:?}",
        f.owners()[site].node().carrier.terms(),
        initial.binding
    );
    println!("cut,prefixes,returns,reclosures,flips");
    for (i, r) in rows.iter().enumerate().skip(start) {
        println!(
            "{i},{},{},{},{}",
            r.prefixes, r.returns, r.reclosures, r.flips
        );
    }
    Ok(())
}
