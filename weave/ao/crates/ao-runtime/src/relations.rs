//! Native bindings for a finite, immutable coordinate chart and a compact
//! proposal DAG. A dependency is a structural fact. It grants no transfer.
use crate::mapped::Input;
use crate::motion::{Motion, State};
use afc_core::{
    BetweenChannel, BoundaryAdmissibility, FoldedEnvelope, GradedQ4Cell, LocalContrast,
    OctalAnchor, Q4Axis, RelationBinding, ScopeId, SelfOwner, StepOutcome,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Support,
    Repeat,
    Shell,
    Ring,
    Carry,
    Link,
    Fusion,
    Cut,
    Bath,
    Union,
}

/// `exact` retains the canonical, lossless descriptor. Keys are checks only.
/// Sharing, order and repeated occurrences use IDs and symbolic ordinals.
#[derive(Debug)]
pub struct Relation {
    pub payload: crate::loop_ir::Payload,
    pub kind: Kind,
    pub coord: &'static str,
    pub inputs: &'static [usize],
    pub extent: &'static str,
    pub exact: &'static str,
    pub key: &'static str,
}
#[derive(Debug)]
pub struct Cell {
    pub base: usize,
    pub code: u8,
    pub measure: &'static str,
    pub faces: &'static [(usize, i8)],
}
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub anchor: u64,
    pub extent: &'static [usize],
    pub units: &'static [&'static str],
    pub coords: &'static [&'static [usize]],
    pub cells: &'static [Cell],
    pub ports: &'static [(usize, usize, usize)],
    pub roots: &'static [Option<usize>],
    pub relations: &'static [Relation],
    pub seeds: &'static [(usize, i8)],
    pub regions: &'static [&'static [usize]],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Topology,
    Key,
    Capacity,
    Owner,
    Envelope,
}

