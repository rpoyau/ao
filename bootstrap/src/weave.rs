//! A surface reads immutable rows. Its declared stride selects the binding,
//! and projection slots select cells. Back ends only receive plain data.
use crate::{
    front::{self, Node, Token},
    hash, kernel, Error,
};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Rows = Vec<Vec<String>>;
type Result<T> = std::result::Result<T, Error>;
fn passive() -> Error {
    Error::new("verify", 304, 1, 1)
}
fn inaccessible() -> Error {
    Error::new("lex", 202, 1, 1)
}
enum Block {
    Heading(String, String),
    Text(String),
    Table(String, String, Vec<String>, Rows),
    Receipt(String),
}
struct Book {
    title: String,
    blocks: Vec<Block>,
}

fn fields() -> Result<Rows> {
    let lines = include_str!("../../spec/ir/soliton-cell.layout")
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>();
    let mut pos = 0u8;
    let mut data = Rows::new();
    for line in lines.windows(3) {
        if let Some((a, b)) = line[0]
            .strip_prefix("0x")
            .and_then(|s| s.split_once(" - 0x"))
        {
            let hex = |s| u8::from_str_radix(s, 16).map_err(|_| passive());
            if hex(a)? != pos || hex(b)? < pos {
                return Err(passive());
            }
            pos = hex(b)?.checked_add(1).ok_or_else(passive)?;
            data.push(line.iter().map(|v| v.to_string()).collect());
        }
    }
    if data.len() != 13 || pos != 64 {
        return Err(passive());
    }
    Ok(data)
}

fn grammar() -> Rows {
    const RULES: [&str; 8] = [
        "module",
        "substrate_decl",
        "window",
        "effect_op",
        "predicate",
        "expr",
        "add_expr",
        "prefix_op",
    ];
    include_str!("../../spec/grammar/ao.ebnf")
        .lines()
        .filter_map(|line| {
            let (rule, body) = line.split_once('=')?;
            RULES
                .contains(&rule.trim())
                .then(|| vec![rule.trim().into(), body.trim().into()])
        })
        .collect()
}

fn point(i: i64) -> Result<[i64; 15]> {
    let mut row = [0; 15];
    for mode in 0..=2 {
        let mut vals = [0; 15];
        if kernel::project(7, mode, &[i], &mut vals) != 15 || (mode != 0 && row != vals) {
            return Err(Error::new("verify", 621, 1, 1));
        }
        row = vals;
    }
    Ok(row)
}

fn splits() -> Result<Rows> {
    let mut counts = std::collections::BTreeMap::new();
    for i in 0..40 {
        let r = point(i)?;
        let entry = counts.entry((r[4], r[9], r[10])).or_insert((0, 0));
        entry.0 += usize::from(r[6] == 5);
        entry.1 += 1;
    }
    Ok(counts
        .into_iter()
        .map(|((width, over, due), (clipped, n))| {
            vec![
                width.to_string(),
                format!("{clipped} / {n}"),
                over.to_string(),
                due.to_string(),
            ]
        })
        .collect())
}

fn regimes() -> Result<Rows> {
    let names = [
        "Coasting",
        "Open / uncertified",
        "Standing Duad",
        "Propagating",
        "Clipped",
    ];
    let mut rows = vec![vec![]; names.len()];
    for i in 40..56 {
        let row = point(i)?;
        if !(1..=5).contains(&row[6]) {
            return Err(passive());
        }
        let j = row[6] as usize - 1;
        if rows[j].is_empty() {
            let status = if row[13] != 0 { "Shedded" } else { "Kept" };
            let link = if row[14] != 0 { "Coupled" } else { "Free" };
            rows[j] = vec![
                names[j].into(),
                row[..6]
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" "),
                format!("{}/{}", row[11], row[12]),
                format!("{status} + {link}"),
            ];
        }
    }
    if rows.iter().any(Vec::is_empty) {
        return Err(passive());
    }
    Ok(rows)
}

