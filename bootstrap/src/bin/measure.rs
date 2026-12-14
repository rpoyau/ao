//! Linux x86-64 receipt checks, intentionally independent of compiler code.
//! Compile with rustc --edition=2021. Run waits for exactly one child.
use std::env;
use std::fmt::Write;
use std::fs;
use std::io;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus};

#[repr(C)]
#[derive(Default)]
struct Usage {
    timeval: [i64; 4],
    maxrss: i64,
    remaining: [i64; 13],
}
unsafe extern "C" {
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut Usage) -> i32;
}

fn run(path: &str, command: &[String]) -> Result<(), String> {
    if fs::symlink_metadata(path).is_ok() {
        return Err(format!("refuse existing measurement path {path}"));
    }
    let child = Command::new(&command[0])
        .args(&command[1..])
        .spawn()
        .map_err(|e| e.to_string())?;
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = Usage::default();
    loop {
        // SAFETY: live output buffers of the Linux x86-64 ABI sizes. No other
        // thread waits for this specific child and no signal handler reaps it.
        let got = unsafe { wait4(pid, &mut status, 0, &mut usage) };
        if got == pid {
            break;
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(format!("wait4 pid={pid} {error}"));
        }
    }
    let status = ExitStatus::from_raw(status);
    if !status.success() {
        return Err(format!("pid={pid} {status}"));
    }
    let kib = usage.maxrss;
    if !(1..=284_000).contains(&kib) {
        return Err(format!("pid={pid} ru_maxrss_KiB={kib} allowed=1..284000"));
    }
    fs::write(path, format!("{kib}\n")).map_err(|e| e.to_string())
}

#[derive(Debug)]
struct Slab {
    name: String,
    seq: usize,
    cap: u64,
    high: u64,
    addr: u64,
}

fn read_ledger(data: &str, legacy: bool) -> Result<Vec<Slab>, String> {
    let (format, header, fourth) = if legacy {
        (
            "D3ARENA 1",
            "pass producer consumer seq words cap peak reclaimed",
            "policy",
        )
    } else {
        ("AO1ARENA 1", "pass seq cap high freed addr", "check")
    };
    let mut rows = data.split_terminator('\n');
    if !data.ends_with('\n') || rows.next() != Some(format) || rows.next() != Some(header) {
        return Err("expected two exact ledger headers and LF-terminated records".into());
    }
    let mut slabs = Vec::new();
    for (index, name) in ["ingress", "lexer", "parser", fourth, "lower", "elf"]
        .iter()
        .enumerate()
    {
        let seq = index + 1;
        let row = rows.next().ok_or_else(|| format!("missing pass {seq}"))?;
        let parts: Vec<_> = row.split(' ').collect();
        let bad = || format!("pass {seq} expected {name}, got {row:?}");
        if Some(name) != parts.first() || parts.len() != header.split(' ').count() {
            return Err(bad());
        }
        let field = |i: usize| -> Result<u64, String> {
            let token = parts[i];
            if !token.bytes().all(|c| c.is_ascii_digit()) || token.starts_with('0') {
                return Err(format!("{} invalid field {}", bad(), i + 1));
            }
            token
                .parse()
                .map_err(|_| format!("{} invalid field {}", bad(), i + 1))
        };
        let (id, cap, high, freed, addr) = if legacy {
            if field(1)? != seq as u64 || field(2)? != (seq + 1) as u64 || field(4)? == 0 {
                return Err(bad());
            }
            (field(3)?, field(5)?, field(6)?, field(7)?, 0)
        } else {
            (field(1)?, field(2)?, field(3)?, field(4)?, field(5)?)
        };
        if id != seq as u64
            || high == 0
            || high != freed
            || high > cap
            || cap % 4096 != 0
            || (legacy && cap != 1 << 30)
            || (!legacy && (addr == 0 || addr % 4096 != 0))
        {
            return Err(bad());
        }
        slabs.push(Slab {
            name: name.to_string(),
            seq,
            cap,
            high,
            addr,
        });
    }
    if let Some(extra) = rows.next() {
        return Err(format!("extra ledger row {extra:?}"));
    }
    Ok(slabs)
}