fn check(ok: bool) -> Result<(), Error> {
    if ok {
        Ok(())
    } else {
        Err(Error::Topology)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputResult {
    pub site: usize,
    pub axis: Q4Axis,
    pub sign: LocalContrast,
    pub outcome: StepOutcome,
}

pub struct Bound {
    plan: Plan,
    owners: Vec<SelfOwner>,
    // Slot 2*i is the negative incidence along axis i. This orientation is
    // independent of an input's fibre contrast.
    ports: Vec<[Option<usize>; 8]>,
    masks: Vec<BoundaryAdmissibility>,
    inputs: Vec<InputResult>,
    initial_motions: Vec<Option<Motion>>,
    // One row per node, typically None for an unmounted nested occurrence.
    placed: Vec<Option<usize>>,
    depths: Vec<usize>,
}
impl Bound {
    pub fn mount(plan: Plan) -> Result<Self, Error> {
        let n = plan.coords.len();
        let d = plan.extent.len();
        check(
            (1..=4096).contains(&n)
                && (1..=4).contains(&d)
                && plan.units.len() == d
                && plan.roots.len() == n,
        )?;
        let mut unique = BTreeSet::new();
        for &point in plan.coords {
            check(
                point.len() == d
                    && point.iter().zip(plan.extent).all(|(x, m)| x <= m)
                    && unique.insert(point),
            )?;
        }
        check(plan.regions.iter().flat_map(|v| v.iter()).all(|i| *i < n))?;
        let mut depths: Vec<usize> = Vec::new();
        let mut codes = Vec::new();
        let mut used = BTreeSet::new();
        for (i, r) in plan.relations.iter().enumerate() {
            r.payload.validate(r)?;
            r.payload.validate_inputs(i, plan.relations)?;
            check(r.inputs.iter().all(|&j| j < i) && !r.coord.is_empty() && !r.exact.is_empty())?;
            check(match r.kind {
                Kind::Support => r.inputs.is_empty(),
                Kind::Shell | Kind::Repeat | Kind::Ring | Kind::Carry => r.inputs.len() == 1,
                _ => !r.inputs.is_empty(),
            })?;
            for &j in r.inputs {
                check((r.coord != plan.relations[j].coord) == (r.kind == Kind::Carry))?;
            }
            let key = u64::from_str_radix(r.key.get(..16).ok_or(Error::Key)?, 16)
                .map_err(|_| Error::Key)?;
            if key == 0 || !used.insert(key) {
                return Err(Error::Key);
            }
            codes.push(key);
            depths.push(1 + r.inputs.iter().map(|&j| depths[j]).max().unwrap_or(0));
        }
        let mut placed = vec![None; codes.len()];
        let mut seen = vec![false; codes.len()];
        for (v, root) in plan.roots.iter().enumerate() {
            if let Some(j) = *root {
                check(j < codes.len() && placed[j].is_none())?;
                placed[j] = Some(v);
                seen[j] = true;
            }
        }
        for (i, r) in plan.relations.iter().enumerate().rev() {
            check(seen[i])?;
            for &j in r.inputs {
                seen[j] = true;
            }
        }
        // Validate actual oriented 1-faces, then admit just their unsealed ports.
        let mut edges = BTreeSet::new();
        let mut grades = Vec::new();
        for (i, c) in plan.cells.iter().enumerate() {
            let grade = GradedQ4Cell::from_code(c.code)
                .ok_or(Error::Topology)?
                .grade();
            check(c.base < n && c.faces.len() == 2 * grade as usize && !c.measure.is_empty())?;
            check(
                c.faces
                    .iter()
                    .all(|&(j, s)| j < i && grades[j] + 1 == grade && (s == 1 || s == -1)),
            )?;
            if grade == 0 {
                check(i == c.base)?;
            }
            if grade == 1 {
                let [(a, -1), (b, 1)] = c.faces else {
                    return Err(Error::Topology);
                };
                let u = plan.cells[*a].base;
                let v = plan.cells[*b].base;
                check(u == c.base && edges.insert((u, v)))?;
            }
            grades.push(grade);
        }
        let mut ports = vec![[None; 8]; n];
        for &(u, v, a) in plan.ports {
            check(u < n && v < n && a < d)?;
            let x = plan.coords[u];
            let y = plan.coords[v];
            check((0..d).all(|i| x[i].abs_diff(y[i]) == usize::from(i == a)))?;
            let up = x[a] < y[a];
            check(edges.contains(&if up { (u, v) } else { (v, u) }))?;
            check(ports[u][2 * a + usize::from(up)].replace(v).is_none())?;
        }
        let mut owners = Vec::with_capacity(n);
        let mut masks = Vec::with_capacity(n);
        for (v, row) in ports.iter().enumerate() {
            let mut mask = BoundaryAdmissibility::UNIFORM_OPEN;
            mask.adm_e4 = [0; 4];
            // Site-local handle. A remote edit need not invalidate every owner.
            let mut arena = 0xcbf29ce484222325u64;
            let mut bind = |value: u64| arena = (arena ^ value).wrapping_mul(0x100000001b3);
            bind(plan.anchor);
            bind(d as u64);
            for &x in plan.coords[v] {
                bind(x as u64);
            }
            for (slot, other) in row.iter().enumerate() {
                if let Some(u) = *other {
                    check(ports[u][slot ^ 1] == Some(v))?;
                    mask.adm_e4[slot / 2] = 1;
                }
                bind(other.map_or(0, |u| 1 + u as u64));
            }
            mask.adm_link = u8::from(row.iter().any(Option::is_some));
            masks.push(mask);
            let binding = RelationBinding {
                arena,
                site: 1 + v as u32,
                root: plan.roots[v].map_or(0, |id| codes[id]),
                parents: 0,
            };
            owners.push(SelfOwner::new_bound(
                ScopeId::new(binding.site),
                OctalAnchor::new(plan.anchor),
                binding,
            ));
        }
        let mut inputs = Vec::new();
        let mut initialized = vec![false; n];
        let mut initial_motions = vec![None; n];
        for &(v, s) in plan.seeds {
            let k = s.unsigned_abs() as usize;
            check(v < n && !initialized[v] && (1..=d).contains(&k))?;
            initialized[v] = true;
            let sign = if s > 0 {
                LocalContrast::Pos
            } else {
                LocalContrast::Neg
            };
            let axis = Q4Axis::ALL[k - 1];
            let o = &mut owners[v];
            let before = State::initial(o);
            let outcome = o
                .step_edge(o.scope(), &masks[v], axis, sign)
                .map_err(|_| Error::Owner)?;
            match outcome {
                StepOutcome::CapacityExhausted => return Err(Error::Capacity),
                StepOutcome::BlockedByBoundary => {}
                StepOutcome::Committed => {
                    initial_motions[v] = Some(before.local(o, Input::Edge(axis, sign), masks[v]));
                }
            }
            inputs.push(InputResult {
                site: v,
                axis,
                sign,
                outcome,
            });
        }
        Ok(Self {
            plan,
            owners,
            ports,
            masks,
            inputs,
            initial_motions,
            placed,
            depths,
        })
    }
    pub fn owners(&self) -> &[SelfOwner] {
        &self.owners
    }
    pub fn inputs(&self) -> &[InputResult] {
        &self.inputs
    }
    /// A mounted site acquires this transition only when its seed commits.
    pub fn initial_motion(&self, site: usize) -> Option<&Motion> {
        self.initial_motions.get(site)?.as_ref()
    }
    pub fn depth(&self) -> usize {
        self.depths.iter().copied().max().unwrap_or(0)
    }
    /// Resolve this run's site and compact root. The table, not a reverse
    /// hash search, supplies the occurrence. Check the two labels before use.
    fn occurrence(&self, binding: RelationBinding) -> Result<Option<usize>, Error> {
        let v = binding.site.checked_sub(1).ok_or(Error::Owner)? as usize;
        let expected = self
            .owners
            .get(v)
            .ok_or(Error::Owner)?
            .node()
            .carrier
            .binding();
        if binding.arena != expected.arena || binding.root != expected.root {
            return Err(Error::Key);
        }
        Ok(self.plan.roots[v])
    }
    pub fn root(&self, v: usize) -> Option<&Relation> {
        let id = self
            .occurrence(self.owners.get(v)?.node().carrier.binding())
            .ok()??;
        self.plan.relations.get(id)
    }
    pub fn mask(&self, v: usize) -> Option<[u8; 4]> {
        self.masks.get(v).map(|m| m.adm_e4)
    }
    /// Return all required nodes in dependency order. Each is visited once even
    /// for a shared subgraph. Repeats are retained symbolically.
    pub fn ancestry(&self, v: usize) -> Result<Vec<usize>, Error> {
        let b = self
            .owners
            .get(v)
            .ok_or(Error::Owner)?
            .node()
            .carrier
            .binding();
        let Some(root) = self.occurrence(b)? else {
            return Ok(vec![]);
        };
        let mut pending = vec![root];
        let mut found = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if found.insert(id) {
                pending.extend_from_slice(self.plan.relations[id].inputs);
            }
        }
        Ok(found.into_iter().collect())
    }
}

/// A retained, exact evidence edge. The parent references a previous link in
/// this snapshot, even if a later envelope contains only a parent fingerprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub child: usize,
    pub shell: usize,
    pub source: usize,
    pub destination: usize,
    pub parent: Option<usize>,
    pub envelope: FoldedEnvelope,
    pub receipt: i64,
}

