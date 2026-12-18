//! Fixed-storage exact arithmetic for the runtime. Public fractions have i128
//! components. Temporary products may be wider, even when the answer fits.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArithmeticError {
    DivisionByZero,
    Overflow,
}

use ArithmeticError::{DivisionByZero, Overflow};

/// Reduced fraction with a strictly positive denominator. The try_* entry
/// points return an error if the *reduced* components cannot be represented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactFrac {
    pub num: i128,
    pub den: i128,
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl ExactFrac {
    pub const ZERO: Self = Self { num: 0, den: 1 };

    pub const fn from_int(n: i128) -> Self {
        Self { num: n, den: 1 }
    }

    fn reduced(
        negative: bool,
        magnitude: u128,
        denominator: u128,
    ) -> Result<Self, ArithmeticError> {
        let den = i128::try_from(denominator).map_err(|_| Overflow)?;
        let num = if negative && magnitude == i128::MIN.unsigned_abs() {
            i128::MIN
        } else {
            let n = i128::try_from(magnitude).map_err(|_| Overflow)?;
            if negative {
                -n
            } else {
                n
            }
        };
        Ok(Self { num, den })
    }

    pub fn try_new(num: i128, den: i128) -> Result<Self, ArithmeticError> {
        if den == 0 {
            return Err(DivisionByZero);
        }
        let (n, d) = (num.unsigned_abs(), den.unsigned_abs());
        let g = gcd(n, d);
        Self::reduced((num < 0) ^ (den < 0), n / g, d / g)
    }

    pub fn try_neg(self) -> Result<Self, ArithmeticError> {
        let v = Self::try_new(self.num, self.den)?;
        Ok(Self {
            num: v.num.checked_neg().ok_or(Overflow)?,
            den: v.den,
        })
    }

    pub fn try_div_int(self, divisor: i128) -> Result<Self, ArithmeticError> {
        if divisor == 0 {
            return Err(DivisionByZero);
        }
        let v = Self::try_new(self.num, self.den)?;
        let (n, d) = (v.num.unsigned_abs(), divisor.unsigned_abs());
        let g = gcd(n, d);
        let den = (v.den as u128).checked_mul(d / g).ok_or(Overflow)?;
        Self::reduced((v.num < 0) ^ (divisor < 0), n / g, den)
    }

    pub fn try_add(self, rhs: Self) -> Result<Self, ArithmeticError> {
        let l = Self::try_new(self.num, self.den)?;
        let r = Self::try_new(rhs.num, rhs.den)?;
        let g = gcd(l.den as u128, r.den as u128) as i128;
        let (a, b) = (l.den / g, r.den / g);
        // The common numerator l.num*b + r.num*a is coprime to a*b.
        // Only g can cancel. An overflow of a*b is already conclusive.
        let base = a.checked_mul(b).ok_or(Overflow)?;
        let num = Scratch::new(l.num)
            .times(b)
            .plus(Scratch::new(r.num).times(a));
        num.reduce(base, g)
    }

    // Compatibility wrappers. New dynamic callers can propagate typed errors.
    pub fn new(num: i128, den: i128) -> Self {
        Self::try_new(num, den).expect("invalid or unrepresentable fraction")
    }
    pub fn neg(self) -> Self {
        self.try_neg().expect("unrepresentable negation")
    }
    pub fn div_int(self, divisor: i128) -> Self {
        self.try_div_int(divisor)
            .expect("invalid or unrepresentable quotient")
    }
    pub fn add(self, rhs: Self) -> Self {
        self.try_add(rhs).expect("unrepresentable sum")
    }
}

/// J' = ((p-1)n + (A + g r)d) / (p d), where J = n/d. Cancelling
/// gcd(p-1,d) first leaves only p as a possible common factor. Preserve
/// the upstream period floor; sessions validate their declared period.
pub fn try_step_flow_rebalance(
    j_k: ExactFrac,
    a_k: i128,
    gain_g: i128,
    r_e_retained: i128,
    period_p: i128,
) -> Result<ExactFrac, ArithmeticError> {
    let j = ExactFrac::try_new(j_k.num, j_k.den)?;
    let p = period_p.max(1);
    let k = gcd((p - 1) as u128, j.den as u128) as i128;
    let (factor, base) = ((p - 1) / k, j.den / k);
    let drive = Scratch::new(gain_g)
        .times(r_e_retained)
        .plus(Scratch::new(a_k));
    let num = drive.times(base).plus(Scratch::new(j.num).times(factor));
    num.reduce(base, p)
}

/// Compatibility wrapper for callers that require a representable result.
pub fn step_flow_rebalance(
    j_k: ExactFrac,
    a_k: i128,
    gain_g: i128,
    r_e_retained: i128,
    period_p: i128,
) -> ExactFrac {
    try_step_flow_rebalance(j_k, a_k, gain_g, r_e_retained, period_p)
        .expect("unrepresentable rebalance result")
}

// The widest expression above contains one product of three i128 inputs
// plus two products of two. Its magnitude is below 2^382. Three big-endian
// limbs suffice and no dynamic storage or unbounded precision is required.
struct Scratch {
    negative: bool,
    limbs: [u128; 3],
}
impl Scratch {
    fn new(n: i128) -> Self {
        Self {
            negative: n < 0,
            limbs: [0, 0, n.unsigned_abs()],
        }
    }

