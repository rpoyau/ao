//! Opt-in R03a namespace elaboration. A bind captures an existing typed
//! endpoint in this program's private namespace. It neither connects owners
//! nor grants anything to send. Contact, directional comparison, and eligible
//! outlets are separate declarations. There is no evaluator or clock here.
use crate::topology::{compile_fractal, Fractal};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Endpoint {
    /// Index of the first declaration of this topology root.
    pub owner: usize,
    pub port: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pair {
    pub scope: String,
    pub from: usize,
    pub to: usize,
    pub u: i64,
    pub v: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Route {
    pub from: usize,
    pub to: usize,
    pub kind: String,
    pub support: String,
    pub axis: usize,
    pub scope: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub topology: Fractal,
    pub bindings: Vec<(String, String)>,
    pub contacts: Vec<Pair>,
    pub relations: Vec<Pair>,
    pub routes: Vec<Route>,
    /// Boundary name -> (Fractal address, excluded cut, included cut).
    pub windows: BTreeMap<String, (String, i64, i64)>,
    pub seeds: Vec<(usize, i8)>,
    namespace: BTreeMap<String, Endpoint>,
}

impl Plan {
    /// Exact lookup. There are no mount chains or implicit descendants.
    pub fn resolve(&self, path: &str) -> Option<&Endpoint> {
        self.namespace.get(path)
    }
}

const PORTS: &[&str] = &[
    "current",
    "incoming",
    "retained",
    "sheddic/endo",
    "sheddic/exo",
    "sheddic/redir",
    "sheddic/open",
];

type Check<T> = Result<T, &'static str>;

fn segment(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && !matches!(
            s.to_ascii_lowercase().as_str(),
            "observe"
                | "observer"
                | "audit"
                | "read"
                | "ctl"
                | "trace"
                | "projection"
                | "lag"
                | "schedule"
                | "transfer"
        )
}

pub(crate) fn name(s: &str) -> bool {
    segment(s)
        && s.bytes().all(|b| b.is_ascii_alphanumeric())
        && !matches!(s, "initial" | "bind" | "SheddicPath")
}

fn integer(token: &str) -> Check<i64> {
    let s = token.trim();
    s.parse::<i64>()
        .ok()
        .filter(|n| n.to_string() == s)
        .ok_or("expected canonical signed integer")
}

pub(crate) fn interval(text: &str, left: char) -> Check<(i64, i64)> {
    let (a, b) = text
        .trim()
        .strip_prefix(left)
        .and_then(|s| s.strip_suffix(']'))
        .and_then(|s| s.split_once(','))
        .ok_or("invalid interval")?;
    let (u, v) = (integer(a)?, integer(b)?);
    if u >= v || v.checked_sub(u).is_none() {
        return Err("empty or overflowing interval");
    }
    Ok((u, v))
}

pub(crate) fn signed_axis(sign: &str) -> Check<i8> {
    let signed = sign
        .parse::<i8>()
        .map_err(|_| "expected signed initial axis")?;
    if !(1..=4).contains(&signed.unsigned_abs()) || format!("{signed:+}") != sign {
        return Err("initial axis must be signed 1..4");
    }
    Ok(signed)
}

pub(crate) fn read_window(text: &str) -> Check<(&str, i64, i64)> {
    let mut parts = text
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .ok_or("expected retained boundary")?
        .splitn(3, ',')
        .map(str::trim);
    let scope = parts.next().ok_or("missing boundary")?;
    let derivative = parts.next().ok_or("missing boundary derivative")?;
    let mut fields = derivative.split_whitespace();
    if !name(scope)
        || !matches!(fields.next(), Some("∂_T" | "d_T"))
        || fields.next() != Some(scope)
        || fields.next().is_some()
    {
        return Err("unknown address or mismatched boundary");
    }
    let (u, v) = interval(parts.next().ok_or("missing window")?, '(')?;
    Ok((scope, u, v))
}

fn valid_support(s: &str) -> bool {
    s == "E2"
        || s.strip_prefix('C').is_some_and(|digits| {
            digits
                .parse::<u64>()
                .is_ok_and(|n| n >= 6 && n % 2 == 0 && n.to_string() == digits)
        })
}

#[derive(Default)]
struct Seen {
    seeds: BTreeSet<usize>,
    contacts: BTreeSet<(String, usize, usize, i64, i64)>,
    relations: BTreeSet<(String, usize, usize)>,
    routes: BTreeSet<(String, usize, String, usize)>,
}

struct Compiler {
    plan: Plan,
    owners: BTreeMap<String, usize>,
    addresses: BTreeSet<String>,
    active: Option<String>,
    seen: Seen,
}

impl Compiler {
    fn new(topology: Fractal) -> Check<Self> {
        let mut owners = BTreeMap::new();
        let mut addresses = BTreeSet::new();
        let mut roots = BTreeMap::new();
        let mut namespace = BTreeMap::new();
        for (i, (address, label, root)) in topology.declarations.iter().enumerate() {
            if !name(label) {
                return Err("reserved owner name");
            }
            // Two declarations of equal support have distinct root indices.
            // A bare reference to the same root must preserve its identity.
            let owner = *roots.entry(*root).or_insert(i);
            owners.insert(label.clone(), owner);
            addresses.insert(address.clone());
            for &port in PORTS {
                namespace.insert(
                    format!("/{label}/{port}"),
                    Endpoint {
                        owner,
                        port: port.into(),
                    },
                );
            }
        }
        Ok(Self {
            plan: Plan {
                topology,
                namespace,
                windows: BTreeMap::new(),
                bindings: vec![],
                contacts: vec![],
                relations: vec![],
                routes: vec![],
                seeds: vec![],
            },
            owners,
            addresses,
            active: None,
            seen: Seen::default(),
        })
    }

    fn address(&self, owner: usize) -> &str {
        &self.plan.topology.declarations[owner].0
    }

    fn bind(&mut self, source: &str, target: &str) -> Check<()> {
        let ep = self
            .plan
            .resolve(source)
            .ok_or("unbound source or passive endpoint")?
            .clone();
        let path = target.strip_prefix('/').ok_or("absolute target required")?;
        if !path.split('/').all(segment) {
            return Err("invalid or reserved path segment");
        }
        let head = path.split('/').next().ok_or("missing path")?;
        // Both directories and leaves are protected. A current alias cannot
        // shadow a native outlet, or turn a leaf into a directory.
        let prefix = format!("{target}/");
        if self.owners.contains_key(head)
            || self.plan.resolve(target).is_some()
            || target
                .match_indices('/')
                .any(|(i, _)| self.plan.resolve(&target[..i]).is_some())
            || self
                .plan
                .namespace
                .range(prefix.clone()..)
                .next()
                .is_some_and(|(key, _)| key.starts_with(&prefix))
        {
            return Err("namespace collision");
        }
        self.plan.namespace.insert(target.into(), ep);
        self.plan.bindings.push((source.into(), target.into()));
        Ok(())
    }

    fn seed(&mut self, address: &str, label: &str, sign: &str) -> Check<()> {
        let owner = *self.owners.get(label).ok_or("unknown initial owner")?;
        if self.address(owner) != address || !self.seen.seeds.insert(owner) {
            return Err("misaddressed or duplicate initial contrast");
        }
        let signed = signed_axis(sign)?;
        self.plan.seeds.push((owner, signed));
        Ok(())
    }

    fn boundary(&mut self, address: &str, text: &str) -> Check<()> {
        let (scope, u, v) = read_window(text)?;
        if !self.addresses.contains(address) || self.owners.contains_key(scope) {
            return Err("unknown address or mismatched boundary");
        }
        if self
            .plan
            .windows
            .insert(scope.into(), (address.into(), u, v))
            .is_some()
        {
            return Err("duplicate boundary");
        }
        self.active = Some(scope.into());
        Ok(())
    }

    fn current(&self, operand: &str) -> Check<usize> {
        if let Some(&owner) = self.owners.get(operand) {
            return Ok(owner);
        }
        self.plan
            .resolve(operand)
            .filter(|ep| ep.port == "current")
            .map(|ep| ep.owner)
            .ok_or("expected owner or current endpoint")
    }

    fn pair(&mut self, a: &str, b: &str, contact: bool, range: Option<(i64, i64)>) -> Check<()> {
        let scope = self.active.as_ref().ok_or("missing retained boundary")?;
        let (address, start, end) = &self.plan.windows[scope];
        let (from, to) = (self.current(a)?, self.current(b)?);
        if from == to || self.address(from) != address || self.address(to) != address {
            return Err("self-alias or cross-address pair");
        }
        let (u, v) = range.unwrap_or((*start, *end));
        if u < *start || v > *end {
            return Err("contact outside retained window");
        }
        let pair = Pair {
            scope: scope.clone(),
            from,
            to,
            u,
            v,
        };
        if contact {
            if !self
                .seen
                .contacts
                .insert((scope.clone(), from.min(to), from.max(to), u, v))
            {
                return Err("duplicate contact");
            }
            self.plan.contacts.push(pair);
        } else {
            if !self.seen.relations.insert((scope.clone(), from, to)) {
                return Err("duplicate directed relation");
            }
            self.plan.relations.push(pair);
        }
        Ok(())
    }

    fn route(&mut self, source: &str, target: &str, support: &str, axis: &str) -> Check<()> {
        let scope = self.active.as_ref().ok_or("missing retained boundary")?;
        let src = self.plan.resolve(source).ok_or("unknown outlet")?;
        let dst = self.plan.resolve(target).ok_or("unknown inlet")?;
        let kind = src
            .port
            .strip_prefix("sheddic/")
            .ok_or("expected Sheddic outlet")?;
        let (from, to) = (src.owner, dst.owner);
        let valid = match kind {
            "endo" => from == to && dst.port == "retained",
            "exo" => self.address(from) != self.address(to) && dst.port == "incoming",
            "redir" | "open" => from != to && dst.port == "incoming",
            _ => false,
        };
        if !valid || self.address(from) != self.plan.windows[scope].0 {
            return Err("incompatible route endpoint or address");
        }
        if !valid_support(support) {
            return Err("expected E2 or Cn for even n >= 6");
        }
        let axis = match axis.as_bytes() {
            [b'E', n @ b'1'..=b'4'] => usize::from(n - b'0'),
            _ => return Err("expected axis E1..E4"),
        };
        if !self
            .seen
            .routes
            .insert((scope.clone(), from, kind.into(), to))
        {
            return Err("duplicate route");
        }
        self.plan.routes.push(Route {
            from,
            to,
            kind: kind.into(),
            support: support.into(),
            axis,
            scope: scope.clone(),
        });
        Ok(())
    }

    fn statement(&mut self, line: &str) -> Check<()> {
        if let Some((address, body)) = line.split_once("|-") {
            let (address, body) = (address.trim(), body.trim());
            if body.starts_with('(') {
                return self.boundary(address, body);
            }
            if let ["initial", owner, sign] = body.split_whitespace().collect::<Vec<_>>().as_slice()
            {
                if self.active.is_none() {
                    return self.seed(address, owner, sign);
                }
            }
            return Err("expected initial contrast before scopes or retained boundary");
        }
        let words = line.split_whitespace().collect::<Vec<_>>();
        match words.as_slice() {
            ["bind", source, target] if self.active.is_none() => self.bind(source, target),
            ["SheddicPath", source, "->" | "→", target, "via", support, "axis", axis] => {
                self.route(source, target, support, axis)
            }
            _ => {
                if let Some((a, b)) = line.split_once("--(RCD)-->") {
                    return self.pair(a.trim(), b.trim(), false, None);
                }
                let (a, rest) = line
                    .split_once("⋈_")
                    .or_else(|| line.split_once("><_"))
                    .ok_or("unknown or misplaced wiring statement")?;
                let (scope, rest) = rest
                    .trim()
                    .split_once(char::is_whitespace)
                    .ok_or("expected contact scope and endpoint")?;
                if Some(scope) != self.active.as_deref() {
                    return Err("contact must use active boundary");
                }
                let (b, range) = match rest.find('[') {
                    Some(k) => (&rest[..k], Some(interval(&rest[k..], '[')?)),
                    None => (rest, None),
                };
                self.pair(a.trim(), b.trim(), true, range)
            }
        }
    }
}

/// Compile topology first, then immutable bindings and initial contrasts,
/// then retained windows and possible relations. No syntax supplies a lag,
/// a transfer time, a path history, or a return certificate.
pub fn compile(src: &str) -> Result<Plan, String> {
    let normalized = src.replace('⊢', "|-").replace("|−", "|-");
    let mut declarations = String::new();
    let mut rest = Vec::new();
    for (i, line) in normalized.lines().enumerate() {
        let line = line.trim_end();
        if line.starts_with(char::is_whitespace) || line.contains('\t') {
            return Err(format!("line {}: unexpected indentation", i + 1));
        }
        if line.is_empty() || (rest.is_empty() && line.contains('=')) {
            declarations.push_str(line);
            declarations.push('\n');
        } else {
            rest.push((i + 1, line));
        }
    }
    let topology =
        compile_fractal(&declarations).map_err(|e| format!("line {}: {}", e.line, e.reason))?;
    let mut compiler = Compiler::new(topology)?;
    for (n, line) in rest {
        compiler
            .statement(line)
            .map_err(|why| format!("line {n}: {why}"))?;
    }
    Ok(compiler.plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::Node;

    const GROUPS: &str = "0|- gA = 1:2:6
0 ⊢ gB = 1:2:6
0|- ring = (gA -- gB):ring
1|- outer = gA ++ gB";
    const WINDOW: &str = "0 ⊢ (B, ∂_T B, (0,6])";

    #[test]
    fn distinct_roots_pending_fusion_and_captured_aliases() {
        let p = compile(&format!(
            "{GROUPS}
0|- initial gA +1
bind /gA/current /between/left
bind /between/left /port/current
bind /gA/sheddic/exo /cross/send
bind /outer/incoming /cross/receive
{WINDOW}
/port/current --(RCD)--> gB
/between/left ⋈_B /gB/current [1, 4]
SheddicPath /cross/send -> /cross/receive via E2 axis E1"
        ))
        .unwrap();
        assert_eq!(
            p.topology
                .declarations
                .iter()
                .map(|d| d.2)
                .collect::<Vec<_>>(),
            [0, 1, 3, 6]
        );
        assert_eq!(p.topology.nodes.len(), 7);
        assert_eq!(p.topology.nodes[0], p.topology.nodes[1]);
        assert_eq!(
            p.topology.nodes[2],
            Node::Chain {
                links: vec![(0, 1, 1)]
            }
        );
        assert_eq!(
            p.topology.nodes[3],
            Node::Ring {
                repeat: 2,
                gates: 2
            }
        );
        for root in 0..2 {
            assert_eq!(
                p.topology.nodes[4 + root],
                Node::Inner {
                    source: 0,
                    target: 1,
                    root
                }
            );
        }
        assert_eq!(p.topology.nodes[6], Node::Fusion { inputs: vec![4, 5] });
        assert_eq!(p.resolve("/port/current"), p.resolve("/gA/current"));
        assert_eq!(p.resolve("/port/current").unwrap().owner, 0);
        assert_eq!(p.resolve("/port/current/anything"), None);
        assert_eq!(p.seeds, [(0, 1)]);
        assert_eq!(p.windows["B"], ("0".into(), 0, 6));
        assert_eq!(
            p.relations,
            [Pair {
                scope: "B".into(),
                from: 0,
                to: 1,
                u: 0,
                v: 6
            }]
        );
        assert_eq!(
            p.contacts,
            [Pair {
                scope: "B".into(),
                from: 0,
                to: 1,
                u: 1,
                v: 4
            }]
        );
        assert_eq!(
            p.routes,
            [Route {
                scope: "B".into(),
                from: 0,
                to: 3,
                kind: "exo".into(),
                support: "E2".into(),
                axis: 1
            }]
        );
    }

    #[test]
    fn no_implicit_edges_or_transfers() {
        let p = compile(&format!(
            "{GROUPS}\nbind /gA/current /between/left\n{WINDOW}"
        ))
        .unwrap();
        assert!(
            p.routes.is_empty()
                && p.contacts.is_empty()
                && p.relations.is_empty()
                && p.seeds.is_empty()
        );
    }

    #[test]
    fn map_addresses_without_ranking_and_keep_route_types() {
        let p = compile(
            "07_8 |− a = Dimonhexon
07_8 |- b = Dimonhexon
0 |- c = a
07_8 |- initial a -4
07_8 |- (F, d_T F, (-7,5])
a ><_F b
b --(RCD)--> a
a --(RCD)--> b
SheddicPath /a/sheddic/endo -> /a/retained via C6 axis E4
SheddicPath /a/sheddic/exo → /c/incoming via C8 axis E3
SheddicPath /a/sheddic/redir -> /b/incoming via C10 axis E2
SheddicPath /a/sheddic/open -> /b/incoming via E2 axis E1
0 ⊢ (G, ∂_T G, (0,9])
SheddicPath /c/sheddic/exo -> /a/incoming via E2 axis E1",
        )
        .unwrap();
        assert_eq!(p.seeds, [(0, -4)]);
        assert_eq!(p.contacts[0].u, -7);
        assert_eq!(p.relations.len(), 2);
        assert_eq!(p.routes.len(), 5);
        assert_eq!(p.routes[1].to, 2);
        assert_eq!(p.routes[4].scope, "G");
        assert_eq!(p.routes[4].to, 0);
    }

    #[test]
    fn refuse_unsafe_bindings_and_backflow() {
        for target in [
            "relative",
            "/",
            "/x/",
            "/x//y",
            "/./x",
            "/../bad",
            "/bad/..",
            "/a/%2F",
            "/a/Observe",
            "/observer/x",
            "/trace",
            "/audit/x",
            "/x/ctl",
            "/gA",
            "/gB/current",
            "/outer/extra",
            "/a/9",
            "/x/α",
        ] {
            assert!(
                compile(&format!("{GROUPS}\nbind /gA/current {target}")).is_err(),
                "{target}"
            );
        }
        for line in [
            "bind /observe/B /x",
            "bind /unknown/current /x",
            "bind /gA/missing /x",
            "bind /later /x\nbind /gA/current /later",
            "bind /gA/current /x\nbind /gB/current /x",
            "bind /gA/current /x\nbind /gB/current /x/y",
            "bind /gA/current /x/y\nbind /gB/current /x",
            "bind /gA/current /x\n0|- next = gA",
            "0|- observer = gA",
            "0|- trace = gA",
            "0|- initial gA 1",
            "0|- initial gA -0",
            "0|- initial gA +5",
            "0|- initial gA +01",
            "1|- initial gA +1",
            "0|- initial gA +1\n0|- initial gA +2",
            "0|- (B, d_T C, (0,1])",
            "0|- (gA, d_T gA, (0,1])",
            "2|- (B, d_T B, (0,1])",
            "0|- (B, d_T B, (1,1])",
            "0|- (B, d_T B, (-9223372036854775808,1])",
        ] {
            assert!(compile(&format!("{GROUPS}\n{line}")).is_err(), "{line}");
        }
    }

    #[test]
    fn reject_self_aliases_duplicates_out_of_scope_and_scheduling() {
        let prefix = format!("{GROUPS}\n0|- same = gA\nbind /gA/current /left\n{WINDOW}");
        for line in [
            "gA ⋈_B same", "/left --(RCD)--> /same/current", "gA ⋈_B /left",
            "gA ⋈_B gB\ngB ⋈_B /left", "gA --(RCD)--> gB\nsame --(RCD)--> gB",
            "gA ⋈_B gB [1,7]", "gA ⋈_B gB [2,2]", "gA ⋈_B gB (0,6]",
            "gA ⋈_C gB", "gA --(RCD)--> outer", "/gA/incoming ⋈_B gB",
            "gA --(RCD)--> gB lag 2", "schedule /gA 1", "0|- initial gA +1",
            "bind /gA/current /late", WINDOW,
            "SheddicPath /gA/sheddic/exo -> /outer/incoming via E2 axis E2 at 4",
            "SheddicPath /gA/sheddic/exo -> /gB/incoming via E2 axis E1",
            "SheddicPath /gA/sheddic/endo -> /gB/retained via E2 axis E1",
            "SheddicPath /gA/sheddic/redir -> /same/incoming via E2 axis E1",
            "SheddicPath /gA/sheddic/open -> /gB/retained via E2 axis E1",
            "SheddicPath /left -> /outer/incoming via E2 axis E1",
            "SheddicPath /outer/sheddic/exo -> /gA/incoming via E2 axis E1",
            "SheddicPath /gA/sheddic/exo -> /outer/incoming via C7 axis E1",
            "SheddicPath /gA/sheddic/exo -> /outer/incoming via C06 axis E1",
            "SheddicPath /gA/sheddic/exo -> /outer/incoming via E2 axis E5",
            "SheddicPath /gA/sheddic/exo -> /outer/incoming via E2 axis E1\nSheddicPath /same/sheddic/exo -> /outer/incoming via C8 axis E3",
        ] {
            assert!(compile(&format!("{prefix}\n{line}")).is_err(), "{line}");
        }
        let p = compile(&prefix).unwrap();
        assert_eq!(p.resolve("/same/current"), p.resolve("/left"));
        assert!(compile(&format!(
            "{GROUPS}\n0|- same = gA\n0|- initial gA +1\n0|- initial same -1"
        ))
        .is_err());
    }
}
