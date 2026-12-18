//! Literal program front end. Only this executable profile interprets a
//! shell as a nested Q4 chart. Existing syntax and legacy runs are unchanged.
use super::Bound;
use ao_runtime::mapped::relational::{Evaluation, Interface};
use ao_tiny::{inventory, shells, topology::Node, wiring};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Program {
    pub(super) plan: wiring::Plan,
    pub(super) mask: Vec<[u8; 4]>,
    charts: Vec<shells::Shell>,
}
impl Program {
    pub(super) fn compile(src: &str) -> Result<Self, String> {
        let (header, body) = src.split_once('\n').ok_or("missing realization")?;
        let fields = header.split_whitespace().collect::<Vec<_>>();
        let order = match fields.as_slice() {
            ["realize", "open"] => None,
            ["realize", "shell", axes @ ..] if axes.len() == 4 => {
                let mut o = [0usize; 4];
                for (i, &name) in axes.iter().enumerate() {
                    o[i] = ["E1", "E2", "E3", "E4"]
                        .iter()
                        .position(|&x| x == name)
                        .ok_or("unknown shell axis")?;
                }
                if o.iter().collect::<BTreeSet<_>>().len() != 4 {
                    return Err("duplicate axis".into());
                }
                Some(o)
            }
            _ => {
                return Err(
                    "declare realize shell and a permutation of E1 E2 E3 E4, or realize open"
                        .into(),
                )
            }
        };
        let plan = wiring::compile(body)?;
        let t = &plan.topology;
        let mut charts = shells::lower(t, &inventory::lower(t)?)?;
        let mut mask = Vec::new();
        for shell in &mut charts {
            if let Some(axes) = order {
                let inc = shell.incidence;
                for i in 0..4 {
                    shell.incidence[axes[i]] = inc[i];
                }
                mask.push(shell.mask());
            } else {
                mask.push([1; 4]);
            }
        }
        Ok(Self { plan, mask, charts })
    }
    pub(super) fn interfaces(&self, b: &Bound<'_>) -> Result<Vec<Interface>, String> {
        let t = &self.plan.topology;
        let by_root = b
            .roots
            .iter()
            .enumerate()
            .map(|(i, &n)| (n, i))
            .collect::<BTreeMap<_, _>>();
        let mut pairs = BTreeMap::new();
        for (&root, &target) in &by_root {
            let Node::Fusion { inputs } = &t.nodes[root] else {
                continue;
            };
            let [x, y] = inputs.as_slice() else {
                return Err("live lifts require ordered binary inputs".into());
            };
            let (Node::Inner { root: x, .. }, Node::Inner { root: y, .. }) =
                (&t.nodes[*x], &t.nodes[*y])
            else {
                return Err("live fold requires explicit coordinate carries".into());
            };
            let key = (
                *by_root.get(x).ok_or("undeclared left")?,
                *by_root.get(y).ok_or("undeclared right")?,
            );
            if pairs.insert(key, target).is_some() {
                return Err("ambiguous structural lift".into());
            }
        }
        let mut maps = Vec::new();
        for rel in &self.plan.relations {
            let (a, d) = (b.owners[rel.from], b.owners[rel.to]);
            let Some(contact) = self.plan.contacts.iter().find(|c| {
                let ij = (b.owners[c.from], b.owners[c.to]);
                c.scope == rel.scope && (ij == (a, d) || ij == (d, a))
            }) else {
                continue;
            };
            if (contact.u, contact.v) != (rel.u, rel.v) {
                return Err("live contact and directed comparison need the same interval".into());
            }
            // Contact plus RCD can compare. Only a matching ordered ++ at a
            // distinct coordinate can propose a structural fold.
            maps.push(Interface {
                from: a,
                to: d,
                outer: pairs.get(&(a, d)).copied(),
                window: (rel.u, rel.v),
            });
        }
        // Backward Fractal references provide a dependency order. No
        // operand times and no Sheddic routes participate in this ordering.
        maps.sort_by_key(|x| b.roots[x.from].max(b.roots[x.to]));
        Ok(maps)
    }
    fn evaluate(&self, evidence: bool) -> Result<(Bound<'_>, Vec<Interface>, Evaluation), String> {
        let b = Bound::mount_with(&self.plan, Some(&self.mask))?;
        let maps = self.interfaces(&b)?;
        let outcome = b.initial.relational(&maps, evidence)?;
        Ok((b, maps, outcome))
    }
}
fn number(n: Option<impl ToString>) -> String {
    n.map(|v| v.to_string()).unwrap_or_default()
}
fn slash<const N: usize, T: ToString>(xs: [T; N]) -> String {
    xs.map(|x| x.to_string()).join("/")
}
pub fn lifts(src: &str) -> Result<(), String> {
    let program = Program::compile(src)?;
    let b = Bound::mount_with(&program.plan, Some(&program.mask))?;
    let maps = program.interfaces(&b)?;
    let [map] = maps.as_slice() else {
        return Err("one direct comparison required".into());
    };
    let (_, out) = b.initial.representatives(*map, true)?;
    show_events(&maps, &out, "sample");
    Ok(())
}