    fn times(mut self, n: i128) -> Self {
        self.negative ^= n < 0;
        let mut carry = 0;
        for x in self.limbs.iter_mut().rev() {
            (*x, carry) = x.carrying_mul(n.unsigned_abs(), carry);
        }
        assert_eq!(carry, 0, "unexpected intermediate width");
        self
    }

    fn plus(mut self, mut rhs: Self) -> Self {
        if self.limbs < rhs.limbs {
            std::mem::swap(&mut self, &mut rhs);
        }
        let mut carry = false;
        for (x, y) in self.limbs.iter_mut().zip(rhs.limbs).rev() {
            (*x, carry) = if self.negative == rhs.negative {
                x.carrying_add(y, carry)
            } else {
                x.borrowing_sub(y, carry)
            };
        }
        assert!(!carry, "unexpected intermediate width");
        self
    }

    // Divisors here are positive i128 denominators. Each running
    // remainder is strictly less than 2^127, so one left shift fits.
    fn div_rem(&self, d: u128) -> ([u128; 3], u128) {
        debug_assert!((1..=i128::MAX as u128).contains(&d));
        let mut q = [0; 3];
        let mut rem = 0;
        for (x, y) in self.limbs.into_iter().zip(&mut q) {
            if rem == 0 {
                *y = x / d;
                rem = x % d;
                continue;
            }
            for bit in (0..128).rev() {
                rem = (rem << 1) | ((x >> bit) & 1);
                if rem >= d {
                    rem -= d;
                    *y |= 1u128 << bit;
                }
            }
        }
        (q, rem)
    }

    fn reduce(self, base: i128, cancellable: i128) -> Result<ExactFrac, ArithmeticError> {
        let factor = cancellable as u128;
        let g = gcd(factor, self.div_rem(factor).1);
        let den = (base as u128).checked_mul(factor / g).ok_or(Overflow)?;
        let ([0, 0, n], 0) = self.div_rem(g) else {
            return Err(Overflow);
        };
        ExactFrac::reduced(self.negative, n, den)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_cancel_before_narrowing() {
        let min = i128::MIN;
        let max = i128::MAX;
        let one = ExactFrac::from_int(1);
        assert_eq!(ExactFrac::try_new(1, 0), Err(DivisionByZero));
        assert_eq!(ExactFrac::try_new(min, min), Ok(one));
        assert_eq!(ExactFrac::try_new(min, -1), Err(Overflow));
        assert_eq!(ExactFrac::try_new(1, min), Err(Overflow));
        assert_eq!(ExactFrac::try_new(0, min), Ok(ExactFrac::ZERO));
        assert_eq!(ExactFrac::from_int(min).try_neg(), Err(Overflow));
        assert_eq!(ExactFrac::from_int(min).try_div_int(min), Ok(one));
        assert_eq!(one.try_div_int(0), Err(DivisionByZero));
        assert_eq!(
            ExactFrac::new(2, max).try_div_int(-2),
            Ok(ExactFrac::new(-1, max))
        );
        assert_eq!(ExactFrac::from_int(max).try_add(one), Err(Overflow));
        assert_eq!(ExactFrac::new(1, max).try_div_int(2), Err(Overflow));
    }

    #[test]
    fn wide_addition_preserves_cancellation() {
        let g = 1i128 << 122;
        let m = i128::MAX;
        let a = ExactFrac::new(m, 3 * g);
        let b = ExactFrac::new(-m, 2 * g);
        // The two intermediate scaled numerators are 2m and -3m.
        assert_eq!(a.try_add(b), Ok(ExactFrac::new(-m, 6 * g)));
        assert_eq!(b.try_add(a), a.try_add(b));
        assert_eq!(a.try_add(a.neg()), Ok(ExactFrac::ZERO));
    }

    #[test]
    fn fused_flow_cancels_large_drive_and_checks_result() {
        let m = i128::MAX;
        assert_eq!(
            try_step_flow_rebalance(ExactFrac::ZERO, 0, m, m, m),
            Ok(ExactFrac::from_int(m))
        );
        assert_eq!(
            try_step_flow_rebalance(ExactFrac::from_int(-m), -m, m, m, m),
            Ok(ExactFrac::ZERO)
        );
        assert_eq!(
            try_step_flow_rebalance(ExactFrac::from_int(i128::MIN), 0, 0, 0, 1),
            Ok(ExactFrac::ZERO)
        );
        assert_eq!(
            try_step_flow_rebalance(ExactFrac::new(m - 1, m), m, i128::MIN, i128::MIN, m),
            Err(Overflow)
        );
    }

    #[test]
    fn recurrence_matches_closed_form_until_the_fraction_is_out_of_range() {
        // Fixture 08 with injection disabled and raw input equal to window.
        // A + gain * residual = 10. The closed form is 10(1 - (2/3)^k).
        let mut current = ExactFrac::ZERO;
        for k in 1.. {
            let next = try_step_flow_rebalance(current, 6, 2, 2, 3);
            let d = 3i128.checked_pow(k).unwrap();
            let Some(n) = (d - 2i128.pow(k)).checked_mul(10) else {
                assert_eq!(next, Err(Overflow));
                break;
            };
            assert_eq!(next, Ok(ExactFrac { num: n, den: d }), "prefix {k}");
            current = next.unwrap();
        }
    }
}
