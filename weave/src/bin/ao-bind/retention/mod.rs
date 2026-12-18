//! A host sensor and a passive receiver over the existing live fabric.
//! The only information sent into a freshly mounted motif is four edges.
mod fabric;
pub(crate) mod frames;
mod store;
#[cfg(test)]
mod tests;

use super::reading::retained;
use afc_core::CarrierAtom as Atom;
use ao_runtime::unspool_bytes_to_adapter_frames;
use fabric::Channel;
use std::{
    fs,
    io::{self, Read, Write},
    time::Instant,
};
use store::{class, Cell, Parts, Snapshot};

type Result<T> = std::result::Result<T, String>;
const MAX_BYTES: usize = 65536;
const USAGE: &str = "ao motifs RECEIVER | respool RECEIVER OWNER:SCOPE NEW_STATE [PAPER PLAN] | unspool STATE OWNER:SCOPE [read|inspect|frames|plan|events|studies|expressions]";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Boundary {
    owner: u32,
    scope: u32,
}
fn boundary(s: &str) -> Result<Boundary> {
    let (a, b) = s.split_once(':').ok_or("expected OWNER:SCOPE")?;
    let parse = |x: &str| {
        x.parse::<u32>()
            .ok()
            .filter(|&n| n > 0 && n.to_string() == x)
            .ok_or("expected a positive decimal identifier")
    };
    Ok(Boundary {
        owner: parse(a)?,
        scope: parse(b)?,
    })
}

type Edges = [bool; 4];
fn inputs(mask: u8) -> Edges {
    std::array::from_fn(|i| mask & (1 << i) != 0)
}

fn census(source: &str) -> Result<()> {
    let mut ch = Channel::compile(source)?;
    println!("input\tproducts\thits\topen\talternatives\tfirst\tlast\tmates\tstatus\tnested_open\tunbalanced\tmate1\tmate2\tmate3");
    for mask in 0..16 {
        let edges = inputs(mask);
        let label: String = edges.iter().map(|&e| if e { '+' } else { '-' }).collect();
        println!("{label}\t{}", ch.census(edges)?);
    }
    Ok(())
}

// Calibrate without any message. Both polarities must yield the same pairing.
// This table lives on the sending side only and contains no return receipts.
fn calibrate(ch: &mut Channel) -> Result<[[Edges; 2]; 3]> {
    let mut table = [[[false; 4]; 2]; 3];
    let mut seen = [[false; 2]; 3];
    for mask in (0u8..16).filter(|v| v.count_ones() == 2) {
        let signs = inputs(mask);
        let i = class(ch.transmit(signs)?.mates)?;
        let j = usize::from(signs[0]);
        if std::mem::replace(&mut seen[i][j], true) {
            return Err("indistinguishable inputs".into());
        }
        table[i][j] = signs;
    }
    if table.iter().any(|[a, b]| a.map(|v| !v) != *b) {
        return Err("chirality changed the pairing".into());
    }
    Ok(table)
}

#[derive(Default)]
struct Totals {
    trits: usize,
    products: u64,
    hits: u64,
    open: u64,
    returns: u64,
    first: i64,
    last: i64,
}
impl Totals {
    fn add(&mut self, p: &fabric::Proof) {
        if self.trits == 0 {
            self.first = p.first;
        }
        self.first = self.first.min(p.first);
        self.last = self.last.max(p.last);
        self.trits += 1;
        self.hits += p.hits as u64;
        self.open += p.open as u64;
        self.products += p.products as u64;
        self.returns += p.alternatives as u64;
    }
}