fn show_events(maps: &[Interface], out: &Evaluation, local: &str) {
    println!("id,map,k,kind,left_id,right_id,left_word,right_word,axis_a,axis_b,count_a,count_b,pressure,lag,attention,emit_a,emit_b,receive_a,receive_b,hinge,end,vertex,outer_return");
    for c in &out.candidates {
        let m = maps[c.map];
        let kind = if c.direct.is_some() { local } else { "nested" };
        let w = |i, j| {
            if c.direct.is_some() {
                out.words[&(i, j)].as_str()
            } else {
                ""
            }
        };
        println!(
            "{}",
            [
                c.id.to_string(),
                c.map.to_string(),
                c.cut.to_string(),
                kind.to_owned(),
                c.source[0].to_string(),
                c.source[1].to_string(),
                w(m.from, c.source[0]).into(),
                w(m.to, c.source[1]).into(),
                format!("{:?}", c.axes[0]),
                format!("{:?}", c.axes[1]),
                number(c.direct.map(|x| x.counts[0])),
                number(c.direct.map(|x| x.counts[1])),
                number(c.direct.map(|x| x.pressure)),
                number(c.direct.and_then(|x| x.lag)),
                number(c.direct.and_then(|x| x.attention)),
                number(c.legs.map(|l| l[0].emitted)),
                number(c.legs.map(|l| l[1].emitted)),
                number(c.legs.map(|l| l[0].received)),
                number(c.legs.map(|l| l[1].received)),
                number(c.hinge),
                number(c.end),
                number(c.end.map(|_| c.vertex)),
                number(c.outer_cut),
            ]
            .join(",")
        );
    }
}
pub fn run(src: &str, events: bool) -> Result<(), String> {
    let program = Program::compile(src)?;
    let (b, maps, out) = program.evaluate(events)?;
    if events {
        show_events(&maps, &out, "local");
    } else {
        for (i, &root) in b.roots.iter().enumerate() {
            let c = program.charts[root];
            println!(
                "site={i} inventory={} incidence={} mask={} walks={} shell={}",
                b.table[root].counts.map(slash).unwrap_or_default(),
                slash(c.incidence),
                slash(program.mask[root]),
                c.walks,
                c.shell
            );
        }
        println!(
            "interfaces={} sheddic_routes={} sheddic_permits=0 excess=unbound",
            maps.len(),
            program.plan.routes.len()
        );
        for (r, m) in maps.iter().enumerate() {
            println!(
                "map={r} from={} to={} outer={} lo={} hi={}",
                m.from,
                m.to,
                number(m.outer),
                m.window.0,
                m.window.1
            );
        }
        println!("map,k,left,right,ltips,rtips,hits,repeated,qualified,zero,applied,closed,open,qualified_closed");
        for (&(r, k), s) in &out.rows {
            println!(
                "{r},{k},{},{},{},{},{},{},{},{},{},{},{},{}",
                s.left,
                s.right,
                s.ltips,
                s.rtips,
                s.hits,
                s.repeated,
                s.qualified,
                s.zero,
                s.applied,
                s.closed,
                s.open,
                s.qualified_closed
            );
        }
    }
    Ok(())
}