pub struct Inspection {
    pub copies: Vec<SelfOwner>,
    pub links: Vec<Link>,
    pub ambiguous: Vec<usize>,
}

impl Bound {
    /// Inspect a named child through unique enclosing shells on **cloned** owners.
    /// This is a structural pull for testing a fold, never an emission law.
    /// The dependency order is a DAG traversal, not the time of the source run.
    /// No map, repeat instance, contact/fusion or recipient can be inferred.
    pub fn inspect_shells(&self) -> Result<Inspection, Error> {
        let mut copies = self.owners.clone();
        let mut links = Vec::new();
        let mut candidates = Vec::new();
        let mut degree = vec![0; copies.len()];
        for (i, r) in self.plan.relations.iter().enumerate() {
            if r.kind != Kind::Shell {
                continue;
            }
            let j = r.inputs[0];
            let (Some(src), Some(dst)) = (self.placed[j], self.placed[i]) else {
                continue;
            };
            if self.ports[src].contains(&Some(dst)) {
                candidates.push((j, i, src, dst));
                degree[src] += 1;
            }
        }
        let ambiguous = degree
            .iter()
            .enumerate()
            .filter_map(|(i, &n)| (n > 1).then_some(i))
            .collect();
        let mut previous = vec![None; copies.len()];
        for (child, shell, source, destination) in candidates {
            if degree[source] != 1 || copies[source].node().cut == 0 {
                continue;
            }
            // The source must be the exact occurrence in this shell. Even equal
            // support descriptors at another site cannot stand in for it.
            check(
                self.occurrence(copies[source].node().carrier.binding())? == Some(child)
                    && self.occurrence(copies[destination].node().carrier.binding())?
                        == Some(shell),
            )?;
            let (a, b) = (copies[source].scope(), copies[destination].scope());
            let packet = copies[source]
                .fold_for_between(a, b)
                .map_err(|_| Error::Owner)?
                .ok_or(Error::Capacity)?;
            let mut channel = BetweenChannel::new(a, b, self.masks[source].adm_link);
            channel
                .send_a_to_b(&copies[source], packet)
                .map_err(|_| Error::Envelope)?;
            let incoming = channel
                .recv_at_b(&mut copies[destination])
                .map_err(|_| Error::Envelope)?;
            let receipt = copies[destination].node().cut;
            check(receipt > incoming.emit_cut && incoming.envelope.verify_integrity())?;
            previous[destination] = Some(links.len());
            links.push(Link {
                child,
                shell,
                source,
                destination,
                parent: previous[source],
                envelope: incoming.envelope,
                receipt,
            });
        }
        Ok(Inspection {
            copies,
            links,
            ambiguous,
        })
    }
}

pub mod horizon;

/// Conditional image of a local word in the declared chart. A port along
/// the named axis contributes its endpoint once, in either orientation.
/// The image has no commit or transport capability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub sites: BTreeSet<usize>,
    pub source: usize,
}
impl Bound {
    pub fn image(&self, source: usize) -> Result<Image, Error> {
        let o = self.owners.get(source).ok_or(Error::Owner)?;
        check(o.node().cut > 0)?;
        Ok(Image {
            source,
            sites: BTreeSet::from([source]),
        })
    }
    pub fn push_axis(&self, image: &Image, axis: Q4Axis) -> Result<Image, Error> {
        let mut sites = BTreeSet::new();
        let start = axis.index() * 2;
        for &v in &image.sites {
            let slots = self.ports.get(v).ok_or(Error::Owner)?;
            sites.extend(slots[start..start + 2].iter().flatten().copied());
        }
        Ok(Image {
            source: image.source,
            sites,
        })
    }
}
