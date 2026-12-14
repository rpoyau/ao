//! Total window partition. Inputs are branch counts, open crossings,
//! certified lineages, positive width and the closure grant, in that order.
use super::{emit, reduced};

pub(super) fn classify(row: [i64; 6], mode: u64, out: &mut [i64]) -> usize {
    let [p, m, o, f, w, cap] = row;
    if w == 0 || row.iter().any(|&n| !(0..=u32::MAX as i64).contains(&n)) {
        return 0;
    }
    let active = p + m;
    let rho = active.min(w);
    let pressure = 3 * rho;
    let pending = 3 * (active - rho);
    let paid = (pressure - cap).max(0);
    let (num, den) = reduced(p - m, w);
    let regime = match mode {
        0 => {
            // Check disjointness before selecting a branch.
            let admitted = pending == 0 && pressure <= cap;
            let predicates = [
                admitted && active == 0 && o == 0,
                admitted && ((active == 0 && o > 0) || (active > 0 && p != m && f == 0)),
                admitted && active > 0 && p == m,
                admitted && active > 0 && p != m && f >= 1,
                pressure > cap || pending > 0,
            ];
            if predicates.iter().filter(|&&x| x).count() != 1 {
                return 0;
            }
            predicates.iter().position(|&v| v).unwrap_or(5) as i64 + 1
        }
        1 => {
            // State bits encode overgrant, occupancy, sign, return and flash.
            let state = (u8::from(active > w || 3 * active > cap) << 4)
                | (u8::from(active != 0) << 3)
                | (u8::from(p != m) << 2)
                | (u8::from(f != 0) << 1)
                | u8::from(o != 0);
            match state {
                16.. => 5,
                0..=7 => 1 + (state & 1) as i64,
                8..=11 => 3,
                12..=13 => 2,
                _ => 4,
            }
        }
        _ => {
            if pending | paid != 0 {
                5
            } else if active == 0 {
                1 + i64::from(o > 0)
            } else if p == m {
                3
            } else if f == 0 {
                2
            } else {
                4
            }
        }
    };
    let coupled = regime == 3 || regime == 4 || (regime == 5 && f > 0);
    let shedded = regime == 2 || regime == 5 || o > 0;
    emit(
        out,
        &[
            regime,
            rho,
            pressure,
            pending,
            paid,
            num,
            den,
            shedded as i64,
            coupled as i64,
        ],
    )
}

// Additional boundary inputs. Numerical outcomes are computed afresh.
const BOUNDS: [[i64; 6]; 16] = [
    [0, 0, 0, 0, 6, 18],
    [0, 0, 31, 0, 50, 18],
    [4, 1, 0, 0, 6, 18],
    [3, 3, 0, 0, 6, 18],
    [3, 3, 1, 0, 6, 18],
    [4, 2, 0, 1, 6, 18],
    [2, 4, 1, 1, 6, 18],
    [4, 5, 0, 1, 6, 18],
    [5, 4, 0, 1, 6, 18],
    [4, 4, 0, 1, 8, 18],
    [8, 3, 0, 1, 8, 18],
    [4, 5, 0, 0, 9, 27],
    [1, 1, 0, 1, 6, 18],
    [1, 0, 0, 0, 1, 0],
    [2, 2, 0, 0, 6, 18],
    [5, 3, 0, 2, 8, 25],
];

pub(super) fn point(i: usize, mode: u64, out: &mut [i64]) -> usize {
    if out.len() < 15 || i >= 56 {
        return 0;
    }
    let input = if i < 40 {
        let p = (i % 10) as i64;
        [p, 9 - p, 0, 0, [2, 4, 6, 9][i / 10], 18]
    } else {
        BOUNDS[i - 40]
    };
    out[..6].copy_from_slice(&input);
    if classify(input, mode, &mut out[6..]) != 9 {
        0
    } else {
        15
    }
}

pub(super) fn reference(mode: u64, out: &mut [i64]) -> usize {
    let mut row = [0; 15];
    let mut histogram = [0i64; 5];
    let (mut fiber, mut boundary) = (0, 0);
    let mut mask = 0u64;
    for i in 0..40 + BOUNDS.len() {
        if point(i, mode, &mut row) != 15 {
            return 0;
        }
        histogram[row[6] as usize - 1] += 1;
        if i < 40 {
            let bit = (i / 10) * 10 + row[0] as usize;
            if row[0] + row[1] != 9
                || row[6] != 5
                || row[13] != 1
                || row[14] != 0
                || (row[9] == 0) == (row[10] == 0)
                || mask & (1 << bit) != 0
                || row[11] * row[4] != (2 * row[0] - 9) * row[12]
            {
                return 0;
            }
            mask |= 1 << bit;
            fiber += 1;
        } else {
            boundary += 1;
        }
    }
    if mask != (1u64 << 40) - 1 {
        return 0;
    }

    // Input observables are the frozen pre-shed projections: no signs
    // inferred from scalar participation, no new return from a flash.
    let mut duad = [0; 9];
    let mut sensor = [0; 9];
    let mut seat = [0; 9];
    if classify(BOUNDS[14], mode, &mut duad) != 9
        || duad[0] != 3
        || duad[5] != 0
        || classify(BOUNDS[1], mode, &mut sensor) != 9
        || sensor[0] != 2
        || classify(BOUNDS[12], mode, &mut seat) != 9
        || seat[0] != 3
    {
        return 0;
    }
    let (burden, grant) = ((37, 50), (11, 20));
    let residual = reduced(burden.0 * grant.1 - grant.0 * burden.1, burden.1 * grant.1);
    let share = reduced(BOUNDS[1][2], BOUNDS[1][4]);
    let outward = reduced(residual.0 * share.0, residual.1 * share.1);
    let local = reduced(residual.0 * (share.1 - share.0), residual.1 * share.1);
    if outward != (589, 5000) || local != (361, 5000) {
        return 0;
    }

    // RC-032 wire crossings in (51,55] are signed measurements. Project
    // opposite interface orientations and integrate the delay at each cut.
    let wire = [4i64, 0, 4, 5];
    let (mut pos, mut neg, mut delayed) = (0, 0, 0);
    for x in wire {
        pos += x;
        neg -= x;
        delayed += x;
        if pos + neg != 0 || delayed != pos {
            return 0;
        }
    }
    // Only a completed regular pair before the next cut seats a Duad.
    let returns = [16, 26, 36];
    let late = [16, 26, 37];
    let span = |a: [i64; 3]| [a[1] - a[0], a[2] - a[1]];
    let [l, r] = span(returns);
    let [ll, lr] = span(late);
    let t = returns[2] + 1;
    if l != r || ll == lr || late[2] != t {
        return 0;
    }
    let bips = returns.len() as i64 - 1;
    let standing = t - 12 - 1; // interior cuts of (12,37]
    emit(
        out,
        &[
            fiber,
            boundary,
            histogram[0],
            histogram[1],
            histogram[2],
            histogram[3],
            histogram[4],
            burden.0,
            burden.1,
            residual.0,
            residual.1,
            BOUNDS[14][3],
            share.0,
            share.1,
            BOUNDS[1][3],
            pos,
            neg,
            pos + neg,
            delayed,
            t,
            l,
            r,
            ll,
            lr,
            bips,
            standing,
            seat[5],
        ],
    )
}
