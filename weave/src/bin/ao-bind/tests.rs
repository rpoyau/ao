use super::*;
use frontier::Totals;
const SLIT: &str = include_str!("../../../ao/fixtures/binding/slit.ao");
const PAIR: &str = include_str!("../../../ao/fixtures/binding/pair.ao");
const BENCH: Policy = Policy::ExclusiveE2 { cost: 6 };

fn check(src: &str, policy: Policy, other: bool) -> Totals {
    let p = wiring::compile(src).unwrap();
    let b = Bound::mount(&p).unwrap();
    let state = b.initial.owners().to_vec();
    let target = if b.seeds.is_empty() {
        Some(b.site("/incident/current").unwrap())
    } else {
        None
    };
    let depth = if target.is_some() { 6 } else { 3 };
    let t = b
        .explore(target, depth, policy, other, |_, _, _| {})
        .unwrap();
    assert_eq!(state, b.initial.owners());
    t
}

#[test]
fn identity_and_initial_silence() {
    let text=SLIT.replace("bind /incident", "0|- also = incident\nbind /also/current /private/lens\nbind /private/lens /private/k\nbind /incident");
    let p = wiring::compile(&text).unwrap();
    let b = Bound::mount(&p).unwrap();
    assert_eq!(b.site("/private/k"), b.site("/incident/current"));
    assert!(b.site("/private/other").is_err());
    assert!(b.site("/between/aout").is_err());
    assert_eq!(b.initial.owners().len(), 5);
    assert_ne!(b.site("/between/left"), b.site("/between/right"));
    for (i, o) in b.initial.owners().iter().enumerate() {
        assert!(o.node().carrier.binding().is_bound());
        assert_eq!((o.node().cut, o.received_packets()), (0, 0));
        assert_eq!(
            (b.initial.states()[i].tip, b.initial.states()[i].contact),
            (None, None)
        );
    }
    let q = wiring::compile(SLIT).unwrap();
    assert!(Bound::mount(&q).unwrap().site("/private/k").is_err());
}
#[test]
fn depth_six_is_support_only() {
    let t = check(SLIT, Policy::Unbound, false);
    let (mut edge, mut fibre) = (8, 0);
    for r in &t.rows[1..] {
        assert_eq!(r.prefixes, edge + fibre);
        assert_eq!((r.returns, r.delivered), (r.unresolved, 0));
        (edge, fibre) = (3 * edge + 8 * fibre, edge + fibre);
    }
    assert_eq!(
        (t.rows[6].retained, t.rows[6].flips, t.lag, t.received),
        (24, 24, 0, 0)
    );
    assert_eq!(t, check(SLIT, Policy::Unbound, true));
    let larger = SLIT.replace("incident = 1:2:6", "incident = 3:3:6");
    assert_eq!(t, check(&larger, Policy::Unbound, false));
}
#[test]
fn two_outlets_are_disjoint_alternatives() {
    let t = check(SLIT, BENCH, false);
    assert_eq!(t.max_links, 1);
    assert_eq!(t.by_recipient.len(), 2);
    let per_arm = t.by_recipient[&2];
    assert_eq!(per_arm, t.by_recipient[&3]);
    // At k=3,4,5 the eight starts yield 1, 4, 20 fresh tips each.
    // A tip can fold into this arm once. The remaining three, two or
    // one source decisions have 104, 21 or 4 admissible continuations.
    assert_eq!(per_arm, 8 * (104 + 4 * 21 + 20 * 4));
    assert_eq!((t.received, t.contact, t.lag), (2 * per_arm, 0, 0));
    assert_eq!(t, check(SLIT, BENCH, true));
    let mut lines: Vec<_> = SLIT.lines().collect();
    lines.swap(12, 13);
    assert_eq!(t, check(&lines.join("\n"), BENCH, false));
    assert_eq!(
        t,
        check(
            &SLIT.replace("gA", "gFirst").replace("/between", "/io"),
            BENCH,
            false
        )
    );
}
#[test]
fn two_folds_keep_distinct_provenance() {
    let p = wiring::compile(PAIR).unwrap();
    let b = Bound::mount(&p).unwrap();
    let mut paired = 0;
    let t = b
        .explore(None, 3, BENCH, false, |_, h, f| {
            let Some(join) = f.states()[2].contact else {
                return;
            };
            paired += 1;
            assert_eq!(h.len(), 3);
            assert_eq!(join.legs, [h[0].leg, h[1].leg]);
            assert_eq!(h[2].leg.child, Some(join.outer));
            assert_ne!(join.legs[0].from, join.legs[1].from);
            assert_eq!((join.lag, join.attention), (None, None));
            assert_eq!(f.states()[4].tip, None);
            for w in h {
                assert_eq!(w.post.cut, w.parent.cut + 1);
                assert_eq!(w.leg.emitted, w.post.cut);
                assert_eq!(w.pressure as i128 - 6, w.path.total());
                assert!(w.recipient.binding.parents != 0);
                assert!(w.leg.received > w.leg.emitted);
            }
        })
        .unwrap();
    assert_eq!(
        (t.leaves, t.received, paired, t.lag),
        (21 * 21 * 6, 246, 3, 0)
    );
    assert_eq!(t, check(PAIR, BENCH, true));
}
#[test]
fn nothing_can_force_a_comparison() {
    for disabled in ["⋈_", "(RCD)", "/b/sheddic/exo"] {
        let text = PAIR
            .lines()
            .filter(|s| !s.contains(disabled))
            .collect::<Vec<_>>()
            .join("\n");
        let t = check(&text, BENCH, false);
        assert!(t.received > 0);
        assert_eq!(t.contact, 0);
    }
    for text in [
        PAIR.replace("/near/b\n/near/a --", "/near/b [1,4]\n/near/a --"),
        PAIR.replace(
            "/b/sheddic/exo -> /near/in via E2 axis E1",
            "/b/sheddic/exo -> /near/in via E2 axis E2",
        ),
        PAIR.replace("a ++ b", "b ++ a"),
    ] {
        assert_eq!(check(&text, BENCH, false).contact, 0);
    }
    let mixed = PAIR.replace(
        "/near/a ⋈_B /near/b",
        "/near/a ⋈_B /near/b\n/near/b ⋈_B /near/a [1,5]",
    );
    assert!(Bound::mount(&wiring::compile(&mixed).unwrap()).is_err());
}
#[test]
fn no_pressure_no_transfer_and_no_implicit_partition() {
    assert_eq!(check(PAIR, Policy::Unbound, false).received, 0);
    for cost in [9, 10, u64::MAX] {
        assert_eq!(check(PAIR, Policy::ExclusiveE2 { cost }, false).received, 0);
    }
    assert_eq!(
        check(&PAIR.replace("(0,6]", "(0,3]"), BENCH, false).received,
        0
    );
    for kind in ["C6", "C8", "C12"] {
        let t = check(
            &PAIR.replace("via E2", &format!("via {kind}")),
            BENCH,
            false,
        );
        assert_eq!(t.received, 0);
        assert!(t.rows[4].incompatible > 0);
    }
}
#[test]
fn budget_and_unbound_ports_fail_closed() {
    let p = wiring::compile(PAIR).unwrap();
    let b = Bound::mount(&p).unwrap();
    for depth in [0, 12, usize::MAX] {
        assert!(b
            .explore(None, depth, BENCH, false, |_, _, _| panic!())
            .is_err());
    }
    assert!(b
        .explore(Some(1), 2, BENCH, false, |_, _, _| panic!())
        .is_err());
    assert!(b.site("/observe/current").is_err());
}
#[test]
fn same_tip_cannot_fund_a_second_fold() {
    use afc_core::{LocalContrast, Q4Axis};
    use ao_runtime::mapped::{exclusive::Hold, Action, Input};
    let p = wiring::compile(PAIR).unwrap();
    let b = Bound::mount(&p).unwrap();
    let mut f = b.initial.clone();
    // Unit-test setup only. Never an experiment input.
    f.commit(Action::Local(0, Input::Hinge)).unwrap();
    f.commit(Action::Local(
        0,
        Input::Edge(Q4Axis::E1, LocalContrast::Neg),
    ))
    .unwrap();
    let parent = f.states()[0].tip.unwrap();
    assert!(matches!(
        f.reserve_e2(1, parent, (0, 6), 6),
        Err(Hold::Unbound)
    ));
    assert!(matches!(
        f.reserve_e2(0, parent, (0, 3), 6),
        Err(Hold::Outside)
    ));
    assert!(matches!(
        f.reserve_e2(0, parent, (0, 6), 9),
        Err(Hold::NoSurplus)
    ));
    let before = f.states().to_vec();
    {
        let _unused = f.reserve_e2(0, parent, (0, 6), 6).unwrap();
    }
    assert_eq!(before, f.states());
    f.reserve_e2(0, parent, (0, 6), 6)
        .unwrap()
        .deliver()
        .unwrap();
    assert!(matches!(
        f.reserve_e2(0, parent, (0, 6), 6),
        Err(Hold::Unbound)
    ));
    assert_eq!(f.owners()[2].received_packets(), 1);
}

