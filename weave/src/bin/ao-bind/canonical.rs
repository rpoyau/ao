//! Static compiler comparison only. Use topology root IDs in both frontends.
//! No names, comparison records or readouts flow into a native cut.
use ao_tiny::wiring::Plan;

pub fn print(p: &Plan) -> Result<(), String> {
    let table = ao_tiny::inventory::lower(&p.topology)?;
    let root = |owner: usize| p.topology.declarations[owner].2;
    for (address, name, id) in &p.topology.declarations {
        println!("owner {address} {name} {id}");
    }
    for (id, e) in table.iter().enumerate() {
        let terms = e
            .counts
            .map(|[a, b, c]| format!("{a}/{b}/{c}"))
            .unwrap_or_else(|| "?".to_owned());
        let children = e
            .inputs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("/");
        let args = if children.is_empty() { "-" } else { &children };
        println!("inventory {id} {} {terms} {args}", e.extent);
    }
    for (source, target) in &p.bindings {
        let ep = p
            .resolve(target)
            .expect("compiled bind has a captured endpoint");
        println!("bind {source} {target} {} {}", root(ep.owner), ep.port);
    }
    for &(owner, contrast) in &p.seeds {
        println!("seed {} {contrast}", root(owner));
    }
    for (scope, (address, u, v)) in &p.windows {
        println!("window {scope} {address} {u} {v}");
    }
    for (tag, pairs) in [("contact", &p.contacts), ("rcd", &p.relations)] {
        for pair in pairs {
            println!(
                "{tag} {} {} {} {} {}",
                pair.scope,
                root(pair.from),
                root(pair.to),
                pair.u,
                pair.v
            );
        }
    }
    for route in &p.routes {
        println!(
            "route {} {} {} {} {} {}",
            route.scope,
            root(route.from),
            root(route.to),
            route.kind,
            route.support,
            route.axis
        );
    }
    Ok(())
}
