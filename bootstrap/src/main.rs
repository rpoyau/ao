//! Single-threaded bootstrap driver. Phase-local objects never escape after
//! munmap. A failed check cannot open an output or a requested ledger.
mod arena;
mod engine;
mod front;
mod hash;
mod image;
mod kernel;
mod lower;
mod weave;
use arena::Ledger;
use lower::Program;
use std::{
    env, fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{self, Command},
};
#[derive(Clone, Copy, Debug)]
pub struct Error {
    stage: &'static str,
    gate: usize,
    line: usize,
    col: usize,
}
impl Error {
    pub fn new(stage: &'static str, gate: usize, line: usize, col: usize) -> Self {
        Self {
            stage,
            gate,
            line,
            col,
        }
    }
}
fn usage() -> Error {
    Error::new("parse", 203, 1, 1)
}
fn access(_: io::Error) -> Error {
    Error::new("lex", 202, 1, 1)
}
fn pipeline(path: &Path, l: &mut Ledger, lower: bool) -> Result<(Vec<String>, Program), Error> {
    let src = l.phase(|| {
        let raw = fs::read(path).map_err(access)?;
        let s = String::from_utf8(raw).map_err(|_| Error::new("lex", 201, 1, 1))?;
        if s.is_empty() {
            return Err(usage());
        }
        Ok(s)
    })?;
    let tokens = l.phase(|| front::lex(&src))?;
    let tree = l.phase(|| front::parse(&tokens))?;
    let (docs, hash) = l.phase(|| {
        front::check(&tokens, &tree)?;
        Ok((lower::docs(&tokens), lower::journal(&tokens)))
    })?;
    let p = if lower {
        l.phase(|| lower::lower(&tokens, &tree))?
    } else {
        Program {
            journal: hash,
            ..Program::default()
        }
    };
    Ok((docs, p))
}
fn evaluate(p: &Program, engine: &str) -> Result<Vec<u8>, Error> {
    let frame = if p.stream { &b"substrate"[..] } else { &[] };
    match engine {
        "algebra" => p.execute(0, frame),
        "markov" => p.execute(1, frame),
        "all" => {
            let a = p.execute(0, frame)?;
            let b = p.execute(1, frame)?;
            if a != b {
                return Err(Error::new("verify", 621, 1, 1));
            }
            Ok(a)
        }
        _ => Err(usage()),
    }
}
pub fn sample(path: &Path) -> Result<(Vec<String>, String, Vec<u8>), Error> {
    let (docs, p) = pipeline(path, &mut Ledger::default(), true)?;
    let data = evaluate(&p, "all")?;
    Ok((docs, p.journal, data))
}
fn save(path: &Path, data: &[u8], mode: u32) -> Result<(), Error> {
    let tmp = path.with_file_name(format!(
        ".ao-write-{}-{}",
        process::id(),
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(mode)
        .open(&tmp)
        .map_err(access)?;
    let res = f
        .write_all(data)
        .and_then(|_| f.set_permissions(fs::Permissions::from_mode(mode)))
        .and_then(|_| fs::rename(&tmp, path));
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res.map_err(access)
}
fn cli() -> Result<(), Error> {
    let mut args = env::args().skip(1);
    let command = args.next().ok_or_else(usage)?;
    let cmd = command.as_str();
    if cmd == "audit" {
        let stats = front::audit()?;
        let mut v = [0; 32];
        if kernel::project(8, 2, &[], &mut v) != 5 || v[..5] != [64, 64, 13, 608, 4] {
            return Err(Error::new("arena", 305, 1, 1));
        }
        print!(
            "{stats}cell_bytes={} aligned={} fields={} lane_vectors={} controls={}\n",
            v[0], v[1], v[2], v[3], v[4]
        );
        return Ok(());
    }
    if cmd == "--help" || cmd == "help" {
        println!("ao check|verify|build|run|weave <file.ao>\n  check/build --compiler-receipt PATH\n  verify --engine algebra|markov|all\n  build -o ELF\n  weave --format jitui|typst|jitcli|all --out DIR\n  ao audit");
        return Ok(());
    }
    let mut input = None;
    let mut output = None;
    let mut receipt = None;
    let mut engine = String::from("all");
    let mut format = String::from("all");
    while let Some(x) = args.next() {
        let mut next = || args.next().ok_or_else(usage);
        match x.as_str() {
            "--compiler-receipt" if matches!(cmd, "check" | "build") => {
                receipt = Some(PathBuf::from(next()?))
            }
            "-o" if cmd == "build" => output = Some(PathBuf::from(next()?)),
            "--out" if cmd == "weave" => output = Some(PathBuf::from(next()?)),
            "--engine" if cmd == "verify" => engine = next()?,
            "--format" if cmd == "weave" => format = next()?,
            _ if !x.starts_with('-') && input.is_none() => input = Some(PathBuf::from(x)),
            _ => return Err(usage()),
        }
    }
    let src = input.ok_or_else(usage)?;
    if output.as_ref() == Some(&src)
        || receipt.as_ref() == Some(&src)
        || output.is_some() && output == receipt
    {
        return Err(usage());
    }
    let mut l = Ledger::default();
    let (_, p) = pipeline(&src, &mut l, !matches!(cmd, "check" | "weave"))?;
    match cmd {
        "check" => (),
        "verify" => {
            let v = evaluate(&p, &engine)?;
            io::stdout().write_all(&v).map_err(access)?
        }
        "weave" => weave::weave(&src, &output.ok_or_else(usage)?, &format)?,
        "build" | "run" => {
            let expected = evaluate(&p, "all")?;
            let exe = l.phase(|| {
                let actual = p.execute(2, if p.stream { b"substrate" } else { b"" })?;
                if actual != expected {
                    return Err(Error::new("verify", 621, 1, 1));
                }
                Ok(image::emit(&p))
            })?;
            if cmd == "run" {
                let dir = env::temp_dir().join(format!("ao-run-{}", process::id()));
                fs::create_dir(&dir).map_err(access)?;
                let path = dir.join("program");
                let status = save(&path, &exe, 0o700)
                    .and_then(|_| Command::new(&path).status().map_err(access));
                let _ = fs::remove_file(path);
                let _ = fs::remove_dir(dir);
                if !status?.success() {
                    return Err(Error::new("verify", 621, 1, 1));
                }
            } else {
                save(&output.ok_or_else(usage)?, &exe, 0o755)?
            }
        }
        _ => return Err(usage()),
    }
    if let Some(file) = receipt {
        save(&file, l.serialize().as_bytes(), 0o600)?
    }
    Ok(())
}
fn main() {
    if let Err(e) = cli() {
        eprintln!(
            "GATE_FAIL stage={} gate={} file_id=1 line={} col={}",
            e.stage, e.gate, e.line, e.col
        );
        process::exit(1)
    }
}
