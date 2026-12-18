//! Structural R03a inventory, indexed by the existing Fractal node IDs.
//!
//! The borrowed Fractal remains authoritative for the exact loop descriptors.
//! An Entry adds the ordered dependency list, address ordinal, symbolic extent
//! and inventory. A repeat contributes multiplicity without allocating copies.
//! Neither a support nor a proposed fusion supplies a return certificate.

use crate::topology::{Fractal, Node, NodeId};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Local handle for this descriptor and its ordered ancestry. This is a
    /// consistency check within the immutable arena, never a proof of identity.
    pub key: u64,
    pub coordinate: usize,
    pub inputs: Vec<NodeId>,
    /// Number of enclosed occurrences. A Counts literal is one occurrence.
    pub extent: u128,
    /// (n33, n34, n12). Non-basis pairs retain their exact form but have no
    /// three-column count. A known empty inventory is Some([0, 0, 0]).
    pub counts: Option<[u128; 3]>,
}

type Check<T> = Result<T, String>;

/// Stable local fingerprint over typed u64 fields in little-endian order.
struct Key(u64);
impl Key {
    fn push(&mut self, field: u64) {
        for byte in field.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
    fn fields(&mut self, words: &[u64]) {
        for &w in words {
            self.push(w);
        }
    }
}

fn path(edges: impl Iterator<Item = (NodeId, NodeId)>) -> Check<Vec<NodeId>> {
    let mut sites = Vec::new();
    for (a, b) in edges {
        if sites.is_empty() {
            sites.push(a);
        }
        if sites.last() != Some(&a) {
            return Err("disconnected incidence path".into());
        }
        sites.push(b);
    }
    Ok(sites)
}

fn dependencies(node: &Node) -> Check<Vec<NodeId>> {
    let ids = match node {
        Node::Counts { .. } | Node::Support { .. } | Node::Input => return Ok(Vec::new()),
        Node::Enclosure { root, .. } | Node::Inner { root, .. } => return Ok(vec![*root]),
        Node::Repeat { template, .. } => return Ok(vec![*template]),
        Node::Ring { repeat, .. } => return Ok(vec![*repeat]),
        Node::Fusion { inputs } => inputs.clone(),
        Node::Union { regions } => regions.clone(),
        Node::Cut { sides } => sides.clone(),
        Node::Chain { links } => path(links.iter().map(|&(a, b, _)| (a, b)))?,
        Node::Bath { interfaces } => path(interfaces.iter().copied())?,
    };
    if ids.len() < 2 || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err("distinct inputs required for composite inventory".into());
    }
    Ok(ids)
}

fn mark(slots: &mut [Option<usize>], id: NodeId, at: usize) -> Check<()> {
    let dst = slots.get_mut(id).ok_or("unbound inventory node")?;
    if dst.replace(at).is_some_and(|old| old != at) {
        return Err("cross-coordinate reference without a carry".into());
    }
    Ok(())
}

