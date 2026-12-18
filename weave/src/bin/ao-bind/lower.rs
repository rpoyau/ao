//! Resolve a private, immutable namespace once. Opaque occurrence keys and terms enter the
//! transport layer. The Fractal proposal remains the authoritative arena.
use afc_core::{
    BoundaryAdmissibility, LocalContrast, OctalAnchor, Q4Axis, RelationBinding, ScopeId,
};
use ao_runtime::{
    mapped::{Action, Fabric, Input, Port, Site},
    motion::CountChannel,
    MountTable,
};
use ao_tiny::{topology::Node, wiring::Plan};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy)]
pub struct Outlet {
    pub route: usize,
    pub port: Option<usize>,
    pub to: usize,
    pub window: (i64, i64),
    pub direct_exo: bool,
}
pub struct Bound<'a> {
    pub plan: &'a Plan,
    pub namespace: MountTable,
    pub table: Vec<ao_tiny::inventory::Entry>,
    pub roots: Vec<usize>,
    pub owners: Vec<usize>, // declaration -> dense site
    pub outlets: Vec<Vec<Outlet>>,
    pub initial: Fabric,
    pub seeds: Vec<usize>,
}

fn edge(s: i8) -> Input {
    Input::Edge(
        Q4Axis::ALL[usize::from(s.unsigned_abs()) - 1],
        if s > 0 {
            LocalContrast::Pos
        } else {
            LocalContrast::Neg
        },
    )
}

impl<'a> Bound<'a> {
    pub fn mount(plan: &'a Plan) -> Result<Self, String> {
        Self::mount_with(plan, None)
    }

    /// The live profile supplies one chart entry per descriptor at mount.
    /// Exo outlets stay separate from structural contact. The bound ports
    /// of the older explicit-cost experiment are not reused as fold ports.
    pub fn mount_with(plan: &'a Plan, masks: Option<&[[u8; 4]]>) -> Result<Self, String> {
        Self::mount_domain(plan, masks, None)
    }

