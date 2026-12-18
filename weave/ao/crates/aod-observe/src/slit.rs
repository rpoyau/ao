//! RC-030, a detached finite path-pair calculation. Neither a detector law
//! nor evidence of native owner receipts. No comparator enters generation.
//! Reference: rpoyau/aod 62cae8e0, dec/engine/vec_sadar_manual.dec:812–982.

use ao_tiny::topology::{Fractal, Node, NodeId};
use ao_tiny::wiring::Plan;

// Legacy fixture entry points retain the original geometry. The declared
// operation derives all three fields without consulting this reference.
#[derive(Clone, Copy)]
struct Geometry {
    enclosure: i64,
    gates: [i64; 2],
    bins: [i32; 2],
}
const REFERENCE: Geometry = Geometry {
    enclosure: 6,
    gates: [-2, 2],
    bins: [-5, 5],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bin {
    pub bin: i64,
    pub single: i64,
    pub baseline: i64,
    pub cross: i64,
    pub coupled: i64,
}

type Path = (i64, i64);

fn paths(target: i64, cap: i64) -> Vec<Path> {
    let radius = cap / 2;
    (-radius..=radius)
        .map(|x| (x, target - x))
        .filter(|&(_, y)| y.abs() <= radius)
        .collect()
}

// Only positive-to-negative reversals fund the budget. Either direction
// of reversal in either member allows consumption of one budget unit.
fn single_pairs(paths: &[Path], cap: i64) -> Result<i64, String> {
    let mut budget = 0;
    if paths.len() >= cap as usize {
        for &(x, y) in paths {
            if x > 0 && y < 0 {
                budget += x.min(-y).pow(2);
            }
        }
    }
    let mut kept = 0;
    for &(x, y) in paths {
        for &(u, v) in paths {
            if budget > 0 && (x * y < 0 || u * v < 0) {
                budget -= 1;
            } else {
                kept += 1;
            }
        }
    }
    if budget != 0 {
        return Err("saturation budget exceeds eligible pairs".into());
    }
    Ok(kept)
}

fn signed_pair((x, y): Path, (u, v): Path, cap: i64) -> i64 {
    let (a, b) = (x.abs() + y.abs(), u.abs() + v.abs());
    let opposed = x * u + y * v < 0;
    let low = if opposed {
        1
    } else {
        -i64::from((x + y) * (u + v) > 0)
    };
    let high = if opposed && a == b {
        1
    } else {
        -i64::from(a.max(b) == cap && (a - b).abs() == cap - 2)
    };
    low + high
}

impl Geometry {
    fn evaluate(self, bin: i64, open: [bool; 2], linked: bool) -> Result<Bin, String> {
        let cap = self.enclosure;
        let single = single_pairs(&paths(bin, cap), cap)?;
        let baseline = open.into_iter().filter(|&v| v).count() as i64 * single;
        let mut cross = 0;
        if linked && open == [true, true] {
            let [left, right] = self.gates.map(|gate| paths(bin - gate, cap));
            for &p in &left {
                for &q in &right {
                    cross += signed_pair(p, q, cap);
                }
            }
        }
        Ok(Bin {
            bin,
            single,
            baseline,
            cross,
            coupled: baseline + cross,
        })
    }

    fn collect(self, open: [bool; 2], coupled: bool) -> Result<Vec<Bin>, String> {
        (self.bins[0]..=self.bins[1])
            .map(|k| self.evaluate(k.into(), open, coupled))
            .collect()
    }
}

fn table(open: [bool; 2], coupled: bool) -> Vec<Bin> {
    REFERENCE
        .collect(open, coupled)
        .expect("valid legacy C6 geometry")
}

/// Symmetric Dimonhexon gates, with the return relation admitted.
pub fn bins() -> Vec<Bin> {
    table([true; 2], true)
}

fn gate_roots(plan: &Fractal, ring: NodeId) -> Option<([NodeId; 2], u64)> {
    let Node::Ring { repeat, gates: 2 } = plan.nodes.get(ring)? else {
        return None;
    };
    let Node::Chain { links } = plan.nodes.get(*repeat)? else {
        return None;
    };
    let &[(a, b, 1)] = links.as_slice() else {
        return None;
    };
    if a == b {
        return None;
    }
    let enclosure = |id: NodeId| match plan.nodes.get(id)? {
        Node::Support {
            p: 1,
            q: 2,
            enclosure,
            yro: false,
        } => Some(*enclosure),
        _ => None,
    };
    let cap = enclosure(a)?;
    (cap == enclosure(b)?).then_some(([a, b], cap))
}

/// RC-030 is an explicitly selected Manual profile. Ring syntax
/// alone cannot enable a cross-return. No gate name selects a result.
pub fn rc030(plan: &Fractal, open: [bool; 2], coupled: bool) -> Option<Vec<Bin>> {
    let [(ca, _, a), (cb, _, b), (cr, _, r)] = plan.declarations.as_slice() else {
        return None;
    };
    if ca != cb || cb != cr || gate_roots(plan, *r)? != ([*a, *b], REFERENCE.enclosure as u64) {
        return None;
    }
    Some(table(open, coupled))
}

/// Project the conditional RC-030 table for a selected six-cut boundary.
/// This reads proposals only. Eligible contact and the ordered (a,b) relation
/// select the Manual's cross term. Neither constitutes a live return witness.
/// The fixture has no time-resolved weights for partial or repeated contacts.
pub fn wired(p: &Plan, scope: &str, open: [bool; 2]) -> Result<Vec<Bin>, String> {
    let (_, cap, linked) = resolve(p, scope, open)?;
    if cap != REFERENCE.enclosure {
        return Err("RC-030 requires a six-cut window".into());
    }
    REFERENCE.collect(open, linked)
}

/// A shared finite projection on the two gate occurrences of a declared ring.
/// end-start must equal the common support enclosure. A second contact or
/// partial window has no bin weighting in this realization.
fn resolve(p: &Plan, scope: &str, open: [bool; 2]) -> Result<([usize; 2], i64, bool), String> {
    let (coord, start, end) = p.windows.get(scope).ok_or("unknown gate boundary")?;
    let plan = &p.topology;
    let mut rings = plan.declarations.iter().filter_map(|(c, _, id)| {
        (c == coord && matches!(plan.nodes.get(*id), Some(Node::Ring { gates: 2, .. })))
            .then_some(*id)
    });
    let ring = rings.next().ok_or("RC-030 needs a two-gate ring")?;
    if rings.any(|id| id != ring) {
        return Err("ambiguous two-gate ring at RC-030 boundary".into());
    }
    let (roots, width) =
        gate_roots(plan, ring).ok_or("expected two 1:2 gates of equal even enclosure")?;
    let cap = i64::try_from(width).map_err(|_| "enclosure out of range")?;
    if end.checked_sub(*start) != Some(cap) {
        return Err("gate enclosure and boundary width differ".into());
    }
    // Wiring resolves same-root declarations to the first such occurrence.
    let [Some(a), Some(b)] = roots.map(|root| {
        plan.declarations
            .iter()
            .position(|(c, _, id)| c == coord && *id == root)
    }) else {
        return Err("RC-030 gates must be named at this coordinate".into());
    };
    let ordered = p
        .relations
        .iter()
        .any(|r| r.scope == scope && (r.from, r.to, r.u, r.v) == (a, b, *start, *end));
    if !ordered || open != [true; 2] {
        return Ok(([a, b], cap, false));
    }
    let mut contacts = p
        .contacts
        .iter()
        .filter(|c| c.scope == scope && ((c.from, c.to) == (a, b) || (c.from, c.to) == (b, a)));
    let Some(contact) = contacts.next() else {
        return Ok(([a, b], cap, false));
    };
    if contacts.next().is_some() || (contact.u, contact.v) != (*start, *end) {
        return Err("RC-030 needs one full-window gate contact".into());
    }
    Ok(([a, b], cap, true))
}

/// Apertures bind to the ring's ordered owner identities, even when the
/// declarations use aliases or appear in a different order.
#[derive(Clone, Copy, Debug)]
pub struct Aperture {
    pub owner: usize,
    pub offset: i32,
    pub open: bool,
}

/// Exact two-step path-pair projection. Only the original geometry is the
/// published RC-030 fixture. Other inputs test the same finite expression.
pub fn declared(
    p: &Plan,
    scope: &str,
    bins: [i32; 2],
    mut apertures: [Aperture; 2],
) -> Result<Vec<Bin>, String> {
    if !p.seeds.is_empty() || !p.routes.is_empty() {
        return Err(
            "passive gate projection requires a preparation without seeds or routes".into(),
        );
    }
    let (owners, cap, linked) = resolve(p, scope, [true; 2])?;
    if apertures[0].owner != owners[0] {
        apertures.swap(0, 1);
    }
    if apertures.map(|a| a.owner) != owners {
        return Err("apertures must identify both distinct ring owners".into());
    }
    // A centre bin has 2r+1 paths and exactly one ordered pair without
    // reversal. The required budget sum(i^2, i=1..r) must fit those pairs.
    if cap < 6 || cap % 2 != 0 {
        return Err("need even closure width >= 6".into());
    }
    let radius = i128::from(cap / 2);
    let centre = 2 * radius + 1;
    let budget = (radius * (radius + 1))
        .checked_mul(centre)
        .ok_or("saturation budget overflow")?
        / 6;
    if budget > centre * centre - 1 {
        return Err("centre saturation budget exceeds eligible pairs".into());
    }
    let gates = apertures.map(|a| i64::from(a.offset));
    if gates.iter().any(|x| x.abs() > cap / 2) || (gates[0] - gates[1]) % cap == 0 {
        return Err("gate offsets must identify two distinct vertices on the ring".into());
    }
    if !(1..=65536).contains(&(i64::from(bins[1]) - i64::from(bins[0]) + 1)) {
        return Err("screen needs 1 to 65536 inclusive bins".into());
    }
    Geometry {
        enclosure: cap,
        gates,
        bins,
    }
    .collect(apertures.map(|a| a.open), linked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ao_tiny::wiring::compile;

    const WIRED: &str = "\
0|- source = 1:2:6
0|- gb = 1:2:6
0|- ga = 1:2:6
0|- gates = (ga -- gb):ring
1|- outer = ga ++ gb
bind /ga/current /between/first
bind /gb/current /between/second
0 ⊢ (B, ∂_T B, (0,6])
/between/second ⋈_B /between/first
/between/first --(RCD)--> /between/second
SheddicPath /ga/sheddic/exo -> /outer/incoming via E2 axis E1
";

    #[test]
    fn wired_uses_owner_identity_and_ring_order() {
        let read = |s: &str| wired(&compile(s).unwrap(), "B", [true; 2]).unwrap();
        assert_eq!(read(WIRED), bins());
        assert_eq!(read(&WIRED.replace("between", "namespace")), bins());
        for line in ["⋈", "RCD"] {
            let removed = WIRED
                .lines()
                .filter(|l| !l.contains(line))
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(read(&removed), table([true; 2], false));
        }
        for changed in [
            WIRED.replace(
                "/between/first --(RCD)--> /between/second",
                "gb --(RCD)--> ga",
            ),
            WIRED.replace("/between/second ⋈_B /between/first", "source ⋈_B ga"),
            WIRED.replace(
                "/between/first --(RCD)",
                "0 ⊢ (A, ∂_T A, (0,6])\n/between/first --(RCD)",
            ),
        ] {
            assert_eq!(read(&changed), table([true; 2], false));
        }
        let plan = compile(WIRED).unwrap();
        for open in [[false; 2], [true, false], [false, true]] {
            assert_eq!(wired(&plan, "B", open).unwrap(), table(open, false));
        }
    }

    #[test]
    fn wired_rejects_ambiguous_ring_or_partial_profile() {
        for changed in [
            WIRED.replace("(0,6]", "(0,5]"),
            WIRED.replace("ga = 1:2:6", "ga = 1:2:8"),
            WIRED.replace("1|- outer", "0|- another = (ga -- source):ring\n1|- outer"),
            WIRED.replace("⋈_B /between/first", "⋈_B /between/first [1,6]"),
            WIRED.replace("⋈_B /between/first", "⋈_B /between/first\nga ⋈_B gb [1,2]"),
        ] {
            assert!(wired(&compile(&changed).unwrap(), "B", [true; 2]).is_err());
        }
    }

    #[test]
    fn profile_needs_two_distinct_compatible_sites_and_explicit_coupling() {
        let source = include_str!("../../../fixtures/motion/ring.ao");
        let parse = |s: &str| ao_tiny::topology::compile_fractal(s).unwrap();
        let p = parse(source);
        assert_eq!(rc030(&p, [true; 2], true).unwrap(), bins());
        assert!(rc030(&p, [true; 2], false)
            .unwrap()
            .iter()
            .all(|r| r.cross == 0));
        assert!(rc030(&parse(&source.replace("1:2:6", "1:2:8")), [true; 2], true).is_none());
        assert!(rc030(&parse(&source.replace(":ring", "")), [true; 2], true).is_none());
    }

    fn reference() -> Vec<[i64; 9]> {
        include_str!("../../../fixtures/motion/dimonhexon_double_slit_ring_paths.csv")
            .lines()
            .skip(1)
            .map(|line| {
                line.split(',')
                    .map(|s| s.parse().unwrap())
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap()
            })
            .collect()
    }

    #[test]
    fn exact_reference_and_saturation_budget() {
        let (predicted, table) = (bins(), reference());
        assert_eq!(predicted.len(), table.len());
        let mut sums = [0; 8];
        for (b, row) in predicted.into_iter().zip(table) {
            let comparator = row[5];
            let d = b.coupled - comparator;
            assert_eq!(
                [
                    b.bin,
                    b.single,
                    b.baseline,
                    b.cross,
                    b.coupled,
                    comparator,
                    d,
                    d.signum(),
                    d.abs()
                ],
                row
            );
            let raw = (paths(b.bin, REFERENCE.enclosure).len() as i64).pow(2);
            let pairs = REFERENCE
                .gates
                .map(|g| paths(b.bin - g, REFERENCE.enclosure).len() as i64);
            let values = [
                raw,
                raw - b.single,
                pairs[0] * pairs[1],
                b.baseline,
                b.cross,
                b.coupled,
                d,
                d.abs(),
            ];
            for (sum, v) in sums.iter_mut().zip(values) {
                *sum += v;
            }
        }
        assert_eq!(sums, [229, 24, 149, 410, 38, 448, 0, 6]);
    }

    #[test]
    fn remove_return_or_either_gate() {
        for b in bins() {
            let independent = REFERENCE.evaluate(b.bin, [true; 2], false).unwrap();
            assert_eq!((independent.cross, independent.coupled), (0, b.baseline));
            for side in [[true, false], [false, true]] {
                let one = REFERENCE.evaluate(b.bin, side, true).unwrap();
                assert_eq!((one.cross, one.coupled), (0, b.single));
            }
            assert_eq!(
                REFERENCE.evaluate(b.bin, [false; 2], true).unwrap().coupled,
                0
            );
        }
    }

    #[test]
    fn comparator_changes_only_the_residual() {
        let before = bins();
        let mut table = reference();
        let index = table.iter().position(|r| r[0] == -4).unwrap();
        table[index][5] += 1;
        assert_eq!(bins(), before);
        for (i, (b, row)) in before.iter().zip(table).enumerate() {
            let d = b.coupled - row[5];
            assert_eq!(d, row[6] - i64::from(i == index));
            if i == index {
                assert_eq!((d.signum(), d.abs()), (-1, 2));
            }
        }
    }
}