// Linux strace -e trace=mmap,munmap. Match the slab addresses and lengths
// in syscall order. Ordinary loader mappings use different lengths.
fn trace(slabs: &[Slab], data: &str) -> Result<(), String> {
    let mut events = Vec::new();
    for line in data.lines() {
        if !line.starts_with("mmap(") && !line.starts_with("munmap(") {
            continue;
        }
        let (call, result) = line
            .split_once(" = ")
            .ok_or_else(|| format!("bad trace line {line}"))?;
        let (addr, len) = call.split_once(", ").ok_or_else(|| line.to_string())?;
        let cap: u64 = len
            .split([',', ')'])
            .next()
            .unwrap()
            .parse()
            .map_err(|_| line.to_string())?;
        if !slabs.iter().any(|slab| slab.cap == cap) {
            continue;
        }
        if addr == "mmap(NULL" && call.contains("MAP_ANONYMOUS") {
            let value = u64::from_str_radix(result.trim_start_matches("0x"), 16)
                .map_err(|_| line.to_string())?;
            events.push((true, value, cap));
        } else if addr.starts_with("munmap(0x") && result == "0" {
            let value = u64::from_str_radix(&addr[9..], 16).map_err(|_| line.to_string())?;
            events.push((false, value, cap));
        } else {
            return Err(format!("unexpected mapping {line}"));
        }
    }
    if events.len() != 2 * slabs.len() {
        return Err(format!("expected 12 arena events, saw {}", events.len()));
    }
    for (slab, pair) in slabs.iter().zip(events.chunks_exact(2)) {
        if pair[0] != (true, slab.addr, slab.cap) || pair[1] != (false, slab.addr, slab.cap) {
            return Err(format!("trace mismatch {slab:?} against {pair:?}"));
        }
    }
    Ok(())
}

fn file(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{path} {e}"))
}

fn execute() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [action, path, child @ ..] if action == "run" && !child.is_empty() => run(path, child),
        [action, path, traces @ ..]
            if (action == "ledger" && traces.len() <= 1)
                || (action == "legacy" && traces.is_empty()) =>
        {
            let slabs = read_ledger(&file(path)?, action == "legacy")?;
            if let Some(input) = traces.first() {
                trace(&slabs, &file(input)?)?;
            }
            let mut out = String::new();
            for Slab {
                name,
                seq,
                cap,
                high,
                ..
            } in slabs
            {
                writeln!(out, "{name} {seq} {cap} {high} {high}").unwrap();
            }
            print!("{out}");
            Ok(())
        }
        _ => {
            Err("expected run PEAK PROGRAM [ARGS...] or ledger FILE [TRACE] or legacy FILE".into())
        }
    }
}

fn main() {
    if let Err(reason) = execute() {
        eprintln!("MEASURE_FAIL {reason}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guard_rows_and_trace() {
        let header = "AO1ARENA 1\npass seq cap high freed addr\n";
        let mut ledger = header.to_string();
        let mut events = String::new();
        for (i, name) in ["ingress", "lexer", "parser", "check", "lower", "elf"]
            .iter()
            .enumerate()
        {
            writeln!(ledger, "{name} {} 8192 120 120 4096", i + 1).unwrap();
            events.push_str("mmap(NULL, 8192, PROT_READ|PROT_WRITE, MAP_ANONYMOUS, -1, 0) = 0x1000\nmunmap(0x1000, 8192)     = 0\n");
        }
        let slabs = read_ledger(&ledger, false).unwrap();
        trace(&slabs, &events).unwrap();
        assert!(trace(&slabs, &events.replacen("0x1000", "0x2000", 1)).is_err());
        assert!(trace(&slabs, &events.replacen(" = 0\n", " = -1\n", 1)).is_err());
        for broken in [
            ledger.replace("ingress", "lexer"),
            ledger.replace("parser 3", "parser 2"),
            ledger.replace("ingress 1 8192 120 120 4096", ""),
            ledger.replace("120 120", "120"),
            ledger.replace("120 120", "120 120 120"),
            ledger.replace("120 120", "x 120"),
            ledger.replace("120 120", "121 120"),
            ledger.replace("120 120", "8193 8193"),
            ledger.replace("120 120", "0 0"),
            ledger.replace("4096", "4097"),
            ledger.trim_end().to_string(),
            ledger + "\n",
        ] {
            assert!(read_ledger(&broken, false).is_err(), "accepted {broken}");
        }
    }
}