pub fn timing(src: &str, examples: bool) -> Result<(), String> {
    let program = Program::compile(src)?;
    let b = Bound::mount_with(&program.plan, Some(&program.mask))?;
    let maps = program.interfaces(&b)?;
    let [map] = maps.as_slice() else {
        return Err("one direct comparison required".into());
    };
    let rows = b.initial.timing(*map, examples)?;
    if examples {
        println!("k,left_word,right_word,hits,counts,pressure,lag,attention,applied,current_before,current_after");
    } else {
        println!("k,left,right,hits,negative,zero,positive,applied_negative,applied_zero,applied_positive");
    }
    for (k, row) in rows.iter().enumerate() {
        if examples {
            for x in row.evidence.values() {
                let h = x.hits.last().ok_or("missing hit")?;
                let cuts = x
                    .hits
                    .iter()
                    .map(|h| h.a.cut.to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                println!(
                    "{},{},{},{},{},{},{},{},{},{},{}",
                    x.cut,
                    x.words[0],
                    x.words[1],
                    cuts,
                    slash(h.counts),
                    h.pressure,
                    number(h.lag),
                    number(h.attention),
                    x.applied,
                    x.before,
                    x.after
                );
            }
        } else {
            println!(
                "{},{},{},{},{},{},{},{},{},{}",
                k + 1,
                row.left,
                row.right,
                row.hits,
                row.signed[0],
                row.signed[1],
                row.signed[2],
                row.applied[0],
                row.applied[1],
                row.applied[2]
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAIR: &str = include_str!("../../../ao/fixtures/live/hd.ao");
    const NESTED: &str = include_str!("../../../ao/fixtures/live/nested.ao");
    fn evaluate(src: &str, observe: bool) -> Evaluation {
        Program::compile(src).unwrap().evaluate(observe).unwrap().2
    }
    #[test]
    fn direct_does_not_require_structural_or_sheddic_paths() {
        let short = PAIR.replace("0,6]", "0,4]");
        let stripped = short
            .lines()
            .filter(|s| !s.starts_with("SheddicPath"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(evaluate(&short, true), evaluate(&stripped, true));
        let direct = stripped
            .lines()
            .filter(|s| !s.contains("1|- c") && !s.starts_with("bind /c"))
            .collect::<Vec<_>>()
            .join("\n");
        let out = evaluate(&direct, true);
        assert!(!out.candidates.is_empty());
        assert!(out
            .candidates
            .iter()
            .all(|c| c.direct.is_some() && c.legs.is_none() && c.outer_cut.is_none()));
        for sep in ["⋈", "RCD"] {
            let s = short
                .lines()
                .filter(|s| !s.contains(sep))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(evaluate(&s, true).candidates.is_empty());
        }
    }
    #[test]
    fn observers_cannot_select_a_branch() {
        let p = Program::compile(&PAIR.replace("0,6]", "0,5]")).unwrap();
        let (b, maps, mut read) = p.evaluate(true).unwrap();
        let before = b.initial.owners().to_vec();
        let quiet = b.initial.relational(&maps, false).unwrap();
        assert!(!read.words.is_empty());
        read.words.clear();
        assert_eq!(quiet, read);
        let mut traced = b.initial.timing(maps[0], true).unwrap();
        for c in &mut traced {
            c.evidence.clear();
        }
        assert_eq!(traced, b.initial.timing(maps[0], false).unwrap());
        assert_eq!(before, b.initial.owners());
    }
    #[test]
    fn representative_folds_keep_the_numerical_product_and_the_actual_carriers() {
        let p = Program::compile(PAIR).unwrap();
        let b = Bound::mount_with(&p.plan, Some(&p.mask)).unwrap();
        let map = p.interfaces(&b).unwrap()[0];
        let (numeric, with) = b.initial.representatives(map, true).unwrap();
        assert_eq!(numeric, b.initial.timing(map, true).unwrap());
        let (quiet, without) = b.initial.representatives(map, false).unwrap();
        assert_eq!(quiet, b.initial.timing(map, false).unwrap());
        assert_eq!(with.candidates, without.candidates);
        assert!(without.words.is_empty() && !with.words.is_empty());
        assert!(with.candidates.iter().any(|c| c.outer_cut.is_none()));
        assert!(with.candidates.iter().any(|c| c.outer_cut.is_some()));
        for c in with.candidates {
            let h = c.direct.unwrap();
            let legs = c.legs.unwrap();
            assert_eq!([Some(h.a), Some(h.b)], legs.map(|l| l.child));
            assert_eq!(h.bindings, legs.map(|l| l.source_binding));
        }
    }
    #[test]
    fn nested_input_has_distinct_lineage_and_real_turnstile() {
        let out = evaluate(NESTED, true);
        let top = out.candidates.last().unwrap();
        assert_eq!(top.source, [0, 1]);
        assert_eq!(top.cut, 9);
        assert_eq!(top.outer_cut, Some(15));
        for (n, leg) in top.legs.unwrap().iter().enumerate() {
            assert_eq!(
                leg.child.unwrap().cut,
                out.candidates[top.source[n]].outer_cut.unwrap()
            );
            assert!(leg.source_binding.parents != 0);
            assert_eq!(leg.emitted, top.cut + 1);
            assert!(leg.received > leg.emitted);
        }
        assert_eq!(
            top.legs.unwrap().map(|l| l.source_terms),
            [Some([2, 1, 2]), Some([2, 0, 2])]
        );
        // Change only the seed axis of one child, so it reaches a different
        // vertex on the first structural fold. It cannot activate the top.
        let blocked = evaluate(&NESTED.replace("initial b -1", "initial b -2"), true);
        assert_eq!(blocked.candidates.len(), 2);
        assert_eq!(blocked.candidates[0].outer_cut, None);
        assert_ne!(blocked.candidates[0].vertex, 0);
    }
    #[test]
    fn explicit_realization_and_limits() {
        for s in [
            PAIR.replace("E1 E2 E3 E4", "E1 E2 E3 E1"),
            PAIR.replace("E1 E2 E3 E4", "E1 E2 E3"),
            PAIR.replace("initial a +1", "initial a +4"),
            PAIR.replace("0,6]", "0,7]"),
            PAIR.replace("shell", "delay"),
            PAIR.replace("initial b -1", "initial b -1 lag 1"),
        ] {
            assert!(Program::compile(&s)
                .and_then(|p| p.evaluate(false).map(|_| ()))
                .is_err());
        }
    }
}
