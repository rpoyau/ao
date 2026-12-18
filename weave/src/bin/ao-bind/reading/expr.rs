//! Checked lowering of scalar and named-component calc/check. Equal monomials may be collected
//! only after the reading has projected the ordered occurrences to scalars.
use ao_runtime::ExactFrac as Q;
use std::{cmp::Ordering, collections::BTreeMap, fmt};

type Result<T> = std::result::Result<T, String>;
type Vars = BTreeMap<String, Value>;
type Factors = Vec<String>;
const MAX_TERMS: usize = 256;
const MAX_DEGREE: usize = 32;

/// A sorted multiset of commuting symbols indexes each nonzero coefficient.
/// The empty multiset is the constant term. The empty map denotes zero.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Polynomial(BTreeMap<Factors, Q>);

// Both inputs are reduced. Cancel across factors before narrowing either
// product. For division, do this without forming the reciprocal of i128::MIN.
fn product(a: Q, b: Q, divide: bool) -> Result<Q> {
    let (n, d) = if divide {
        (b.den, b.num)
    } else {
        (b.num, b.den)
    };
    let left = Q::try_new(a.num, d).map_err(|e| format!("arithmetic {e:?}"))?;
    let right = Q::try_new(n, a.den).map_err(|e| format!("arithmetic {e:?}"))?;
    Ok(Q {
        num: left
            .num
            .checked_mul(right.num)
            .ok_or("numerator overflow")?,
        den: left
            .den
            .checked_mul(right.den)
            .ok_or("denominator overflow")?,
    })
}

impl Polynomial {
    fn int(n: i128) -> Self {
        Self::fraction(Q::from_int(n))
    }

    fn fraction(q: Q) -> Self {
        if q == Q::ZERO {
            Self::default()
        } else {
            Self(BTreeMap::from([(vec![], q)]))
        }
    }

    fn symbol(name: &str) -> Self {
        Self(BTreeMap::from([(vec![name.to_owned()], Q::from_int(1))]))
    }

    fn scalar(&self) -> Result<Q> {
        if self.0.is_empty() {
            return Ok(Q::ZERO);
        }
        if self.0.len() == 1 {
            if let Some(q) = self.0.get(&[] as &[String]) {
                return Ok(*q);
            }
        }
        Err("expected a scalar constant".into())
    }

    fn as_int(&self) -> Result<i128> {
        let q = self.scalar()?;
        if q.den != 1 {
            return Err("expected an integer".into());
        }
        Ok(q.num)
    }

    fn compare(&self, rhs: &Self) -> Result<Ordering> {
        let (a, b) = (self.scalar()?, rhs.scalar()?);
        // Compare 256-bit magnitudes without overflowing a cross-product.
        let wide = |n: i128, d: i128| {
            let (lo, hi) = n.unsigned_abs().carrying_mul(d as u128, 0);
            (hi, lo)
        };
        let order = wide(a.num, b.den).cmp(&wide(b.num, a.den));
        Ok(a.num.signum().cmp(&b.num.signum()).then(if a.num < 0 {
            order.reverse()
        } else {
            order
        }))
    }

    fn collect(&mut self, key: Factors, q: Q) -> Result<()> {
        let old = self.0.get(&key).copied().unwrap_or(Q::ZERO);
        let sum = old.try_add(q).map_err(|e| format!("addition {e:?}"))?;
        if sum == Q::ZERO {
            self.0.remove(&key);
        } else {
            self.0.insert(key, sum);
        }
        if self.0.len() > MAX_TERMS {
            return Err("polynomial term limit".into());
        }
        Ok(())
    }

    fn plus(&self, rhs: &Self) -> Result<Self> {
        let mut out = self.clone();
        for (key, q) in &rhs.0 {
            out.collect(key.clone(), *q)?;
        }
        Ok(out)
    }

    fn negate(mut self) -> Result<Self> {
        for q in self.0.values_mut() {
            *q = q.try_neg().map_err(|e| format!("negation {e:?}"))?;
        }
        Ok(self)
    }