fn send(
    source: &str,
    bound: Boundary,
    parts: &Parts,
    invert: bool,
    mut progress: impl FnMut(&str, usize, usize),
) -> Result<(Vec<u8>, Totals)> {
    let mut snapshot = Snapshot::new(bound, parts)?;
    let mut channel = Channel::compile(source)?;
    let code = calibrate(&mut channel)?;
    let mut totals = Totals::default();
    for (name, bytes) in parts {
        let mut done = 0;
        for group in bytes.chunks(store::PAGE) {
            let mut page = Vec::with_capacity(group.len());
            for frame in unspool_bytes_to_adapter_frames(group) {
                let mut cell = Cell::default();
                for (&atom, slot) in frame.raw_carrier.as_slice()[1..7].iter().zip(&mut cell) {
                    let digit = match atom {
                        Atom::DWELL => 0,
                        Atom::POS => 1,
                        Atom::NEG => 2,
                        Atom::HINGE => return Err("separator in data".into()),
                    };
                    let polarity = (totals.trits & 1) ^ usize::from(invert);
                    let proof = channel.transmit(code[digit][polarity])?;
                    // No reuse of the calibration result. Only the new
                    // receiver's links reach the retained carrier.
                    *slot = proof.mates;
                    totals.add(&proof);
                }
                page.push(cell);
            }
            snapshot.append(&page)?;
            done += group.len();
            progress(name, done, bytes.len());
        }
    }
    Ok((snapshot.finish()?, totals))
}

fn expose(input: &[u8], bound: Boundary, view: &str) -> Result<Vec<u8>> {
    let recovered = store::recover(input, bound, view == "inspect")?;
    let parts = recovered.parts;
    let receipt = if parts.len() > 1 {
        Some(retained::recompute(&parts)?)
    } else {
        None
    };
    if view == "inspect" {
        return Ok(recovered.inspection.into_bytes());
    }
    if view == "read" {
        return Ok(match receipt {
            Some(s) => s.into_bytes(),
            None => parts.into_iter().next().unwrap().1,
        });
    }
    if view == "frames" {
        return Ok(frames::render(
            &receipt.ok_or("frames require a section")?,
            bound.owner,
            bound.scope,
            recovered.revision,
        )?
        .into_bytes());
    }
    parts
        .into_iter()
        .find(|p| p.0 == view)
        .map(|p| p.1)
        .ok_or_else(|| "unknown field in this scope".into())
}
fn error(e: io::Error) -> String {
    e.to_string()
}
fn limited(r: impl Read, max: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    r.take(max as u64 + 1)
        .read_to_end(&mut data)
        .map_err(error)?;
    if data.len() > max {
        return Err("input exceeds receiver capacity".into());
    }
    Ok(data)
}

pub(crate) fn charted(
    input: &[u8],
    id: &str,
    view: &str,
) -> Result<(String, String, u32, u32, u64)> {
    let bound = boundary(id)?;
    let state = store::recover(input, bound, false)?;
    let (receipt, layer) = retained::restore(&state.parts, Some(view))?;
    Ok((receipt, layer, bound.owner, bound.scope, state.revision))
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let read = |p: &String| fs::read_to_string(p).map_err(error);
    match args {
        [op, path] if op == "motifs" => census(&read(path)?),
        [op, path, id, dest, rest @ ..] if op == "respool" => {
            let bound = boundary(id)?;
            let source = read(path)?;
            if fs::symlink_metadata(dest).is_ok() {
                return Err("state already exists".into());
            }
            let parts = match rest {
                [] => vec![("text".into(), limited(io::stdin().lock(), MAX_BYTES)?)],
                [paper, plan] => retained::capture(&read(paper)?, &read(plan)?)?,
                _ => return Err(USAGE.into()),
            };
            let start = Instant::now();
            let (data, t) = send(&source, bound, &parts, false, |name, n, size| {
                eprintln!("page\t{id}\t{name}\t{n}\t{size}");
            })?;
            let mut out = fs::File::create_new(dest).map_err(error)?;
            out.write_all(&data)
                .and_then(|()| out.sync_all())
                .map_err(error)?;
            eprintln!("saved\t{id}\tcells={}\tevicted={}\ttrits={}\tproducts={}\thits={}\topen={}\touter={}\tfirst={}\tlast={}\tbytes={}\tus={}",
                t.trits/6,t.trits/6,t.trits,t.products,t.hits,t.open,t.returns,t.first,t.last,data.len(),start.elapsed().as_micros());
            Ok(())
        }
        [op, path, id, rest @ ..] if op == "unspool" && rest.len() <= 1 => {
            let bound = boundary(id)?;
            let input = limited(fs::File::open(path).map_err(error)?, store::LIMIT)?;
            let result = expose(
                &input,
                bound,
                rest.first().map(String::as_str).unwrap_or("read"),
            )?;
            io::stdout().lock().write_all(&result).map_err(error)
        }
        _ => Err(USAGE.into()),
    }
}