#[test]
fn mirror_checks_are_nonvacuous_and_keep_the_input_fixed() {
    let p = wiring::compile(SLIT).unwrap();
    assert!(mirror::local(&p, "/incident/current", 7).is_err());
    assert!(mirror::local(&p, "/between/incident", 3).is_err());
    mirror::local(&p, "/incident/current", 6).unwrap();
    let p = wiring::compile(PAIR).unwrap();
    let original = p.clone();
    assert!(mirror::pair(&p, 3, 9).is_err());
    mirror::pair(&p, 3, 6).unwrap();
    assert_eq!(p, original);
}

const HH: &str = include_str!("../../../ao/fixtures/inventory/hh.ao");
const HD: &str = include_str!("../../../ao/fixtures/inventory/hd.ao");
const FOLDS: &str = include_str!("../../../ao/fixtures/inventory/folds.ao");

#[test]
fn changing_one_coefficient_changes_only_related_carriers() {
    let p = wiring::compile(HH).unwrap();
    let q = wiring::compile(HD).unwrap();
    let a = Bound::mount(&p).unwrap();
    let b = Bound::mount(&q).unwrap();
    assert_eq!(a.initial.owners()[0], b.initial.owners()[0]);
    for i in [1, 2] {
        let x = a.initial.owners()[i].node();
        let y = b.initial.owners()[i].node();
        assert_ne!(x.carrier.terms(), y.carrier.terms());
        assert_ne!(x.carrier.binding().root, y.carrier.binding().root);
        assert_eq!((x.cut, x.vertex), (y.cut, y.vertex));
        assert_eq!(b.initial.owners()[i].received_packets(), 0);
    }
    assert_eq!(
        a.initial.owners()[2].node().carrier.terms(),
        Some([2, 0, 2])
    );
    assert_eq!(
        b.initial.owners()[2].node().carrier.terms(),
        Some([2, 1, 2])
    );
    let raw = check(HH, Policy::Unbound, false);
    assert_eq!(raw, check(HD, Policy::Unbound, true));
    assert_eq!(
        (raw.leaves, raw.received, raw.contact, raw.lag),
        (2646, 0, 0, 0)
    );
    assert!(raw.rows.iter().any(|r| r.unresolved > 0));
}
#[test]
fn nested_fold_retains_both_sources_in_the_terminal_history() {
    let p = wiring::compile(FOLDS).unwrap();
    let b = Bound::mount(&p).unwrap();
    let before = b.initial.owners().to_vec();
    let t = b
        .explore(None, 3, BENCH, false, |_, h, f| {
            if let Some(c) = f.states()[2].contact {
                assert_eq!(
                    c.legs.map(|l| l.source_terms),
                    [Some([1, 0, 1]), Some([1, 1, 1])]
                );
                assert_eq!(c.legs, [h[0].leg, h[1].leg]);
                assert_eq!(h[2].leg.source_terms, Some([2, 1, 2]));
                assert_eq!(h[2].leg.source_binding, c_binding(f));
                assert_eq!(h[2].leg.child, Some(c.outer));
                assert_eq!(f.owners()[4].node().carrier.terms(), Some([2, 1, 3]));
                assert_eq!(f.states()[4].tip, None);
            }
        })
        .unwrap();
    assert_eq!(t.contact, 3);
    assert_eq!(before, b.initial.owners());
    fn c_binding(f: &ao_runtime::mapped::Fabric) -> afc_core::RelationBinding {
        f.owners()[2].node().carrier.binding()
    }
}
#[test]
fn repeated_exposure_is_addressed_without_certifying_a_return() {
    let p =
        wiring::compile("0|- a = 1;0;1:6\n0|- b = 1;1;1:6\n1|- c = a ++ b\n2|- outer = c^2:ring")
            .unwrap();
    let b = Bound::mount(&p).unwrap();
    let id = b.site("/outer/current").unwrap();
    let (one, a) = b.child(id, 3).unwrap();
    let (two, z) = b.child(id, 8).unwrap();
    assert_ne!(one.ancestry, two.ancestry);
    assert_eq!(one.leaf, two.leaf);
    assert_ne!(a.states()[0].binding, z.states()[0].binding);
    assert_eq!(z.owners()[0].node().carrier.terms(), Some([0, 1, 0]));
    assert_eq!(z.states()[0].cut, 0);
    assert_eq!(z.states()[0].tip, None);
    assert!(b.child(id, 10).is_err());
}
#[test]
fn known_empty_and_unknown_are_distinct() {
    let p = wiring::compile("0|- a = 0;0;0:6\n0|- b = 2:4:6").unwrap();
    let b = Bound::mount(&p).unwrap();
    assert_eq!(b.initial.owners()[0].node().carrier.terms(), Some([0; 3]));
    assert_eq!(b.initial.owners()[1].node().carrier.terms(), None);
    assert!(b
        .explore(Some(0), 1, Policy::Unbound, false, |_, _, _| {})
        .is_err());
    assert!(b.child(1, 0).is_err());
    let p = wiring::compile("0|- a = 0;0;0:6\n0|- initial a +1").unwrap();
    assert!(Bound::mount(&p).is_err());
}
