//! R03a is an opt-in description of pending incidences.
use ao_tiny::topology::{compile, compile_fractal, Node};

fn module(rhs: &str) -> String {
    format!("substrate pure\nscope S at 1 |- 0 over (0,8]:\n    group x = {rhs}\n    at Read:\n        x => observe out")
}

#[test]
fn named_support_is_numeric_syntax_in_both_front_ends() {
    for (name, literal) in [
        ("Dimonhexon", "1:2:6"),
        ("Tritriohexon", "3:3:6"),
        ("Tetratriohexon", "3:4:6"),
        ("Dimonocton", "1:2:8"),
        ("Dimondecon", "1:2:10"),
        ("Dimonnanyro", "1:2:9_yro"),
        ("Tritrioseptyro", "3:3:7_yro"),
    ] {
        let bare = |x| compile_fractal(&format!("0|- x = ({x}^8):ring")).unwrap();
        assert_eq!(bare(name), bare(literal));
        let scoped = module(literal);
        let alias = module(name).replace("group x", "loop x");
        assert_eq!(compile(&alias).unwrap(), compile(&scoped).unwrap());
        let shadow = alias
            .replace("loop x", &format!("loop {name}"))
            .replace("x =>", &format!("{name} =>"));
        assert_eq!(compile(&shadow).unwrap_err().line, 3);
        assert!(compile(&alias.replace("observe out", &format!("observe {name}"))).is_err());
        assert!(compile_fractal(&format!("0|- {name} = 1")).is_err());
    }
}

#[test]
fn odd_pair_qualifier_stays_explicit_and_counts_require_it() {
    let plain = compile_fractal("0|- x = 1:2:9").unwrap();
    let marked = compile_fractal("0|- x = 1:2:9_yro").unwrap();
    assert_ne!(plain, marked);
    for suffix in ["yro", " yro", "_yro"] {
        assert_eq!(
            marked,
            compile_fractal(&format!("0|- x = 1:2:9{suffix}")).unwrap()
        );
        assert!(compile(&module(&format!("0;0;1:7{suffix}"))).is_ok());
        assert!(compile(&module(&format!("1:2:8{suffix}"))).is_err());
    }
    for bad in [
        "0;0;1:7",
        "1:2:9_yro yro",
        "1:2:7_yros",
        "1:2:9_YRO",
        "1:2:9_yro^0",
        "1:2:18446744073709551616_yro",
        "dimonnanyro",
        "Dimon",
        "Dimonhexon()",
    ] {
        assert!(compile_fractal(&format!("0|- x = {bad}")).is_err(), "{bad}");
        assert!(compile(&module(bad)).is_err(), "{bad}");
    }
}

#[test]
fn occurrence_identity_survives_aliases_and_reused_maps() {
    let src = "0|- pA = Tritriohexon\n0⊢ pB = 3:3:6\n11_8|− x = pA | pB";
    assert!(compile_fractal(&format!("{src} | pA")).is_err());
    let p = compile_fractal(&format!("{src}\n11_8|- again = pA")).unwrap();
    assert_eq!(p.declarations[3].2, 2);
    assert_eq!(p.nodes[0], p.nodes[1]);
    assert_eq!(p.declarations[0].2, 0);
    assert_eq!(p.declarations[1].2, 1);
    assert_eq!(
        p.nodes[2],
        Node::Inner {
            source: 0,
            target: 1,
            root: 0
        }
    );
    assert_eq!(
        p.nodes[3],
        Node::Inner {
            source: 0,
            target: 1,
            root: 1
        }
    );
    assert_eq!(p.nodes[4], Node::Cut { sides: vec![2, 3] });
}

#[test]
fn aliases_do_not_execute_or_read_back() {
    let scoped = module("Dimonnanyro").replace("group x", "loop x");
    let plan = compile(&scoped).unwrap();
    assert_eq!(plan.reads.len(), 1);
    assert_eq!(plan.topology.nodes.len(), 1);
    for binder in ["⊢", "|−", "|-"] {
        let source = scoped.replace("|-", binder);
        assert_eq!(compile(&source).unwrap(), plan);
        assert!(ao_tiny::parse_and_check(&source).is_err());
        assert!(ao_tiny::parse_and_check(&format!("0{binder} x = Dimonnanyro")).is_err());
    }
    for line in [
        "        out => observe next",
        "    loop y = out",
        "    loop y = Dimonhexon ++ out",
        "    loop y = x => shed",
    ] {
        assert!(compile(&format!("{scoped}\n{line}")).is_err());
    }
    for rhs in ["Dimonhexon => observe s", "Dimonnanyro => shed", "admit(x)"] {
        assert!(compile_fractal(&format!("0|- x = {rhs}")).is_err());
    }
}

#[test]
fn nested_repeats_retain_symbolic_factors_without_multiplication() {
    let count = u64::MAX;
    let mut src = String::from("0|- a0 = Dimonhexon");
    for i in 1..=256 {
        src.push_str(&format!("\n{i}|- a{i} = (a{}^{count}):ring", i - 1));
    }
    let plan = compile_fractal(&src).unwrap();
    assert_eq!(plan.nodes.len(), 1 + 256 * 3);
    for (i, triple) in plan.nodes[1..].chunks_exact(3).enumerate() {
        assert_eq!(
            triple[0],
            Node::Inner {
                source: i,
                target: i + 1,
                root: 3 * i
            }
        );
        assert_eq!(
            triple[1],
            Node::Repeat {
                template: 3 * i + 1,
                count
            }
        );
        assert_eq!(
            triple[2],
            Node::Ring {
                repeat: 3 * i + 2,
                gates: count
            }
        );
    }
}