    fn times(&self, rhs: &Self) -> Result<Self> {
        let mut out = Self::default();
        if self.0.len() * rhs.0.len() > 4096 {
            return Err("term pair limit".into());
        }
        for (a, x) in &self.0 {
            for (b, y) in &rhs.0 {
                if a.len() + b.len() > MAX_DEGREE {
                    return Err("polynomial degree limit".into());
                }
                let mut key: Factors = a.iter().chain(b).cloned().collect();
                key.sort_unstable();
                out.collect(key, product(*x, *y, false)?)?;
            }
        }
        Ok(out)
    }

    fn divide(mut self, d: Q) -> Result<Self> {
        if d == Q::ZERO {
            return Err("division by zero".into());
        }
        for q in self.0.values_mut() {
            *q = product(*q, d, true)?;
        }
        Ok(self)
    }

    fn power(&self, n: i128) -> Result<Self> {
        if !(0..=64).contains(&n) || (n == 0 && self.0.is_empty()) {
            return Err("power requires 0..64 and excludes 0^0".into());
        }
        (0..n).try_fold(Self::int(1), |v, _| v.times(self))
    }
}

impl fmt::Display for Polynomial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("0");
        }
        for (i, (key, q)) in self.0.iter().enumerate() {
            match (i, q.num < 0) {
                (0, true) => f.write_str("-")?,
                (0, false) => (),
                (_, true) => f.write_str(" - ")?,
                (_, false) => f.write_str(" + ")?,
            }
            let n = q.num.unsigned_abs();
            if key.is_empty() || n != 1 || q.den != 1 {
                write!(f, "{n}")?;
                if q.den != 1 {
                    write!(f, "/{}", q.den)?;
                }
                if !key.is_empty() {
                    f.write_str("*")?;
                }
            }
            f.write_str(&key.join("*"))?;
        }
        Ok(())
    }
}

// Component names and even zero components belong to the support. In
// particular, cancelling every coefficient must preserve the named basis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Value {
    Scalar(Polynomial),
    Named(BTreeMap<String, Polynomial>),
}

impl Default for Value {
    fn default() -> Self {
        Self::int(0)
    }
}

impl Value {
    pub(super) fn int(n: i128) -> Self {
        Self::Scalar(Polynomial::int(n))
    }

    pub(super) fn symbol(name: &str) -> Self {
        Self::Scalar(Polynomial::symbol(name))
    }

    pub(super) fn fraction(q: Q) -> Self {
        Self::Scalar(Polynomial::fraction(q))
    }

    pub(super) fn components(terms: BTreeMap<String, Q>) -> Result<Self> {
        if !(1..=32).contains(&terms.len()) {
            return Err("expected 1..32 named components".into());
        }
        Ok(Self::Named(
            terms
                .into_iter()
                .map(|(k, q)| (k, Polynomial::fraction(q)))
                .collect(),
        ))
    }

    fn polynomial(&self) -> Result<&Polynomial> {
        match self {
            Self::Scalar(value) => Ok(value),
            _ => Err("expected scalar expression".into()),
        }
    }

    pub(super) fn as_int(&self) -> Result<i128> {
        self.polynomial()?.as_int()
    }

    pub(super) fn compare(&self, rhs: &Self) -> Result<Ordering> {
        self.polynomial()?.compare(rhs.polynomial()?)
    }

    fn compatible(&self, rhs: &Self) -> Result<()> {
        match (self, rhs) {
            (Self::Scalar(_), Self::Scalar(_)) => Ok(()),
            (Self::Named(a), Self::Named(b)) if a.keys().eq(b.keys()) => Ok(()),
            _ => Err("incompatible named components".into()),
        }
    }

    fn map(self, f: impl Fn(Polynomial) -> Result<Polynomial>) -> Result<Self> {
        match self {
            Self::Scalar(a) => f(a).map(Self::Scalar),
            Self::Named(a) => a
                .into_iter()
                .map(|(key, value)| Ok((key, f(value)?)))
                .collect::<Result<_>>()
                .map(Self::Named),
        }
    }

    pub(super) fn plus(&self, rhs: &Self) -> Result<Self> {
        self.compatible(rhs)?;
        match (self, rhs) {
            (Self::Named(a), Self::Named(b)) => a
                .iter()
                .map(|(k, v)| Ok((k.clone(), v.plus(&b[k])?)))
                .collect::<Result<_>>()
                .map(Self::Named),
            _ => self.polynomial()?.plus(rhs.polynomial()?).map(Self::Scalar),
        }
    }