#[derive(Default)]
struct Sources {
    compiler: Rows,
    runtime: Rows,
    observations: Rows,
    receipt: Vec<u8>,
}
impl Sources {
    fn sample(root: &Path) -> Result<Self> {
        let mut s = Self::default();
        for dir in ["compiler", "runtime", "tests/corpus/pos"] {
            let mut files = Vec::new();
            for entry in fs::read_dir(root.join(dir)).map_err(crate::access)? {
                let entry = entry.map_err(crate::access)?;
                let path = entry.path();
                if path.extension().is_some_and(|v| v == "ao")
                    && entry.file_type().map_err(crate::access)?.is_file()
                {
                    files.push(path);
                }
            }
            files.sort();
            if files.is_empty() {
                return Err(inaccessible());
            }
            for path in files {
                let name = path
                    .file_name()
                    .and_then(|x| x.to_str())
                    .ok_or_else(inaccessible)?;
                let (notes, digest, output) = crate::sample(&path)?;
                for bytes in [
                    format!("{dir}/{name}").as_bytes(),
                    digest.as_bytes(),
                    output.as_slice(),
                ] {
                    s.receipt
                        .extend_from_slice(&(bytes.len() as u64).to_le_bytes());
                    s.receipt.extend_from_slice(bytes);
                }
                if dir != "tests/corpus/pos" {
                    let dst = if dir == "compiler" {
                        &mut s.compiler
                    } else {
                        &mut s.runtime
                    };
                    if notes.is_empty() {
                        dst.push(vec![name.into(), String::new()]);
                    }
                    for note in notes {
                        dst.push(vec![name.into(), note]);
                    }
                }
                for line in std::str::from_utf8(&output).map_err(|_| passive())?.lines() {
                    s.observations.push(vec![name.into(), line.into()]);
                }
            }
        }
        Ok(s)
    }
}

fn unquote(s: &str) -> String {
    let mut chars = s.trim_start_matches('"').trim_end_matches('"').chars();
    let mut v = String::new();
    while let Some(c) = chars.next() {
        v.push(if c == '\\' {
            match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some(c) => c,
                None => '\\',
            }
        } else {
            c
        });
    }
    v
}
fn strings(t: &[Token]) -> Vec<String> {
    t.iter()
        .filter(|x| x.text.starts_with('"'))
        .map(|x| unquote(&x.text))
        .collect()
}

struct Reader<'a> {
    root: PathBuf,
    tokens: &'a [Token],
    sources: Option<Sources>,
    book: Book,
}
impl Reader<'_> {
    fn data(&mut self) -> Result<&Sources> {
        if self.sources.is_none() {
            self.sources = Some(Sources::sample(&self.root)?);
        }
        self.sources.as_ref().ok_or_else(passive)
    }
    fn project(&mut self, ts: &[Token], over: Option<&str>) -> Result<Rows> {
        let fail = || Error::new("verify", 304, ts[0].line, ts[0].col);
        let i = ts
            .iter()
            .position(|t| t.text == "stride")
            .ok_or_else(fail)?;
        let stride: usize = ts[i + 1].text.parse().map_err(|_| fail())?;
        if over.is_some_and(|id| id != ts[1].text) {
            return Err(fail());
        }
        let name = ts[1..i].iter().map(|t| t.text.as_str()).collect::<String>();
        let data = match name.as_str() {
            "Grammar.rules" => grammar(),
            "ABI.fields" => fields()?,
            "Windows.regimes" => regimes()?,
            "Windows.splits" => splits()?,
            "Compiler.notes" => self.data()?.compiler.clone(),
            "Runtime.notes" => self.data()?.runtime.clone(),
            "Witnesses.lines" => self.data()?.observations.clone(),
            _ => return Err(fail()),
        };
        let slots = strings(ts)
            .iter()
            .map(|v| {
                v.strip_prefix('{')
                    .and_then(|x| x.strip_suffix('}'))
                    .and_then(|x| x.parse::<usize>().ok())
                    .filter(|&x| x < stride)
                    .ok_or_else(fail)
            })
            .collect::<Result<Vec<_>>>()?;
        if data.is_empty() || data.iter().any(|row| row.len() != stride) {
            return Err(fail());
        }
        Ok(data
            .iter()
            .map(|row| slots.iter().map(|&i| row[i].clone()).collect())
            .collect())
    }
    fn table(&mut self, n: &Node) -> Result<()> {
        let ts = &self.tokens[n.start..n.end];
        let name = unquote(&ts[1].text);
        let over = (ts[2].text == "over").then(|| ts[3].text.as_str());
        let (mut cap, mut cols, mut rows) = (String::new(), vec![], vec![]);
        for line in n.children.iter().filter(|v| v.name == "table_stmt") {
            let t = &self.tokens[line.start..line.end];
            match t[0].text.as_str() {
                "caption" => cap = unquote(&t[1].text),
                "columns" => cols = strings(t),
                "project" => rows.extend(self.project(t, over)?),
                _ => (),
            }
        }
        if cols.is_empty() || rows.is_empty() || rows.iter().any(|r| r.len() != cols.len()) {
            return Err(passive());
        }
        self.book.blocks.push(Block::Table(name, cap, cols, rows));
        Ok(())
    }
    fn visit(&mut self, n: &Node) -> Result<()> {
        let t = &self.tokens[n.start..n.end];
        if n.name == "table_blk" {
            return self.table(n);
        }
        if n.name == "heading_blk" {
            let anchor = n
                .children
                .iter()
                .find(|c| c.name == "edition_stmt" && self.tokens[c.start].text == "anchor")
                .map(|c| unquote(&self.tokens[c.start + 1].text))
                .unwrap_or_else(|| format!("s{}", self.book.blocks.len()));
            self.book
                .blocks
                .push(Block::Heading(unquote(&t[1].text), anchor));
        }
        if n.name == "edition_stmt" {
            match t[0].text.as_str() {
                "title" => self.book.title = unquote(&t[1].text),
                "text" => self.book.blocks.push(Block::Text(unquote(&t[1].text))),
                "receipt" => {
                    let mut bytes = crate::lower::journal(self.tokens).into_bytes();
                    if let Some(s) = &self.sources {
                        bytes.extend_from_slice(&s.receipt)
                    }
                    self.book.blocks.push(Block::Receipt(hash::digest(&bytes)));
                }
                _ => (),
            }
        }
        for child in &n.children {
            self.visit(child)?
        }
        Ok(())
    }
}

