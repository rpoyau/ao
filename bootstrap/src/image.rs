//! Small static x86-64 image writer. Resolve only the embedded, trusted
//! relocatable kernel. No user ELF is loaded, no external linker is run.
use crate::{
    engine::{Op, State},
    lower::Program,
};
use std::collections::BTreeMap;
const BASE: usize = 0x400000;
const DATA: usize = 0x1000000;
const OBJ: &[u8] = include_bytes!(env!("AO_NATIVE"));
fn get(b: &[u8], p: usize, n: usize) -> usize {
    let mut a = [0; 8];
    a[..n].copy_from_slice(&b[p..p + n]);
    usize::from_le_bytes(a)
}
fn put(b: &mut [u8], p: usize, n: usize, x: usize) {
    b[p..p + n].copy_from_slice(&x.to_le_bytes()[..n]);
}
fn pad(b: &mut Vec<u8>, n: usize) {
    b.resize(b.len().next_multiple_of(n.max(1)), 0)
}
fn word(b: &mut Vec<u8>, x: usize) {
    b.extend_from_slice(&(x as u32).to_le_bytes())
}
fn call(b: &mut Vec<u8>, target: usize) {
    b.push(0xe8);
    word(b, target.wrapping_sub(BASE + b.len() + 4))
}
type Symbols = BTreeMap<&'static str, usize>;
fn object(out: &mut Vec<u8>) -> Symbols {
    let head = get(OBJ, 40, 8);
    let count = get(OBJ, 60, 2);
    let field = |i: usize, p, n| get(OBJ, head + i * 64 + p, n);
    let section = |i| {
        let offset = field(i, 24, 8);
        &OBJ[offset..offset + field(i, 32, 8)]
    };
    let mut mapping = vec![0; count];
    let mut sym = 0;
    for i in 1..count {
        let kind = field(i, 4, 4);
        if kind == 2 {
            sym = i
        }
        if field(i, 8, 8) & 2 == 0 || kind != 1 {
            continue;
        }
        assert_eq!(field(i, 8, 8) & 1, 0, "unexpected writable section");
        pad(out, field(i, 48, 8));
        mapping[i] = out.len();
        out.extend_from_slice(section(i));
    }
    let mut names = Symbols::new();
    let strings = section(field(sym, 40, 4));
    let mut syms = vec![];
    for s in section(sym).chunks_exact(24) {
        let start = get(s, 0, 4);
        let end = strings[start..].iter().position(|x| *x == 0).unwrap();
        let name = std::str::from_utf8(&strings[start..start + end]).unwrap();
        let sec = get(s, 6, 2);
        let addr = if sec == 0 {
            0
        } else if sec == 0xfff1 {
            get(s, 8, 8)
        } else {
            BASE + mapping[sec] + get(s, 8, 8)
        };
        if !name.is_empty() && addr != 0 {
            names.insert(name, addr);
        }
        syms.push((name, addr));
    }
    let mut got = BTreeMap::new();
    for i in 1..count {
        if field(i, 4, 4) != 4 {
            continue;
        }
        let offset = mapping[field(i, 44, 4)];
        if offset == 0 {
            continue;
        }
        for rel in section(i).chunks_exact(24) {
            let pos = offset + get(rel, 0, 8);
            let kind = get(rel, 8, 4);
            let (name, mut s) = syms[get(rel, 12, 4)];
            if s == 0 {
                // A failed compiler-internal bounds or overflow check aborts
                // the standalone image. No unwinder or libc is linked.
                assert!(
                    name.contains("panic")
                        || name.contains("fail")
                        || name.contains("assert")
                        || name.contains("slice_index")
                        || name.contains("bounds_check"),
                    "unresolved {name}"
                );
                s = names["ao_stop"];
            }
            if matches!(kind, 9 | 41 | 42) {
                s = *got.entry(s).or_insert_with(|| {
                    pad(out, 8);
                    let a = BASE + out.len();
                    out.extend_from_slice(&s.to_le_bytes());
                    a
                });
            }
            let value = s.wrapping_add(get(rel, 16, 8));
            match kind {
                1 => put(out, pos, 8, value),
                2 | 4 | 9 | 41 | 42 => put(out, pos, 4, value.wrapping_sub(BASE + pos)),
                10 | 11 => put(out, pos, 4, value),
                _ => panic!("unexpected kernel relocation {kind}"),
            }
        }
    }
    names
}
fn state(b: &mut Vec<u8>) {
    b.push(0xbf);
    word(b, DATA)
}
pub fn emit(p: &Program) -> Vec<u8> {
    // Two load segments and a non-executable stack. The RW segment has
    // zero file size and is initially zeroed by the Linux ELF loader.
    let mut b = vec![0; 64 + 56 * 3];
    let sym = object(&mut b);
    pad(&mut b, 8);
    let pool = BASE + b.len();
    for op in &p.ops {
        // repr(C), all fields initialized, no implicit padding.
        const _: () = assert!(core::mem::size_of::<Op>() == 152);
        let raw = unsafe { std::slice::from_raw_parts(op as *const Op as *const u8, 152) };
        b.extend_from_slice(raw);
    }
    b.extend_from_slice(p.journal.as_bytes());
    pad(&mut b, 16);
    let start = b.len();
    state(&mut b);
    call(&mut b, sym["ao_prefault"]);
    let frame = b.len();
    let mut branch = None;
    if p.stream || p.params {
        state(&mut b);
        call(&mut b, sym["ao_next"]);
        if p.stream {
            b.extend_from_slice(&[0x48, 0x85, 0xc0, 0x0f, 0x84]);
            branch = Some(b.len());
            word(&mut b, 0);
        }
    }
    // Specialize the call schedule directly into executable instructions.
    for i in 0..p.ops.len() {
        state(&mut b);
        b.push(0xbe);
        word(&mut b, pool + 152 * i);
        call(&mut b, sym["ao_step"]);
    }
    state(&mut b);
    call(&mut b, sym["ao_flush"]);
    if let Some(pos) = branch {
        b.push(0xe9);
        let delta = frame.wrapping_sub(b.len() + 4);
        word(&mut b, delta);
        let end = b.len();
        put(&mut b, pos, 4, end - pos - 4);
    }
    b.extend_from_slice(&[0xb8, 60, 0, 0, 0, 0x31, 0xff, 0x0f, 0x05]);
    let len = b.len();
    assert!(BASE + len < DATA);
    b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    for (offset, width, value) in [
        (16, 2, 2),
        (18, 2, 62),
        (20, 4, 1),
        (24, 8, BASE + start),
        (32, 8, 64),
        (52, 2, 64),
        (54, 2, 56),
        (56, 2, 3),
    ] {
        put(&mut b, offset, width, value)
    }
    for (i, (kind, flags, addr, filesz, memsz)) in [
        (1, 5, BASE, len, len),
        (1, 6, DATA, 0, core::mem::size_of::<State>()),
        (0x6474e551, 6, 0, 0, 0),
    ]
    .iter()
    .enumerate()
    {
        let pos = 64 + 56 * i;
        for (o, n, v) in [
            (0, 4, *kind),
            (4, 4, *flags),
            (16, 8, *addr),
            (24, 8, *addr),
            (32, 8, *filesz),
            (40, 8, *memsz),
            (48, 8, 4096),
        ] {
            put(&mut b, pos + o, n, v)
        }
    }
    b
}
