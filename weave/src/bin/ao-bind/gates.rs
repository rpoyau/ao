//! Passive finite read of a prepared ring and its two named apertures.
//! The command has no path, lag, response, comparator or detector input.
use ao_tiny::wiring;
use aod_observe::slit::{self, Aperture, Bin};

fn read(src: &str) -> Result<Vec<Bin>, String> {
    Ok(measure(src)?.0)
}

pub(super) fn measure(src: &str) -> Result<(Vec<Bin>, [i64; 6]), String> {
    let mut lines = src.trim_end().lines().rev();
    let last = lines.next().ok_or("missing screen")?;
    let fields: Vec<_> = last.split_whitespace().collect();
    let ["screen", scope, bins] = fields.as_slice() else {
        return Err("expected screen NAME [low,high]".into());
    };
    let (lo, hi) = bins
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .and_then(|s| s.split_once(','))
        .ok_or("invalid screen bounds")?;
    let number = |s: &str| s.parse::<i32>().map_err(|_| "expected signed integer");
    let bins = [number(lo)?, number(hi)?];
    let b = lines.next().ok_or("missing second aperture")?;
    let a = lines.next().ok_or("missing first aperture")?;
    let mut plan_src: Vec<_> = lines.collect();
    plan_src.reverse();
    let plan = wiring::compile(&plan_src.join("\n"))?;
    let gate = |line: &str| -> Result<Aperture, String> {
        let fields: Vec<_> = line.split_whitespace().collect();
        let ["aperture", path, "at", offset, state] = fields.as_slice() else {
            return Err("expected aperture /PORT at OFFSET open|closed".into());
        };
        let owner = plan
            .resolve(path)
            .filter(|e| e.port == "current")
            .ok_or("aperture needs a current endpoint")?
            .owner;
        let open = match *state {
            "open" => true,
            "closed" => false,
            _ => return Err("expected open or closed".into()),
        };
        Ok(Aperture {
            owner,
            offset: number(offset)?,
            open,
        })
    };
    let (_, lo, hi) = plan.windows.get(*scope).ok_or("unbound gate scope")?;
    let ports = [gate(a)?, gate(b)?];
    let geometry = [
        *lo,
        *hi,
        i64::from(ports[0].offset),
        i64::from(ports[1].offset),
        i64::from(bins[0]),
        i64::from(bins[1]),
    ];
    Ok((slit::declared(&plan, scope, bins, ports)?, geometry))
}

pub fn run(src: &str) -> Result<(), String> {
    let bins = read(src)?;
    println!("bin,single,independent,cross,coupled");
    for bin in bins {
        println!(
            "{},{},{},{},{}",
            bin.bin, bin.single, bin.baseline, bin.cross, bin.coupled
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const SRC: &str = include_str!("../../../manual1/gates/ring.ao");
    #[test]
    fn declared_geometry_and_ordered_link_control_cross_pairs() {
        let original = read(SRC).unwrap();
        assert_eq!(original, slit::bins());
        assert_eq!(
            original,
            read(&SRC.replace("ga", "west").replace("gb", "east")).unwrap()
        );
        assert_ne!(original, read(&SRC.replace("at -2", "at -1")).unwrap());
        assert_eq!(
            original[1..5],
            read(&SRC.replace("[-5,5]", "[-4,-1]")).unwrap()
        );
        for s in ["⋈", "RCD"] {
            let removed = SRC
                .lines()
                .filter(|line| !line.contains(s))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(read(&removed)
                .unwrap()
                .iter()
                .all(|b| b.cross == 0 && b.baseline == b.coupled));
        }
    }
    #[test]
    fn gate_binding_refusals() {
        for bad in [
            SRC.replace("at -2", "at 2"),
            SRC.replace("aperture /aperture/left", "aperture /aperture/right"),
            SRC.replace("[-5,5]", "[4,3]"),
            SRC.replace("(0,6]", "(0,4]"),
            SRC.replace("⋈_B /aperture/right", "⋈_B /aperture/right [1,6]"),
            SRC.replace("1:2:6", "1:2:24").replace("(0,6]", "(0,24]"),
            SRC.replace("screen B", "comparator 0\nscreen B"),
            SRC.replace("screen B", "lag 1\nscreen B"),
        ] {
            assert!(read(&bad).is_err(), "{bad}");
        }
    }
}
