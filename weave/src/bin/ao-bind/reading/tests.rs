use super::*;

const BOOK: &str = include_str!("../../../../AOD.ao");
const PLAN: &str = include_str!("../../../../main/book/r01/section4.ao");

fn contains(receipt: &str, wants: &[&str]) {
    for w in wants {
        assert!(receipt.lines().any(|line| line == *w), "missing row {w}");
    }
}

#[test]
fn one_source_two_measures_and_two_orders_of_reduction() {
    let result = run(BOOK, PLAN).unwrap();
    contains(&result,&[
        "scope\ttransition\t8\t681",
        "pair\t8\t0000\t0001",
        "calc\tconditionHOne\tgivenTraversal\t1\tforward / departures",
        "calc\tconditionHOne\tobserved\t5/12\tforward / rowCount",
        "calc\tmemoryIncidence\tafcFlux\t-1/11\tdirectedMass - opposedMass",
        "forms\t4\t0000,0001,0011,0011\t56*x + 43*y\t2*x + y\t3\t99",
        "forms\t4\t0000,0001,0001,0011\t86*y\t2*y\t2\t86",
        "orientedForms\t4\t0000,0001,0011,0011\t0",
        "equivalence\t4\t0000,0001,0011,0011\t56/99*x + 43/99*y\t2/3*x + 1/3*y",
        "witness\tvisible\t4,0011\t0001\t0000,0001,0011,0011\t56\t99\t0000,0001,0001,0011\t0\t86\t4816",
        "audit\tvertexDirect\t18\t14\t13",
        "audit\tvertexTerminal\t18\t14\t13",
        "audit\ttaggedDirect\t61\t41\t0",
        "audit\ttaggedTerminal\t61\t41\t0",
        "audit\ttaggedFlags\t144\t101\t39",
        "oriented\t+1\t20","oriented\t-1\t20",
    ]);
    for (prefix, n) in [
        ("calc\t", 21),
        ("check\t", 24),
        ("calc\tconditionHOne\t", 4),
        ("check\tconditionHOne\t", 5),
        ("verified\tequivalence\t100\t", 4),
    ] {
        assert_eq!(result.lines().filter(|s| s.starts_with(prefix)).count(), n);
    }
    let mut tips = result
        .lines()
        .filter(|s| s.starts_with("sample\t0000,0001,0011,0011\t0011\t0001\t"))
        .map(|s| s.split('\t').skip(6).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    tips.sort();
    assert_eq!(
        tips,
        [["+2", "0", "0", "0", "28"], ["-2", "1", "0", "0", "28"]]
    );
}

fn stable(receipt: &str) -> Vec<&str> {
    receipt
        .lines()
        .filter(|s| {
            matches!(
                s.split('\t').next(),
                Some(
                    "calc"
                        | "fact"
                        | "forms"
                        | "laws"
                        | "verified"
                        | "audit"
                        | "pair"
                        | "equivalence"
                )
            )
        })
        .collect()
}

#[test]
fn opaque_ids_order_and_read_spelling() {
    let source = paper::scene(BOOK, "transition").unwrap();
    let (log, h) = super::super::scene::committed(&source).unwrap();
    let mut renamed = String::new();
    let mut lines = log.lines();
    writeln!(renamed, "{}", lines.next().unwrap()).unwrap();
    for line in lines.rev() {
        let mut f: Vec<String> = line.split('\t').map(str::to_owned).collect();
        for s in &mut f[1..3] {
            let n = s.parse::<u64>().unwrap();
            if n > 0 {
                *s = (u64::MAX - n).to_string();
            }
        }
        writeln!(renamed, "{}", f.join("\t")).unwrap();
    }
    let a = project(BOOK, PLAN, &log, h).unwrap();
    let b = project(BOOK, PLAN, &renamed, h).unwrap();
    assert_eq!(stable(&a), stable(&b));
    let aliased = BOOK
        .replace("0|- wave = 1:2:6", "0 ⊢ wave = 1:2:6")
        .replace("0|- initial wave +1", "0 ⊢ initial wave +1");
    let c = run(&aliased, &PLAN.replace("transition", "trial")).err();
    assert!(c.is_some());
    let renamed = aliased
        .replace("native transition at", "native trial at")
        .replace("study conditionHOne at", "study renamed at");
    let d = run(
        &renamed,
        &PLAN
            .replace("scope transition", "scope trial")
            .replace("study conditionHOne", "study renamed"),
    )
    .unwrap();
    assert_eq!(
        stable(&a),
        stable(&d.replace("\trenamed\t", "\tconditionHOne\t"))
    );
}

#[test]
fn distinct_destinations_and_changed_horizon() {
    let source = paper::scene(BOOK, "transition").unwrap();
    let square = source
        .replace("{0000,0001,0011}", "{0000,0001,0010,0011}")
        .replace("(0,6]", "(0,5]")
        .replace("(4,8]", "(4,7]");
    let result = run(&BOOK.replace(&source, &square), PLAN).unwrap();
    contains(
        &result,
        &[
            "scope\ttransition\t7\t820",
            "fact\tkernelRow\t143",
            "calc\tconditionHOne\tobserved\t4/11\tforward / rowCount",
            "calc\tconditionHOne\tgivenTraversal\t26/47\tforward / departures",
            "audit\ttaggedFlags\t220\t144\t40",
        ],
    );
    let h = run(
        &BOOK.replace(&source, &source.replace("(4,8]", "(4,7]")),
        PLAN,
    )
    .unwrap();
    assert!(!h.contains("56*x + 43*y"));
    let small = source.lines().take(4).collect::<Vec<_>>().join("\n") + "\n0 ⊢ (B, ∂_T B, (0,2])\n";
    assert!(run(&BOOK.replace(&source, &small), PLAN)
        .unwrap_err()
        .contains("unbound first"));
}

#[test]
fn changed_observation_cannot_select_an_event() {
    let light = "scope transition\nobserve events k id parent token before after tip bip flip\nend";
    let events = run(BOOK, light).unwrap();
    let alternative = PLAN.replace("0001=x 0011=y", "0001=a 0011=b").replace(
        "  study conditionHOne\n  study memoryIncidence",
        "  study memoryIncidence\n  study conditionHOne",
    );
    let a = run(BOOK, &alternative).unwrap();
    assert!(a.starts_with(&events));
    assert!(a.contains("56*a + 43*b"));
    assert!(a.contains("calc\thistoryLaws\tresidual\t4816\t"));
    let changed = BOOK.replace(
        "calc fibreTotal = hinges + dwells",
        "calc fibreTotal = dwells + hinges",
    );
    assert!(run(&changed, PLAN)
        .unwrap()
        .contains("\t168\tdwells + hinges\n"));
    let refused = BOOK.replace(
        "check stayed + departures == rowCount",
        "check stayed + departures != rowCount",
    );
    assert!(run(&refused, PLAN).unwrap_err().contains("failed check"));
    let wrong = PLAN.replace("letter * paths", "letter * (paths + 1)");
    assert!(run(BOOK, &wrong)
        .unwrap_err()
        .contains("failed relation check"));
}

#[test]
fn reject_malformed_scopes_keys_and_unsupported_evidence() {
    for line in [
        "relation a = events where parent == k",
        "relation a = events where id == 152",
        "relation a = events calc z = token + 1",
        "relation a = events link events on k take dup=token",
        "relation a = events first id",
        "relation a = events first -k",
        "relation a = events mark after as letter 0001=x 0011=x",
        "relation a = events mark after as letter 0011=v0000",
        "relation events = events where k == 1",
        "relation fact = events where k == 1",
        "relation a = events calc n = 1 / 0",
        "fact q = events.k",
        "fact q = count missing",
        "study atomicKernel",
        "study conditionHOne",
        "audit a = events by k across id at after compare tip / bip",
        "audit a = events by k across id at after compare tip / k",
        "observe events id id",
        "scope transition",
        "feedback events",
        "0|- initial wave +2",
        "end\nstudy conditionHOne",
    ] {
        let plan = format!("scope transition\n{line}\nend");
        assert!(run(BOOK, &plan).is_err(), "accepted {line}");
    }
}

#[test]
fn equal_ratios_need_not_have_equal_multiplicity() {
    let mut t = Table::with(&[
        ("k", Kind::Number),
        ("id", Kind::Id),
        ("v", Kind::Vertex),
        ("n", Kind::Number),
        ("d", Kind::Number),
    ]);
    for (id, weight) in [("a", 1), ("b", 2)] {
        for v in ["left", "right"] {
            t.rows.push(vec![
                Cell::num(1),
                Cell::Label(id.into()),
                Cell::Label(v.into()),
                Cell::num(weight),
                Cell::num(2 * weight),
            ]);
        }
    }
    let args = &["k", "across", "id", "at", "v", "compare", "n", "/", "d"];
    let mut out = String::new();
    assert!(audit::compare("example", &t, args, &mut out)
        .unwrap()
        .rows
        .is_empty());
    assert_eq!(out, "audit\texample\t1\t1\t0\n");
    t.rows.pop();
    assert!(audit::compare("example", &t, args, &mut out).is_err());
}