fn describe(node: &Node, table: &[Node], key: &mut Key) -> Check<Option<[u128; 3]>> {
    use Node::*;
    match *node {
        Input => {
            key.push(0);
            return Ok(None);
        }
        Counts {
            a,
            b,
            c,
            enclosure,
            yro,
        } => {
            if enclosure == 0 || yro != (enclosure % 2 == 1) {
                return Err("invalid count enclosure".into());
            }
            key.fields(&[1, a, b, c, enclosure, yro as u64]);
            return Ok(Some([u128::from(a), u128::from(b), u128::from(c)]));
        }
        Support {
            p,
            q,
            enclosure,
            yro,
        } => {
            if p == 0 || q == 0 || enclosure == 0 || (yro && enclosure % 2 == 0) {
                return Err("invalid basis support".into());
            }
            key.fields(&[2, p, q, enclosure, yro as u64]);
            return Ok(match (p, q) {
                (3, 3) => Some([1, 0, 0]),
                (3, 4) => Some([0, 1, 0]),
                (1, 2) => Some([0, 0, 1]),
                _ => None,
            });
        }
        Inner { source, target, .. } => key.fields(&[3, source as u64, target as u64]),
        Repeat { count, .. } => {
            if count == 0 {
                return Err("zero inventory multiplier".into());
            }
            key.fields(&[4, count]);
        }
        Ring { repeat, gates } => {
            let expected = match &table[repeat] {
                Repeat { count, .. } => *count,
                Chain { links } => links.len() as u64 + 1,
                _ => return Err("ring needs a repeat or a link".into()),
            };
            if gates < 2 || gates != expected {
                return Err("invalid ring gate count".into());
            }
            key.fields(&[5, gates]);
        }
        Enclosure { width, .. } => {
            if width == 0 || width % 2 != 0 {
                return Err("invalid shell width".into());
            }
            key.fields(&[6, width]);
        }
        Fusion { .. } => key.push(7),
        Cut { .. } => key.push(8),
        Chain { ref links } => {
            key.fields(&[9, links.len() as u64]);
            for &(_, _, n) in links {
                if !(1..=3).contains(&n) {
                    return Err("invalid shared-seat order".into());
                }
                key.push(n.into());
            }
        }
        Bath { .. } => key.push(10),
        Union { .. } => key.push(11),
    }
    Ok(Some([0; 3]))
}

fn make_entry(
    t: &Fractal,
    i: NodeId,
    coordinate: usize,
    inputs: Vec<NodeId>,
    result: &[Entry],
) -> Check<Entry> {
    let node = &t.nodes[i];
    let mut key = Key(0xcbf29ce484222325);
    key.fields(&[i as u64, coordinate as u64]);
    let mut counts = describe(node, &t.nodes, &mut key)?;
    // An unprojectable child makes the composite unprojectable. Decide
    // this before summing so the result is independent of child order.
    if inputs.iter().any(|&id| result[id].counts.is_none()) {
        counts = None;
    }
    let mut extent = u128::from(inputs.is_empty());
    key.push(inputs.len() as u64);
    for &id in &inputs {
        let child = &result[id];
        key.fields(&[id as u64, child.key]);
        extent = extent.checked_add(child.extent).ok_or("extent overflow")?;
        if let (Some(total), Some(parts)) = (&mut counts, child.counts) {
            for (n, part) in total.iter_mut().zip(parts) {
                *n = n.checked_add(part).ok_or("inventory addition overflow")?;
            }
        }
    }
    if let Node::Repeat { count, .. } = *node {
        extent = extent.checked_mul(count.into()).ok_or("extent overflow")?;
        if let Some(total) = &mut counts {
            for n in total {
                *n = n
                    .checked_mul(count.into())
                    .ok_or("inventory product overflow")?;
            }
        }
    }
    Ok(Entry {
        key: key.0,
        coordinate,
        inputs,
        counts,
        extent,
    })
}

/// Infer the address of inline subexpressions from their enclosing declaration,
/// then lower in topological order. Every input is a backward reference. The
/// work is bounded by stored nodes and edges, independent of repeat magnitudes.
pub fn lower(t: &Fractal) -> Check<Vec<Entry>> {
    if t.declarations.is_empty() {
        return Err("missing inventory roots".into());
    }
    let mut address = BTreeMap::new();
    let mut coords = vec![None; t.nodes.len()];
    for (coord, _, id) in &t.declarations {
        let next = address.len();
        let at = *address.entry(coord).or_insert(next);
        mark(&mut coords, *id, at)?;
    }
    let mut edges = t
        .nodes
        .iter()
        .map(dependencies)
        .collect::<Check<Vec<_>>>()?;
    for (i, node) in t.nodes.iter().enumerate().rev() {
        let here = coords[i].ok_or("unreachable inventory descriptor")?;
        let at = if let Node::Inner { source, target, .. } = *node {
            if source == target || target != here || source >= address.len() {
                return Err("invalid inventory carry".into());
            }
            source
        } else {
            here
        };
        for &id in &edges[i] {
            if id >= i {
                return Err("forward inventory dependency".into());
            }
            mark(&mut coords, id, at)?;
        }
    }
    let mut keys = BTreeSet::new();
    let mut result: Vec<Entry> = Vec::with_capacity(t.nodes.len());
    for i in 0..t.nodes.len() {
        let coordinate = coords[i].ok_or("missing coordinate")?;
        let inputs = std::mem::take(&mut edges[i]);
        let entry = make_entry(t, i, coordinate, inputs, &result)?;
        if entry.key == 0 || !keys.insert(entry.key) {
            return Err("inventory handle collision".into());
        }
        result.push(entry);
    }
    Ok(result)
}