    fn negate(self) -> Result<Self> {
        self.map(Polynomial::negate)
    }

    pub(super) fn times(&self, rhs: &Self) -> Result<Self> {
        match (self, rhs) {
            (Self::Scalar(a), Self::Scalar(b)) => a.times(b).map(Self::Scalar),
            (Self::Scalar(factor), Self::Named(entries))
            | (Self::Named(entries), Self::Scalar(factor)) => entries
                .iter()
                .map(|(key, value)| Ok((key.clone(), value.times(factor)?)))
                .collect::<Result<_>>()
                .map(Self::Named),
            _ => Err("expected a scalar factor".into()),
        }
    }

    fn divide(self, rhs: Self) -> Result<Self> {
        let divisor = rhs.polynomial()?.scalar()?;
        self.map(|v| v.divide(divisor))
    }

    fn power(&self, n: i128) -> Result<Self> {
        self.polynomial()?.power(n).map(Self::Scalar)
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scalar(value) => value.fmt(f),
            Self::Named(values) => {
                f.write_str("{")?;
                for (i, (key, value)) in values.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{key}: {value}")?;
                }
                f.write_str("}")
            }
        }
    }
}

struct Parser<'a> {
    rest: &'a str,
    vars: &'a Vars,
    tokens: usize,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str, vars: &'a Vars) -> Result<Self> {
        if source.len() > 2048 || !source.is_ascii() {
            return Err("expected at most 2048 ASCII expression bytes".into());
        }
        Ok(Self {
            rest: source,
            vars,
            tokens: 0,
        })
    }

    fn take(&mut self, token: &str) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(tail) = self.rest.strip_prefix(token) {
            self.tokens += 1;
            self.rest = tail;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &str) -> Result<()> {
        if self.take(token) {
            Ok(())
        } else {
            Err(format!("expected {token}"))
        }
    }

    fn atom(&mut self, depth: usize) -> Result<Value> {
        if depth > 32 || self.tokens >= 256 {
            return Err("expression limit".into());
        }
        if self.take("(") {
            let value = self.sum(depth + 1)?;
            self.expect(")")?;
            return Ok(value);
        }
        let n = self
            .rest
            .bytes()
            .take_while(u8::is_ascii_alphanumeric)
            .count();
        if n == 0 || n > 64 {
            return Err("expected a name or integer".into());
        }
        let (word, tail) = self.rest.split_at(n);
        self.rest = tail;
        self.tokens += 1;
        if word.as_bytes()[0].is_ascii_digit() {
            if n > 1 && word.starts_with('0') {
                return Err("leading zero".into());
            }
            return word
                .parse()
                .map(Value::int)
                .map_err(|_| format!("invalid or oversized integer {word}"));
        }
        // Exact operations on observed counts. The integer pair uses
        // Euclidean division even when the cycle's origin is negative.
        if word == "abs" && self.take("(") {
            let a = self.sum(depth + 1)?;
            self.expect(")")?;
            return if a.compare(&Value::int(0))?.is_lt() {
                a.negate()
            } else {
                Ok(a)
            };
        }
        if matches!(word, "min" | "max" | "mod" | "div" | "eq") && self.take("(") {
            let a = self.sum(depth + 1)?;
            self.expect(",")?;
            let b = self.sum(depth + 1)?;
            self.expect(")")?;
            if word == "eq" {
                a.compatible(&b)?;
                return Ok(Value::int((a == b).into()));
            }
            if matches!(word, "div" | "mod") {
                let (a, b) = (a.as_int()?, b.as_int()?);
                if b <= 0 {
                    return Err("positive integral period required".into());
                }
                return Ok(Value::int(if word == "div" {
                    a.div_euclid(b)
                } else {
                    a.rem_euclid(b)
                }));
            }
            return Ok(if a.compare(&b)?.is_lt() == (word == "min") {
                a
            } else {
                b
            });
        }
        self.vars
            .get(word)
            .cloned()
            .ok_or_else(|| format!("unbound read {word}"))
    }

    fn factor(&mut self, depth: usize) -> Result<Value> {
        if depth > 32 {
            return Err("expression nesting limit".into());
        }
        if self.take("-") {
            return self.factor(depth + 1)?.negate();
        }
        let value = self.atom(depth)?;
        if self.take("^") {
            return value.power(self.atom(depth + 1)?.as_int()?);
        }
        Ok(value)
    }

    fn product(&mut self, depth: usize) -> Result<Value> {
        let mut value = self.factor(depth)?;
        loop {
            if self.take("*") {
                value = value.times(&self.factor(depth)?)?;
            } else if self.take("/") {
                value = value.divide(self.factor(depth)?)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn sum(&mut self, depth: usize) -> Result<Value> {
        let mut value = self.product(depth)?;
        loop {
            if self.take("+") {
                value = value.plus(&self.product(depth)?)?;
            } else if self.take("-") {
                value = value.plus(&self.product(depth)?.negate()?)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn finish(self) -> Result<()> {
        if !self.rest.trim().is_empty() || self.tokens > 256 {
            return Err("trailing text or expression token limit".into());
        }
        Ok(())
    }
}

pub(super) fn eval(source: &str, vars: &Vars) -> Result<Value> {
    let mut parser = Parser::new(source, vars)?;
    let value = parser.sum(0)?;
    parser.finish()?;
    Ok(value)
}

pub(super) fn check(source: &str, vars: &Vars) -> Result<bool> {
    let mut parser = Parser::new(source, vars)?;
    let a = parser.sum(0)?;
    let op = ["==", "!=", "<=", ">=", "<", ">"]
        .into_iter()
        .find(|op| parser.take(op))
        .ok_or("expected comparison")?;
    let b = parser.sum(0)?;
    parser.finish()?;
    if matches!(op, "==" | "!=") {
        a.compatible(&b)?;
    }
    Ok(match op {
        "==" => a == b,
        "!=" => a != b,
        "<" => a.compare(&b)?.is_lt(),
        ">" => a.compare(&b)?.is_gt(),
        "<=" => a.compare(&b)?.is_le(),
        ">=" => a.compare(&b)?.is_ge(),
        _ => unreachable!(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbolic_before_specialization() {
        let vars = Vars::from([
            ("x".into(), Value::symbol("x")),
            ("y".into(), Value::symbol("y")),
        ]);
        assert!(check("(x+y)^2 == x*x + 2*y*x + y*y", &vars).unwrap());
        assert!(!check("x*x == x", &vars).unwrap());
        assert_eq!(
            eval("3*x + 2*y - x/3", &vars).unwrap().to_string(),
            "8/3*x + 2*y"
        );
        assert!(check("x-y != y-x", &vars).unwrap());
        for test in ["0 / x", "0*missing", "x + 1 2", "x^33"] {
            assert!(eval(test, &vars).is_err());
        }
        assert!(check("x < y", &vars).is_err());
    }

    #[test]
    fn exact_values_and_refusals() {
        let vars = Vars::new();
        assert!(check("(2/3 + 5/7)^2 == 841/441", &vars).unwrap());
        assert!(check("2/3 - 5/7 == -1/21", &vars).unwrap());
        assert!(check("-2^2 == -4", &vars).unwrap());
        assert!(check("min(-3,-4) <= max(-2/3,1/3)", &vars).unwrap());
        let m = i128::MAX;
        assert!(check(&format!("({m}/3) * (3/{m}) == 1"), &vars).unwrap());
        assert!(check(&format!("-{m}/7 < -{m}/8"), &vars).unwrap());
        for test in [
            "1/0",
            "0^0",
            "3^65",
            "01",
            "0*(1/0)",
            "x",
            "(1",
            "1;1",
            "2^3^4",
            &format!("{m}+1"),
            &format!("{m}*2"),
            &"-".repeat(100),
        ] {
            assert!(eval(test, &vars).is_err());
        }
        for test in ["1=1", "1<2<3", "1 === 1", "1 2", "1>=2 x"] {
            assert!(check(test, &vars).is_err());
        }
    }
}
