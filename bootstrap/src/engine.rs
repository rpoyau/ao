//! Register and projection semantics shared by the native code generator
//! and the reference driver. Instructions use SSA slot numbers, never
//! process addresses. No allocation is permitted once execution begins.
use crate::kernel;
pub const LIMIT: usize = 2048;
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
pub enum Code {
    Integer,
    Text,
    Word,
    Trits,
    Token,
    Plus,
    Minus,
    Times,
    Over,
    Modulo,
    Power,
    Neg,
    Abs,
    Min,
    Max,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    Not,
    Is,
    Choose,
    Join,
    Turn,
    Boundary,
    Total,
    Cells,
    PlusCount,
    MinusCount,
    OpenCount,
    Grade,
    Lines,
    Leftover,
    Admit,
    Store,
    Overlay,
    Log,
    Row,
    Field,
    Assert,
    Print,
    Send,
    Triple,
    Address,
    Arg,
    Symbolic,
    Tuple,
    Place,
}
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Op {
    pub code: Code,
    pub dst: u32,
    pub args: [u32; 8],
    pub imm: i64,
    pub count: u16,
    pub guard: u16,
    pub label_len: u32,
    pub label: [u8; 96],
}
impl Op {
    pub fn label(&self) -> &[u8] {
        &self.label[..self.label_len as usize]
    }
}
pub const ROW: usize = 32;
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Value {
    n: i64,
    d: i64,
    pub p: i64,
    pub m: i64,
    pub open: i64,
    pub lines: i64,
    cells: i64,
    grade: i64,
    prior: i64,
    relation: usize,
    words: [i64; ROW],
    width: usize,
    buf: [u8; 96],
    len: usize,
}
impl Value {
    const fn int(n: i64) -> Self {
        Self {
            n,
            d: 1,
            p: 0,
            m: 0,
            open: 0,
            lines: 0,
            cells: 0,
            grade: 0,
            prior: 0,
            relation: 0,
            words: [0; ROW],
            width: 0,
            buf: [0; 96],
            len: 0,
        }
    }
    fn text(s: &[u8]) -> Self {
        let mut v = Self::int(0);
        v.len = s.len().min(96);
        v.buf[..v.len].copy_from_slice(&s[..v.len]);
        v.cells = v.len as i64;
        v
    }
    fn cell(p: i64, m: i64, o: i64, l: i64, n: i64) -> Self {
        Self {
            p,
            m,
            open: o,
            lines: l,
            cells: n,
            ..Self::int(p - m)
        }
    }
    fn rational(n: i64, d: i64) -> Option<Self> {
        if d == 0 || n == i64::MIN || d == i64::MIN {
            return None;
        }
        let (mut a, mut b) = (n.abs(), d.abs());
        while b != 0 {
            (a, b) = (b, a % b)
        }
        Some(Self {
            n: n / d.signum() / a,
            d: d.abs() / a,
            ..Self::int(0)
        })
    }
}
#[repr(C)]
pub struct State {
    pub slot: [Value; LIMIT],
    pub output: [u8; 65536],
    pub used: usize,
    pub input: [u8; 96],
    pub size: usize,
    arena: kernel::Dps,
    tables: kernel::Relations,
}
impl State {
    fn bytes(&mut self, s: &[u8]) {
        if self.used + s.len() <= self.output.len() {
            self.output[self.used..self.used + s.len()].copy_from_slice(s);
            self.used += s.len()
        }
    }
    fn number(&mut self, n: i64) {
        let mut digits = [0; 21];
        let mut i = digits.len();
        let mut val = n.unsigned_abs();
        loop {
            i -= 1;
            digits[i] = b'0' + (val % 10) as u8;
            val /= 10;
            if val == 0 {
                break;
            }
        }
        if n < 0 {
            i -= 1;
            digits[i] = b'-'
        }
        self.bytes(&digits[i..])
    }
    fn write(&mut self, v: &Value) {
        if v.relation != 0 {
            self.number(v.cells);
        } else if v.len > 0 {
            self.bytes(&v.buf[..v.len]);
        } else if v.width != 0 {
            for i in 0..v.width {
                if i > 0 {
                    self.bytes(b" ")
                }
                self.number(v.words[i])
            }
        } else {
            self.number(v.n);
            if v.d != 1 {
                self.bytes(b"/");
                self.number(v.d)
            }
        }
    }
    fn place(&mut self, mut x: Value, sink: i64, mode: u64) -> Option<Value> {
        if x.len > 0 {
            self.arena.text(sink, &mut x.buf[..x.len])?;
        } else if x.width > 0 {
            self.arena.numbers(sink, &mut x.words[..x.width])?;
            x.n = x.words[0];
        } else if x.cells != 0 {
            self.arena
                .wave(sink, [x.p, x.m, x.open, x.lines, x.cells], mode)?;
        } else if x.n != 0 && sink & 3 != 0 {
            let mut parts = [x.n, x.d];
            self.arena.numbers(sink, &mut parts)?;
            [x.n, x.d] = parts;
        }
        Some(x)
    }
    pub fn apply(&mut self, op: &Op, mode: u64) -> Option<()> {
        use Code::*;
        if op.dst as usize >= LIMIT
            || op.count > 8
            || op.label_len > 96
            || op.args.iter().any(|&x| x as usize >= LIMIT)
        {
            return None;
        }
        if op.dst == 1 {
            self.arena.begin();
            self.tables.begin();
        }
        // A skipped arm must never consume a stale register from the previous frame.
        if op.guard != 0 && self.slot.get(op.guard as usize)?.n == 0 {
            self.slot[op.dst as usize] = Value::int(0);
            return Some(());
        }
        let get = |i: usize| self.slot[op.args[i] as usize];
        let (x, y) = (get(0), get(1));
        let (a, b) = (x.n, y.n);
        let (d, e) = (x.d.max(1), y.d.max(1));
        let ar = Value::rational;
        let int = Value::int;
        let value = match op.code {
            Integer => int(op.imm),
            Text => Value::text(op.label()),
            Word => {
                let (o, l, n) = (get(2).n, get(3).n, get(4).n);
                if [a, b, o, l, n]
                    .iter()
                    .any(|&x| x < 0 || x > u32::MAX as i64)
                    || n < a + b + o
                {
                    return None;
                }
                Value::cell(a, b, o, l, n)
            }
            Trits => {
                let [n, p, m, h] = kernel::trits(op.label(), mode)?;
                Value {
                    grade: h,
                    ..Value::cell(p, m, 0, 0, n)
                }
            }
            Token => Value::text(&self.input[..self.size]),
            Plus | Minus => {
                let s = a.checked_mul(e)?;
                let t = b.checked_mul(d)?;
                ar(
                    if op.code == Plus {
                        s.checked_add(t)?
                    } else {
                        s.checked_sub(t)?
                    },
                    d.checked_mul(e)?,
                )?
            }
            Times => ar(a.checked_mul(b)?, d.checked_mul(e)?)?,
            Over => ar(a.checked_mul(e)?, d.checked_mul(b)?)?,
            Modulo => int(a.checked_rem(b)?),
            Power => {
                if !(0..=62).contains(&b) {
                    return None;
                }
                ar(a.checked_pow(b as u32)?, d.checked_pow(b as u32)?)?
            }
            Neg => ar(a.checked_neg()?, d)?,
            Abs => ar(a.checked_abs()?, d)?,
            Min | Max => {
                if (a as i128 * e as i128 <= b as i128 * d as i128) == (op.code == Min) {
                    x
                } else {
                    y
                }
            }
            Eq | Ne | Lt | Gt | Le | Ge | Is => {
                let left = a as i128 * e as i128;
                let right = b as i128 * d as i128;
                let equal = left == right
                    && x.buf[..x.len] == y.buf[..y.len]
                    && x.width == y.width
                    && x.words == y.words
                    && (x.p, x.m, x.open, x.cells, x.lines, x.grade)
                        == (y.p, y.m, y.open, y.cells, y.lines, y.grade);
                int(match op.code {
                    Eq | Is => equal,
                    Ne => !equal,
                    Lt => left < right,
                    Gt => left > right,
                    Le => left <= right,
                    _ => left >= right,
                } as i64)
            }
            And => int((a != 0 && b != 0) as i64),
            Or => int((a != 0 || b != 0) as i64),
            Not => int((a == 0) as i64),
            Choose => {
                if a != 0 {
                    y
                } else {
                    get(2)
                }
            }
            Join | Triple => {
                let z = if op.code == Triple { get(2) } else { int(0) };
                let sum = |a: i64, b: i64, c: i64| {
                    a.checked_add(b)?
                        .checked_add(c)
                        .filter(|&n| n <= u32::MAX as i64)
                };
                let mut v = Value::cell(
                    sum(x.p, y.p, z.p)?,
                    sum(x.m, y.m, z.m)?,
                    sum(x.open, y.open, z.open)?,
                    sum(x.lines, y.lines, z.lines)?,
                    sum(x.cells, y.cells, z.cells)?,
                );
                v.grade = (x.grade + y.grade + z.grade).min(4);
                v
            }
            Address => int(((a << 4) ^ b) & 0xffff_ffff),
            Turn => ar(a.checked_neg()?, d)?,
            Boundary => {
                let [p, m, grade] = kernel::rim(x.grade, x.prior)?;
                let prior = if p + m > 0 { x.grade } else { 0 };
                Value {
                    grade,
                    prior,
                    ..Value::cell(p, m, 0, 0, p + m)
                }
            }
            Total => int(if x.cells > 0 { x.p - x.m } else { a }),
            Cells => int(x.cells),
            PlusCount => int(x.p),
            MinusCount => int(x.m),
            OpenCount => int(x.open),
            Grade => int(x.grade),
            Lines => int(x.lines),
            Leftover | Admit => {
                let keep = x.cells.min((b / 3).max(0));
                let rest = x.cells - keep;
                if op.code == Leftover {
                    Value::cell(0, 0, rest, 0, rest)
                } else {
                    let p = x.p.min(keep);
                    let m = x.m.min(keep - p);
                    let o = x.open.min(keep - p - m);
                    let grade = x.grade.min(keep - p - m - o);
                    Value {
                        grade,
                        ..Value::cell(p, m, o, if keep > 0 { x.lines } else { 0 }, keep)
                    }
                }
            }
            Store => {
                let mut keys = [0; 8];
                for (i, key) in keys[..op.count as usize].iter_mut().enumerate() {
                    *key = get(i).n;
                }
                let (relation, cells) = self.tables.bind(op.imm, &keys[..op.count as usize])?;
                Value {
                    relation,
                    cells,
                    ..int(0)
                }
            }
            Overlay => {
                let mut v = x;
                v.cells = self.tables.without(x.relation, b, &mut v.words)?;
                v
            }
            Tuple => {
                let mut v = int(0);
                v.width = op.count as usize;
                for i in 0..v.width {
                    v.words[i] = get(i).n;
                }
                v.n = v.words[0];
                v
            }
            Log | Symbolic => {
                let mut v = int(0);
                let first = self.used;
                if op.code == Symbolic {
                    self.number(a);
                    self.bytes(b"*")
                }
                self.bytes(b"log(");
                self.number(if op.code == Symbolic { y.n } else { a });
                self.bytes(b")");
                let count = self.used - first;
                v.len = count;
                v.buf[..count].copy_from_slice(&self.output[first..self.used]);
                self.used = first;
                v.n = if op.code == Log { a } else { 0 };
                v
            }
            Row => {
                let mut args = [0; 8];
                for (i, val) in args[..op.count as usize].iter_mut().enumerate() {
                    *val = get(i).n;
                }
                let mut v = int(0);
                v.width = kernel::project(
                    op.imm as u64,
                    mode,
                    &args[..op.count as usize],
                    &mut v.words,
                );
                if v.width == 0 {
                    return None;
                }
                v.n = v.words[0];
                v
            }
            Field => {
                if b < 0 || b as usize >= x.width {
                    return None;
                }
                int(x.words[b as usize])
            }
            Assert => {
                if a == 0 {
                    return None;
                } else {
                    x
                }
            }
            Place => self.place(x, op.imm, mode)?,
            Print | Send => {
                if self.used + 1024 >= self.output.len() {
                    return None;
                }
                let x = if op.code == Send {
                    self.place(x, 2, mode)?
                } else {
                    x
                };
                if op.code == Print {
                    self.bytes(op.label());
                    self.bytes(b"=")
                }
                self.write(&x);
                self.bytes(b"\n");
                x
            }
            Arg => int(arguments(&self.input[..self.size], op.imm as usize).unwrap_or(a)),
        };
        self.slot[op.dst as usize] = value;
        Some(())
    }
}
fn arguments(data: &[u8], i: usize) -> Option<i64> {
    let piece = data
        .split(|b| b.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .nth(i)?;
    let mut value = 0i64;
    let neg = piece.first() == Some(&b'-');
    if piece.len() <= neg as usize {
        return None;
    }
    for &c in &piece[neg as usize..] {
        if !c.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add((c - b'0') as i64)?;
    }
    if neg {
        value.checked_neg()
    } else {
        Some(value)
    }
}