/// One term of a basis inventory. The path distinguishes repeated instances
/// even when the exact descriptor and the leaf node are shared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub leaf: NodeId,
    /// Index in the (3:3, 3:4, 1:2) basis.
    pub component: usize,
    /// Zero-based position within this component of the leaf.
    pub local: u128,
    /// Root first. Each step records the node and its child index, repeat
    /// ordinal, or (at the leaf) the ordinal across all three components.
    pub ancestry: Vec<(NodeId, u128)>,
}

fn term_count(entry: &Entry) -> Check<u128> {
    entry
        .counts
        .ok_or("unknown basis inventory")?
        .into_iter()
        .try_fold(0_u128, u128::checked_add)
        .ok_or_else(|| "inventory term count overflow".into())
}

/// Resolve a zero-based term ordinal in the immutable table returned by
/// [lower] for this Fractal. A Counts leaf contributes a + b + c terms.
/// Descend one path, checking the visited descriptors and using the stored
/// sibling totals. No repeats are expanded and no return is inferred.
pub fn expose(t: &Fractal, table: &[Entry], root: usize, ordinal: u128) -> Check<Slot> {
    if t.nodes.len() != table.len() || root >= table.len() {
        return Err("invalid inventory table or root".into());
    }
    let mut node = root;
    let mut at = ordinal;
    let mut ancestry = Vec::new();
    loop {
        let entry = &table[node];
        let inputs = dependencies(&t.nodes[node])?;
        if inputs.iter().any(|&child| child >= node)
            || make_entry(t, node, entry.coordinate, inputs, table)? != *entry
        {
            return Err("inventory descriptor mismatch".into());
        }
        if at >= term_count(entry)? {
            return Err("inventory ordinal outside range".into());
        }
        match t.nodes[node] {
            Node::Support { .. } | Node::Counts { .. } => {
                ancestry.push((node, at));
                let parts = entry.counts.ok_or("unknown basis inventory")?;
                for (component, count) in parts.into_iter().enumerate() {
                    if at < count {
                        return Ok(Slot {
                            leaf: node,
                            component,
                            local: at,
                            ancestry,
                        });
                    }
                    at -= count;
                }
                return Err("inventory leaf exhausted".into());
            }
            Node::Repeat { template, count } => {
                let span = term_count(&table[template])?;
                if span == 0 || at / span >= u128::from(count) {
                    return Err("invalid inventory repeat offset".into());
                }
                ancestry.push((node, at / span));
                at %= span;
                node = template;
            }
            _ => {
                let mut next = None;
                for (index, &child) in entry.inputs.iter().enumerate() {
                    let span = term_count(&table[child])?;
                    if at < span {
                        ancestry.push((node, index as u128));
                        next = Some(child);
                        break;
                    }
                    at -= span;
                }
                node = next.ok_or("inventory children exhausted")?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::compile_fractal;

    fn table(source: &str) -> Vec<Entry> {
        lower(&compile_fractal(source).unwrap()).unwrap()
    }

    #[test]
    fn expose_follows_symbolic_repeats_through_carried_slots() {
        let t = compile_fractal("0|- a = 2;1;1:6^5\n1|- b = a^3:ring").unwrap();
        let entries = lower(&t).unwrap();
        assert_eq!(entries.len(), 5);
        assert_eq!(
            expose(&t, &entries, 4, 53).unwrap(),
            Slot {
                leaf: 0,
                component: 0,
                local: 1,
                ancestry: vec![(4, 0), (3, 2), (2, 0), (1, 3), (0, 1)],
            }
        );
        for (i, component) in [0, 0, 1, 2].into_iter().enumerate() {
            assert_eq!(
                expose(&t, &entries, 4, 56 + i as u128).unwrap().component,
                component
            );
        }
        assert!(expose(&t, &entries, 4, 60).is_err());
        let n = u64::MAX;
        let t = compile_fractal(&format!("0|- big = 1:2:6^{n}^{n}")).unwrap();
        let entries = lower(&t).unwrap();
        let last = expose(&t, &entries, 2, u128::from(n).pow(2) - 1).unwrap();
        let end = u128::from(n) - 1;
        assert_eq!(last.ancestry, [(2, end), (1, end), (0, 0)]);
        assert_eq!((last.component, last.local), (2, 0));
    }

    #[test]
    fn expose_orders_by_edges_before_component_and_skips_empty_children() {
        for (order, expected) in [
            ("a -- z -- b", [(2, 0), (0, 2), (1, 2)]),
            ("b -- z -- a", [(0, 0), (1, 0), (2, 2)]),
        ] {
            let src =
                format!("0|- a = 1:2:6\n0|- z = 0;0;0:6\n0|- b = 1;1;0:6\n0|- line = ({order}):8");
            let t = compile_fractal(&src).unwrap();
            let entries = lower(&t).unwrap();
            for (i, (component, child)) in expected.into_iter().enumerate() {
                let term = expose(&t, &entries, 4, i as u128).unwrap();
                assert_eq!(term.component, component);
                assert_eq!(term.leaf, if component == 2 { 0 } else { 2 });
                assert_eq!(term.ancestry[0], (4, 0));
                assert_eq!(term.ancestry[1], (3, child));
            }
        }
    }

    #[test]
    fn expose_rejects_unknown_empty_outside_overflow_and_stale_tables() {
        let n = u64::MAX;
        let src = format!("0|- a = 2:4:6\n0|- z = 0;0;0:6\n0|- b = {n};{n};0:6^{n}");
        let t = compile_fractal(&src).unwrap();
        let mut entries = lower(&t).unwrap();
        for root in [0, 1, 3, 4, usize::MAX] {
            assert!(expose(&t, &entries, root, 0).is_err());
        }
        assert!(expose(&t, &entries, 2, u128::MAX).is_err());
        assert!(expose(&t, &entries[..3], 2, 0).is_err());
        entries[2].counts = Some([1, 2, 3]);
        assert!(expose(&t, &entries, 2, 0).is_err());
    }

    #[test]
    fn all_basis_terms_zero_and_absence_are_distinct() {
        let t = table("0|- a = 3:3:6\n0|- b = 3:4:6\n0|- c = 1:2:6\n0|- empty = 0;0;0:6\n0|- x = 2:4:6\n0|- y = a ++ x");
        assert_eq!(t[0].counts, Some([1, 0, 0]));
        assert_eq!(t[1].counts, Some([0, 1, 0]));
        assert_eq!(t[2].counts, Some([0, 0, 1]));
        assert_eq!(t[3].counts, Some([0, 0, 0]));
        assert_eq!(t[4].counts, None);
        assert_eq!(t[5].counts, None);
        assert_eq!(t[5].extent, 2);
        assert_eq!(table("0|- c = Dimonhexon"), table("0|- c = 1:2:6"));
    }

    #[test]
    fn projection_does_not_collapse_distinct_loop_forms() {
        let mut keys = BTreeSet::new();
        for form in ["1:2:6", "1:2:8", "1:2:9", "1:2:9 yro", "0;0;1:6"] {
            let t = table(&format!("0|- a = {form}"));
            assert_eq!(t[0].counts, Some([0, 0, 1]));
            assert!(keys.insert(t[0].key));
        }
        let n = u64::MAX;
        for members in ["a ++ b ++ c", "c ++ a ++ b"] {
            let t = table(&format!(
                "0|- a = {n};0;0:6^{n}\n0|- b = {n};0;0:6^{n}\n0|- c = 2:4:6\n0|- d = {members}"
            ));
            assert_eq!(t.last().unwrap().counts, None);
        }
    }

    #[test]
    fn preserve_distinct_occurrences_and_propagate_inventory_through_folds() {
        let src = "0|- a = 1;0;1:6\n0|- b = 1;0;1:6\n1|- pair = a ++ b\n2|- shell = pair:8\n3|- upper = shell^2:ring";
        let hh = table(src);
        let hd = table(&src.replace("b = 1;0;", "b = 1;1;"));
        let alias = table(&src.replace("1|- pair = a ++ b", "0|- alt = b\n1|- pair = a ++ alt"));
        assert_eq!(alias, hh);
        assert_eq!(hh[0], hd[0]);
        assert_ne!(hh[0].key, hh[1].key);
        assert_eq!(hh[4].counts, Some([2, 0, 2]));
        assert_eq!(hd[4].counts, Some([2, 1, 2]));
        assert_eq!(hh.last().unwrap().counts, Some([4, 0, 4]));
        assert_eq!(hd.last().unwrap().counts, Some([4, 2, 4]));
        for (i, (x, y)) in hh.iter().zip(hd.iter()).enumerate() {
            assert_eq!(x.key == y.key, matches!(i, 0 | 2));
            assert_eq!(x.inputs, y.inputs);
        }
        assert_eq!(hd.last().unwrap().coordinate, 3);
        assert_eq!(hd.last().unwrap().extent, 4);
    }

    #[test]
    fn paths_have_one_copy_of_the_shared_middle_site() {
        let decl = "0|- a = 3:3:6\n0|- b = 3:4:6\n0|- c = 1:2:6\n";
        let mut keys = BTreeSet::new();
        for expr in [
            "a -- b -- c",
            "a ==_link b -- c",
            "a === b -- c",
            "a ~ b ~ c",
            "a ++ b ++ c",
            "a | b | c",
            "a || b || c",
            "c -- b -- a",
            "(a -- b -- c):ring",
            "(a -- b -- c):8",
        ] {
            let t = table(&format!("{decl}0|- out = {expr}"));
            let out = t.last().unwrap();
            assert_eq!(out.counts, Some([1, 1, 1]));
            assert_eq!(out.extent, 3);
            assert!(keys.insert(out.key));
        }
    }

    #[test]
    fn large_repeats_are_symbolic_and_all_products_and_sums_are_checked() {
        let n = u64::MAX;
        let s = format!("0|- a = {n};0;0:6^{n}");
        let t = table(&s);
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].counts, Some([u128::from(n).pow(2), 0, 0]));
        assert_eq!(t[1].extent, n.into());
        for (prog, reason) in [
            (format!("{s}^2"), "inventory product overflow"),
            (
                format!("{s}\n0|- b = {n};0;0:6^{n}\n0|- both = a ++ b"),
                "inventory addition overflow",
            ),
            (format!("0|- a = 1:2:6^{n}^{n}^2"), "extent overflow"),
        ] {
            assert_eq!(lower(&compile_fractal(&prog).unwrap()).unwrap_err(), reason);
        }
    }

    #[test]
    fn invalid_carried_identity_and_forged_incidence_fail_closed() {
        let mut t = compile_fractal(
            "0|- a = 1:2:6\n0|- b = 1:2:6\n0|- c = 1:2:6\n0|- line = a -- b -- c\n1|- outer = line",
        )
        .unwrap();
        let bad = [
            Node::Chain {
                links: vec![(0, 1, 1), (1, 0, 1)],
            },
            Node::Chain {
                links: vec![(0, 1, 1), (2, 1, 1)],
            },
            Node::Chain {
                links: vec![(0, 1, 4), (1, 2, 1)],
            },
            Node::Fusion {
                inputs: vec![0, 1, 2, 3],
            },
            Node::Fusion {
                inputs: vec![0, 1, 2, usize::MAX],
            },
        ];
        let original = t.nodes[3].clone();
        for n in bad {
            t.nodes[3] = n;
            assert!(lower(&t).is_err());
        }
        t.nodes[3] = original;
        t.nodes[4] = Node::Inner {
            source: 1,
            target: 0,
            root: 3,
        };
        assert!(lower(&t).is_err());
    }
}
