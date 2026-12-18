#![forbid(unsafe_code)]
//! The reference reader and the owner experiment have separate entry points.
mod book;
mod canonical;
mod delivery;
mod frontier;
mod gates;
mod inventory;
mod live;
mod lower;
mod mirror;
mod peel;
mod samples;
mod scene;
mod jitui;
mod reading;
mod retention;
#[cfg(test)]
mod tests;
mod weighted;
mod manuscript;
use ao_tiny::wiring;
use frontier::Policy;
use lower::Bound;

fn run(args: &[String]) -> Result<(), String> {
    if args.first().is_some_and(|s| s == "derive") {
        let [_,plan]=args else{return Err("usage: ao derive PLAN".into())};
        let source=jitui::source(plan,524288)?;
        print!("{}",reading::derive::standalone(&source)?);
        return Ok(())
    }
    if args.first().is_some_and(|s| s == "book") {
        return book::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "delivery") {
        return delivery::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "jitui") && args.len() > 2 {
        return jitui::run(&args[1..]);
    }
    if matches!(args.first().map(String::as_str), Some("respool" | "unspool" | "motifs")) {
        return retention::run(args);
    }
    let usage = "ao-bind book PAPER NEW_DIRECTORY or ao-bind read PAPER PLAN or ao-bind (run|prefixes|local-returns|jitui|jitcli|weights|gates|live|events|lifts|timing|witness|plan|mount|peel|local|flips|inventory|rings|channels|reference|support|probe|delivery|mirror|mirror-pair) FILE [arguments]";
    let [op, file, rest @ ..] = args else {
        return Err(usage.into());
    };
    let source = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    if let ("read", [plan]) = (op.as_str(), rest) {
        let result = reading::run(&source, &std::fs::read_to_string(plan).map_err(|e| e.to_string())?)?;
        print!("{result}");
        return Ok(());
    }
    if op == "local-returns" && rest.is_empty() {
        return manuscript::local_returns(&ao_tiny::distinction::tangle(&source)?);
    }
    if op == "prefixes" && rest.is_empty() {
        return scene::run(&ao_tiny::distinction::tangle(&source)?, true);
    }
    if op == "weights" && rest.is_empty() {
        return weighted::run(&source);
    }
    if op == "gates" && rest.is_empty() {
        return gates::run(&source);
    }
    if matches!(op.as_str(), "run" | "jitui" | "jitcli") && rest.is_empty() {
        let code = ao_tiny::distinction::tangle(&source)?;
        if op != "run" || code.lines().any(|s| s.split_whitespace().any(|t| t == "distinction")) {
            return manuscript::run(&code, op != "run");
        }
        return scene::run(&code, false);
    }
    if op == "lifts" && rest.is_empty() {
        return live::lifts(&source);
    }
    if matches!(op.as_str(), "timing" | "witness") && rest.is_empty() {
        return live::timing(&source, op == "witness");
    }
    if matches!(op.as_str(), "live" | "events") && rest.is_empty() {
        return live::run(&source, op == "events");
    }
    let p = wiring::compile(&source)?;
    match op.as_str() {
        "mirror" if rest.len() == 2 => {
            mirror::local(&p, &rest[0], rest[1].parse().map_err(|_| "depth")?)?
        }
        "mirror-pair" if rest.len() == 2 => mirror::pair(
            &p,
            rest[0].parse().map_err(|_| "depth")?,
            rest[1].parse().map_err(|_| "cost")?,
        )?,
        "peel" if rest.len() == 3 => {
            let b = Bound::mount(&p)?;
            b.peel(
                b.site(&rest[0])?,
                rest[1].parse().map_err(|_| "ordinal")?,
                rest[2].parse().map_err(|_| "depth")?,
            )?
        }
        "local" | "flips" if rest.len() == 2 => {
            let b = Bound::mount(&p)?;
            peel::census(
                &b.initial,
                b.site(&rest[0])?,
                rest[1].parse().map_err(|_| "depth")?,
                op == "flips",
            )?
        }
        "plan" if rest.is_empty() => canonical::print(&p)?,
        "inventory" if rest.is_empty() => Bound::mount(&p)?.inventory()?,
        "rings" | "channels" if rest.len() == 1 => {
            Bound::mount(&p)?.internal(rest[0].parse().map_err(|_| "rounds")?, op == "channels")?
        }
        "mount" if rest.is_empty() => Bound::mount(&p)?.report(),
        "reference" if rest.len() == 2 => {
            let open = match rest[1].as_str() {
                "both" => [true, true],
                "left" => [true, false],
                "right" => [false, true],
                "closed" => [false, false],
                _ => return Err("expected both, left, right or closed".into()),
            };
            let rows = aod_observe::slit::wired(&p, &rest[0], open)?;
            println!("bin,single,independent,cross,coupled");
            for r in rows {
                println!(
                    "{},{},{},{},{}",
                    r.bin, r.single, r.baseline, r.cross, r.coupled
                )
            }
        }
        "support" | "probe" => {
            let b = Bound::mount(&p)?;
            let [target, limit, params @ ..] = rest else {
                return Err("expected /owner/current or seeds, then depth".into());
            };
            let site = if target == "seeds" {
                None
            } else {
                Some(b.site(target)?)
            };
            let policy = match (op.as_str(), params) {
                ("support", []) => Policy::Unbound,
                ("probe", [cost]) => Policy::ExclusiveE2 {
                    cost: cost.parse().map_err(|_| "expected closure cost")?,
                },
                _ => {
                    return Err("probe requires a closure cost, support does not accept one".into())
                }
            };
            let depth = limit.parse().map_err(|_| "invalid depth")?;
            let mut evidence = samples::Samples::default();
            let results = b.explore(site, depth, policy, false, |id, links, f| {
                evidence.read(&p, site, id, links, f)
            })?;
            println!("conditional policy={policy:?} depth={depth} target={target}");
            results.print();
            print!("{}", evidence.text);
        }
        _ => return Err(usage.into()),
    }
    Ok(())
}
fn main() -> Result<(), String> {
    run(&std::env::args().skip(1).collect::<Vec<_>>())
}