fn read(path: &Path) -> Result<Book> {
    let src = fs::read_to_string(path).map_err(crate::access)?;
    let ts = front::lex(&src)?;
    let ast = front::parse(&ts)?;
    front::check(&ts, &ast)?;
    let mut editions = ast
        .children
        .iter()
        .flat_map(|n| &n.children)
        .filter(|n| n.name == "edition_decl");
    if !ast
        .children
        .iter()
        .any(|n| n.name == "substrate_decl" && ts[n.start + 1].text == "surface")
    {
        return Err(passive());
    }
    let edition = editions.next().ok_or_else(passive)?;
    if editions.next().is_some() {
        return Err(passive());
    }
    let root = path
        .ancestors()
        .find(|p| p.join("spec/grammar/ao.ebnf").is_file())
        .unwrap_or_else(|| Path::new("."))
        .to_owned();
    let mut r = Reader {
        root,
        tokens: &ts,
        sources: None,
        book: Book {
            title: ts[edition.start + 1].text.clone(),
            blocks: vec![],
        },
    };
    r.visit(edition)?;
    Ok(r.book)
}

#[path = "surface.rs"]
mod surface;
fn pdf(typ: &str) -> Result<Option<Vec<u8>>> {
    let tool = env::var_os("TYPST");
    let cmd = Command::new(tool.as_deref().unwrap_or_else(|| "typst".as_ref()))
        .args([
            "compile",
            "--ignore-system-fonts",
            "--creation-timestamp",
            "0",
            "--format",
            "pdf",
            "-",
            "-",
        ])
        .env("SOURCE_DATE_EPOCH", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match cmd {
        Err(e) if tool.is_none() && e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other.map_err(crate::access)?,
    };
    let sent = child
        .stdin
        .take()
        .ok_or_else(inaccessible)?
        .write_all(typ.as_bytes());
    let output = child.wait_with_output().map_err(crate::access)?;
    if sent.is_err() || !output.status.success() || !output.stdout.starts_with(b"%PDF-") {
        return Err(inaccessible());
    }
    Ok(Some(output.stdout))
}
pub fn weave(path: &Path, out: &Path, format: &str) -> Result<()> {
    if !matches!(format, "jitui" | "typst" | "jitcli" | "all") {
        return Err(Error::new("parse", 203, 1, 1));
    }
    let book = read(path)?;
    let mut files = Vec::new();
    if matches!(format, "jitui" | "all") {
        files.push(("jitui.html", surface::html(&book).into_bytes()))
    }
    if matches!(format, "jitcli" | "all") {
        files.push(("jitcli.txt", surface::text(&book).into_bytes()))
    }
    if matches!(format, "typst" | "all") {
        let source = surface::typ(&book);
        if let Some(bytes) = pdf(&source)? {
            files.push(("pdf", bytes))
        }
        files.push(("typ", source.into_bytes()))
    }
    fs::create_dir_all(out).map_err(crate::access)?;
    for (ext, bytes) in files {
        crate::save(&out.join(format!("ao-manual.{ext}")), &bytes, 0o644)?;
    }
    Ok(())
}