    pub fn mount_domain(
        plan: &'a Plan,
        masks: Option<&[[u8; 4]]>,
        domain: Option<u16>,
    ) -> Result<Self, String> {
        let t = &plan.topology;
        if masks.is_some_and(|m| m.len() != t.nodes.len()) {
            return Err("invalid chart length".into());
        }
        let mut roots = BTreeMap::new();
        let table = ao_tiny::inventory::lower(t)?;
        let mut site_roots = Vec::new();
        let mut terms = Vec::new();
        let mut sites = Vec::new();
        let mut handles = Vec::new();
        let mut owners = Vec::new();
        // This arena number is local to this instance. The exact graph and
        // address dictionary, not a hash of the names, identify its entries.
        for (_, _, root) in &t.declarations {
            let entry = &table[*root];
            let coord = entry.coordinate as u64;
            let id = *roots.entry(*root).or_insert(sites.len());
            if id == sites.len() {
                if id >= 4096 {
                    return Err("owner capacity".into());
                }
                terms.push(entry.counts);
                site_roots.push(*root);
                sites.push(Site {
                    scope: ScopeId::new(1 + id as u32),
                    anchor: OctalAnchor::new(coord),
                    boundary: BoundaryAdmissibility {
                        adm_e4: masks.map_or([1; 4], |m| m[*root]),
                        ..BoundaryAdmissibility::UNIFORM_OPEN
                    },
                });
                handles.push(RelationBinding {
                    arena: 1,
                    site: 1 + id as u32,
                    root: entry.key,
                    parents: 0,
                });
            }
            owners.push(id);
        }
        let mut namespace = MountTable::empty();
        for (src, dst) in &plan.bindings {
            let ep = plan.resolve(src).ok_or("lost mount")?;
            if plan.resolve(dst) != Some(ep) || namespace.is_mounted(dst) {
                return Err("namespace disagreement".into());
            }
            let canonical = format!("/{}/{}", t.declarations[ep.owner].1, ep.port);
            namespace.bind(dst, canonical);
        }
        let mut outlets = vec![Vec::new(); sites.len()];
        let mut ports = Vec::new();
        // No packet is manufactured for endoshedding, unretained loss,
        // redirected support, or an undeclared support realization.
        let mut inbound: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (route, r) in plan.routes.iter().enumerate() {
            let from = owners[r.from];
            let to = owners[r.to];
            let (_, u, v) = plan.windows[&r.scope];
            let direct_exo = r.kind == "exo" && r.support == "E2";
            let port = if direct_exo {
                let id = ports.len();
                ports.push(Port {
                    from,
                    to,
                    axis: Some(Q4Axis::ALL[r.axis - 1]),
                    open: true,
                });
                inbound
                    .entry((r.scope.as_str(), to, from))
                    .or_default()
                    .push(id);
                Some(id)
            } else {
                None
            };
            outlets[from].push(Outlet {
                route,
                port,
                to,
                window: (u, v),
                direct_exo,
            });
        }
        // An initialized channel is only a possible comparison. It consumes
        // two different retained legs in declared order. A fusion expression,
        // contact or one directed arrow alone cannot create a return.
        let mut full = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for c in &plan.contacts {
            let (a, b) = (owners[c.from], owners[c.to]);
            if !seen.insert((&c.scope, a.min(b), a.max(b))) {
                return Err("multiple contacts need an explicit comparison map".into());
            }
            let (_, u, v) = plan.windows[&c.scope];
            if (u, v) == (c.u, c.v) {
                full.insert((c.scope.as_str(), owners[c.from], owners[c.to]));
                full.insert((c.scope.as_str(), owners[c.to], owners[c.from]));
            }
        }
        let mut pairs = BTreeMap::new();
        for r in &plan.relations {
            let (a, b) = (owners[r.from], owners[r.to]);
            if full.contains(&(r.scope.as_str(), a, b)) {
                pairs.entry((a, b)).or_insert_with(Vec::new).push(r);
            }
        }
        let mut rules = Vec::new();
        for (&root, &to) in &roots {
            let Node::Fusion { inputs } = &t.nodes[root] else {
                continue;
            };
            let [x, y] = inputs.as_slice() else { continue };
            let (Node::Inner { root: x, .. }, Node::Inner { root: y, .. }) =
                (&t.nodes[*x], &t.nodes[*y])
            else {
                continue;
            };
            let (Some(&a), Some(&b)) = (roots.get(x), roots.get(y)) else {
                continue;
            };
            for r in pairs.get(&(a, b)).into_iter().flatten() {
                let Some(pa) = inbound.get(&(r.scope.as_str(), to, a)) else {
                    continue;
                };
                let Some(pb) = inbound.get(&(r.scope.as_str(), to, b)) else {
                    continue;
                };
                if pa.len() != 1 || pb.len() != 1 {
                    return Err("ambiguous pair".into());
                }
                let width =
                    u32::try_from(r.v - r.u).map_err(|_| "count window exceeds native capacity")?;
                // Unit comparison basis and ternary weight of the detached
                // CountChannel profile. Neither a lag nor a transport rule.
                rules.push(CountChannel {
                    ports: [pa[0], pb[0]],
                    width,
                    weight: 3,
                });
            }
        }
        if masks.is_some() {
            // Candidate lifts must use an explicit ordered fusion. No route
            // amount or assumed cost enters the live profile.
            ports.clear();
            rules.clear();
            for outlet in outlets.iter_mut().flatten() {
                outlet.port = None;
                outlet.direct_exo = false;
            }
        }
        let mut initial = Fabric::bound_terms(&sites, &ports, &rules, &handles, &terms)
            .map_err(|e| format!("mount {e:?}"))?;
        if let Some(v) = domain {
            initial
                .bind_domain(v)
                .map_err(|e| format!("domain {e:?}"))?;
        }
        let mut seeds = Vec::new();
        for &(decl, s) in &plan.seeds {
            let id = owners[decl];
            if terms[id] == Some([0; 3]) {
                return Err("cannot prepare an empty inventory".into());
            }
            initial
                .commit(Action::Local(id, edge(s)))
                .map_err(|e| format!("seed {e:?}"))?;
            seeds.push(id);
        }
        Ok(Self {
            plan,
            table,
            roots: site_roots,
            namespace,
            owners,
            outlets,
            initial,
            seeds,
        })
    }
    pub fn site(&self, path: &str) -> Result<usize, String> {
        let canonical = self.namespace.resolve(path).unwrap_or(path);
        let ep = self.plan.resolve(canonical).ok_or("unknown current")?;
        if ep.port != "current" {
            return Err("expected current".into());
        }
        Ok(self.owners[ep.owner])
    }
    pub fn report(&self) {
        let f = &self.initial;
        let keys = f.states().iter().filter(|s| s.channel.is_some()).count();
        println!(
            "owners={} aliases={} initial={} contact_maps={} rcd={} paths={} pair_channels={}",
            f.states().len(),
            self.plan.bindings.len(),
            self.seeds.len(),
            self.plan.contacts.len(),
            self.plan.relations.len(),
            self.plan.routes.len(),
            keys
        );
        for (_, dst) in &self.plan.bindings {
            println!("bind {dst} {}", self.namespace.resolve(dst).unwrap());
        }
        for (i, s) in f.states().iter().enumerate() {
            println!(
                "site={} scope={} root={} key={:016x} terms={:?} extent={} inputs={:?} cut={} local_returns={} receipts={} contact={} lag={:?}",
                i,
                s.scope.raw(),
                self.roots[i],
                s.binding.root,
                f.owners()[i].node().carrier.terms(),
                self.table[self.roots[i]].extent,
                self.table[self.roots[i]].inputs,
                s.cut,
                s.local_returns,
                f.owners()[i].received_packets(),
                s.contact.is_some(),
                s.contact.and_then(|c| c.lag)
            );
        }
    }
}
