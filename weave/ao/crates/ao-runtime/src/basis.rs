//! Manual II structural readings in (3:3, 3:4, 1:2) order.
//!
//! See rpoyau/aod-manual-volume-2@50efa308, manual2/dec/calculus.dec
//! 417–448 and 599–640. These are static values on proposed supports.
//! No result of this module authorizes a cut, fold or shed continuation.

const BASIS: [(u32, u128); 3] = [(3, 3), (3, 4), (1, 2)];
const C3: u128 = 3;
const C6: u64 = 6;

fn supports() -> [u128; 3] {
    // Fixed small basis. Only multiplicities and width come from the caller.
    BASIS.map(|(p, q)| q.pow(p) + q)
}

pub fn durations() -> [u128; 3] {
    supports().map(|branch| 2 * branch + 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measure {
    pub branch: u128,
    /// One common hinge on the proposed, nonempty aggregate. A certified
    /// fusion tree must supply its own hinges and realized duration.
    pub rd: u128,
    /// Componentwise clipped support and overhang, weighted by p + q.
    pub p_sup: u128,
    pub q_sup: u128,
    /// Same componentwise split at ternary fibre weight. No phase bias,
    /// orientation, coupling or live pressure is inferred from this reading.
    pub p3: u128,
    pub q3: u128,
    /// Single-centre neutral C6 reference only. The caller must select an
    /// actual single-centre proposal before interpreting this comparison.
    pub c6_delta: Option<i128>,
}

fn dot(terms: [u128; 3], factors: [u128; 3]) -> Result<u128, String> {
    terms
        .into_iter()
        .zip(factors)
        .try_fold(0u128, |sum, (n, f)| {
            n.checked_mul(f)
                .and_then(|x| sum.checked_add(x))
                .ok_or_else(|| "structural inventory burden overflow".to_owned())
        })
}

pub fn measure(terms: [u128; 3], width: u64) -> Result<Measure, String> {
    if width == 0 {
        return Err("empty structural window".into());
    }
    let branch = dot(terms, supports())?;
    let rd = branch
        .checked_mul(2)
        .and_then(|x| x.checked_add(u128::from(branch != 0)))
        .ok_or("single-hinge duration overflow")?;
    let limits = durations();
    let clipped = limits.map(|d| d.min(width.into()));
    let pending = limits.map(|d| d.saturating_sub(width.into()));
    // Every primitive coefficient is bounded by (p+q)·RD on the fixed basis.
    let support = |amount: [u128; 3]| -> [u128; 3] {
        std::array::from_fn(|i| (u128::from(BASIS[i].0) + BASIS[i].1) * amount[i])
    };
    let immediate = support(clipped);
    let [n33, n34, n12] = terms;
    let c6_delta = if width == C6 && n33 == n12 && (1..=u128::from(C6)).contains(&n33) {
        let drop = immediate[1]
            .checked_sub(immediate[0])
            .ok_or("invalid C6 support ordering")?;
        let gate = C3 * clipped[2];
        let excess = drop
            .checked_mul(n34.saturating_sub(n33))
            .ok_or("C6 pressure overflow")?;
        // When all seats are taken the blocked-dwell term cancels the
        // reference gate exactly. Subtract only for an available gate.
        let cost = if n33 < u128::from(C6) { gate } else { 0 };
        Some(
            i128::try_from(excess).map_err(|_| "C6 residual overflow")?
                - i128::try_from(cost).map_err(|_| "C6 gate overflow")?,
        )
    } else {
        None
    };
    Ok(Measure {
        branch,
        rd,
        p_sup: dot(terms, immediate)?,
        q_sup: dot(terms, support(pending))?,
        p3: dot(terms, clipped.map(|x| C3 * x))?,
        q3: dot(terms, pending.map(|x| C3 * x))?,
        c6_delta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_individual_loops_before_adding_their_burdens() {
        assert_eq!(durations(), [61, 137, 9]);
        assert_eq!(
            measure([1, 0, 1], 6).unwrap(),
            Measure {
                branch: 34,
                rd: 69,
                p_sup: 54,
                q_sup: 339,
                p3: 36,
                q3: 174,
                c6_delta: Some(-18)
            }
        );
        assert_eq!(
            measure([1, 1, 1], 6).unwrap(),
            Measure {
                branch: 102,
                rd: 205,
                p_sup: 96,
                q_sup: 1256,
                p3: 54,
                q3: 567,
                c6_delta: Some(-18)
            }
        );
        let e = measure([0, 0, 1], 7).unwrap();
        assert_eq!((e.p3, e.q3, e.rd), (21, 6, 9));
    }

    #[test]
    fn c6_reference_requires_a_compatible_neutral_proposal() {
        for (n, delta) in [
            ([1, 2, 1], Some(-12)),
            ([1, 4, 1], Some(0)),
            ([1, 5, 1], Some(6)),
            ([6, 6, 6], Some(0)),
            ([6, 7, 6], Some(6)),
            ([7, 7, 7], None),
            ([1, 0, 0], None),
            ([0, 2, 0], None),
        ] {
            assert_eq!(measure(n, 6).unwrap().c6_delta, delta);
            assert!(measure(n, 8).unwrap().c6_delta.is_none());
        }
    }

    #[test]
    fn arbitrary_width_conserves_each_weighting_separately() {
        let x = [3, 4, 5];
        for width in [1, 6, 9, 14, 61, 90, 137, u64::MAX] {
            let m = measure(x, width).unwrap();
            assert_eq!(m.p_sup + m.q_sup, 3 * 6 * 61 + 4 * 7 * 137 + 5 * 3 * 9);
            assert_eq!(m.p3 + m.q3, 3 * (3 * 61 + 4 * 137 + 5 * 9));
        }
    }

    #[test]
    fn empty_inventory_does_not_create_a_hinge_and_overflow_fails_closed() {
        let empty = measure([0; 3], 6).unwrap();
        assert_eq!((empty.branch, empty.rd, empty.c6_delta), (0, 0, None));
        assert!(measure([1; 3], 0).is_err());
        assert!(measure([u128::MAX; 3], 6).is_err());
        assert!(measure([u128::MAX / 100, 0, 0], 6).is_err());
    }
}
