//! Cubical chains and the ancestor-locked transfer operator.
use super::{arena, emit, reduced};

fn grades(mode: u64) -> [i64; 5] {
    let mut counts = [0; 5];
    match mode {
        0 => {
            // Coefficients of (2+t)^4, one factor for each free axis.
            counts[0] = 1;
            for axis in 0..4 {
                for j in (1..=axis + 1).rev() {
                    counts[j] = 2 * counts[j] + counts[j - 1];
                }
                counts[0] *= 2;
            }
        }
        1 => {
            for mut state in 0..81 {
                let mut rank = 0;
                for _ in 0..4 {
                    rank += usize::from(state % 3 == 2);
                    state /= 3;
                }
                counts[rank] += 1;
            }
        }
        _ => {
            for word in 0..256 {
                let [n, _, _, grade] = arena::lanes(word, mode);
                if n == 4 {
                    counts[grade as usize] += 1;
                }
            }
        }
    }
    counts
}

// State (v,axis) describes the arrival vertex and the last coordinate
// flipped. The same shell with a different arrival direction is distinct.
fn block(v: usize, axis: usize) -> usize {
    let k = v.count_ones() as usize;
    if v & (1 << axis) != 0 {
        k - 1
    } else {
        4 + k
    }
}
type Quotient = [[i64; 8]; 8];

fn quotient() -> Option<(Quotient, i64, i64)> {
    let mut matrix = [[0; 8]; 8];
    let mut seen = 0u16;
    let (mut visits, mut comparisons) = (0, 0);
    let mut bare = [0; 4];
    for v in 0..16 {
        for last in 0..4 {
            let src = block(v, last);
            let mut hist = [0; 8];
            for edge in 0..4 {
                if edge == last {
                    continue;
                }
                let next = v ^ (1 << edge);
                hist[block(next, edge)] += 1;
                visits += 1;
                // At 0011 the weight into vertex 0001 depends on the last
                // edge. In source/axis numbering these are states 5 and 8.
                if v == 3 && next == 1 {
                    bare[last] += 1;
                }
            }
            if seen & (1 << src) == 0 {
                seen |= 1 << src;
                matrix[src] = hist;
            } else {
                for dest in 0..8 {
                    comparisons += 1;
                    if hist[dest] != matrix[src][dest] {
                        return None;
                    }
                }
            }
        }
    }
    if seen != 255 || bare[1] != 0 || bare[0] != 1 {
        return None;
    }
    Some((matrix, visits, comparisons))
}

// Integer path counts. The directed denominator is 4*3^(h-1) and the
// unrestricted denominator is 4^h. No rounding at intermediate shells.
fn shells(steps: usize, mode: u64, q: &Quotient) -> ([i64; 5], [i64; 5]) {
    let (mut locked, mut free) = ([0; 5], [0; 5]);
    if mode == 1 {
        let mut edges = [0; 64];
        let mut base = [0; 16];
        for axis in 0..4 {
            edges[4 * (1 << axis) + axis] = 1;
        }
        base[0] = 1;
        for t in 0..steps {
            let mut next_base = [0; 16];
            let mut next_edges = [0; 64];
            for v in 0..16 {
                for axis in 0..4 {
                    let w = v ^ (1 << axis);
                    next_base[w] += base[v];
                    if t != 0 {
                        for last in 0..4 {
                            if axis != last {
                                next_edges[4 * w + axis] += edges[4 * v + last];
                            }
                        }
                    }
                }
            }
            base = next_base;
            if t != 0 {
                edges = next_edges;
            }
        }
        for v in 0usize..16 {
            let k = v.count_ones() as usize;
            free[k] += base[v];
            locked[k] += edges[4 * v..4 * v + 4].iter().sum::<i64>();
        }
    } else {
        free[0] = 1;
        for _ in 0..steps {
            let mut next = [0; 5];
            for k in 0..5 {
                if k > 0 {
                    next[k - 1] += free[k] * k as i64;
                }
                if k < 4 {
                    next[k + 1] += free[k] * (4 - k as i64);
                }
            }
            free = next;
        }
        let mut dist = [0; 8];
        dist[0] = 4;
        for _ in 1..steps {
            let mut next = [0; 8];
            for (i, &weight) in dist.iter().enumerate() {
                if mode == 0 {
                    // Algebraic radial recurrence: the incoming edge is
                    // removed from precisely one of the two alternatives.
                    let k = if i < 4 { i + 1 } else { i - 4 };
                    if k < 4 {
                        next[k] += weight * (4 - k - usize::from(i >= 4)) as i64;
                    }
                    if k > 0 {
                        next[k + 3] += weight * (k - usize::from(i < 4)) as i64;
                    }
                } else {
                    for j in 0..8 {
                        next[j] += q[i][j] * weight;
                    }
                }
            }
            dist = next;
        }
        for i in 0..4 {
            locked[i + 1] += dist[i];
            locked[i] += dist[i + 4];
        }
    }
    (locked, free)
}

pub(super) fn cube(steps: usize, mode: u64, out: &mut [i64]) -> usize {
    if mode == 2 && !arena::supported() {
        return 0;
    }
    let g = grades(mode);
    let total = g.iter().sum::<i64>();
    let euler = g[0] - g[1] + g[2] - g[3] + g[4];
    let Some((q, visits, tests)) = quotient() else {
        return 0;
    };
    let (d, f) = shells(steps, mode, &q);
    let (ds, fs) = (d.iter().sum::<i64>(), f.iter().sum::<i64>());
    if ds != 4 * 3i64.pow(steps as u32 - 1) || fs != 4i64.pow(steps as u32) {
        return 0;
    }
    let mut variation = 0;
    for k in 0..5 {
        variation += (d[k] * fs - f[k] * ds).abs();
    }
    let (n, m) = reduced(variation, 2 * ds * fs);
    emit(
        out,
        &[
            g[0],
            g[1],
            g[2],
            g[3],
            g[4],
            total,
            euler,
            2 * g[1],
            q.len() as i64,
            visits,
            tests,
            n,
            m,
            617,
        ],
    )
}

// In a ternary cell code, 0 and 1 name opposite vertices and 2 is a
// free interval. A face inherits (-1)^j in the ordered list of free axes.
fn incidence(cell: usize, axis: usize, side: usize) -> (usize, i64) {
    let stride = 3usize.pow(axis as u32);
    let mut parity = side;
    let mut lower = cell;
    for _ in 0..axis {
        parity += usize::from(lower % 3 == 2);
        lower /= 3;
    }
    (
        cell - (2 - side) * stride,
        if parity % 2 == 0 { -1 } else { 1 },
    )
}

fn boundary_twice(mode: u64) -> (i64, i64) {
    let (mut residual, mut routes) = (0, 0);
    for cell in 0..81 {
        let mut sum = [0i64; 81];
        for i in 0..4 {
            if cell / 3usize.pow(i) % 3 != 2 {
                continue;
            }
            for si in 0..2 {
                let (a, x) = incidence(cell, i as usize, si);
                for j in 0..4 {
                    if a / 3usize.pow(j) % 3 != 2 {
                        continue;
                    }
                    for sj in 0..2 {
                        let (b, y) = incidence(a, j as usize, sj);
                        if mode == 0 {
                            // Directly cancel the two paths in each square.
                            if i >= j {
                                continue;
                            }
                            let (r, u) = incidence(cell, j as usize, sj);
                            let (s, v) = incidence(r, i as usize, si);
                            residual += i64::from(s != b) + (x * y + u * v).abs();
                            routes += 2;
                        } else {
                            // Assemble the signed two-step transition row.
                            sum[b] += x * y;
                            routes += 1;
                        }
                    }
                }
            }
        }
        for coefficient in sum {
            residual += coefficient.abs();
        }
    }
    (residual, routes / 2)
}

pub(super) fn stokes(x: [i64; 4], mode: u64, out: &mut [i64]) -> usize {
    let (residual, pairs) = boundary_twice(mode);
    let energy = x.iter().map(|n| n * n).sum::<i64>();
    if energy == 0 {
        return 0;
    }
    let [a, b, c, d] = x;
    let mut power = [0; 4];
    let cos = [1, 0, -1, 0];
    let sin = [0, -1, 0, 1];
    match mode {
        0 => {
            let odd = (a - c) * (a - c) + (b - d) * (b - d);
            power = [(a + b + c + d).pow(2), odd, (a - b + c - d).pow(2), odd];
        }
        1 => {
            // Spectrum of the cyclic autocorrelation.
            for shift in 0..4 {
                let mut r = 0;
                for i in 0..4 {
                    r += x[i] * x[(i + shift) % 4];
                }
                for k in 0..4 {
                    power[k] += r * cos[k * shift % 4];
                }
            }
        }
        _ => {
            for k in 0..4 {
                let (mut re, mut im) = (0, 0);
                for t in 0..4 {
                    re += x[t] * cos[t * k % 4];
                    im += x[t] * sin[t * k % 4];
                }
                power[k] = re * re + im * im;
            }
        }
    }
    if power.iter().sum::<i64>() != 4 * energy || residual != 0 {
        return 0;
    }
    let mut result = [0; 14];
    result[0] = residual;
    result[1] = pairs;
    for k in 0..4 {
        (result[2 + 2 * k], result[3 + 2 * k]) = reduced(power[k], 4 * energy);
    }
    if mode == 2 && !arena::supported() {
        return 0;
    }
    let [count, p, m, _] = arena::lanes(1 | (2 << 2), mode);
    // Signed zero with both branches seated remains an occupied pair.
    result[10..].copy_from_slice(&[p, m, p - m, count]);
    emit(out, &result)
}

// A grade-k basis cell can be placed on the first k axes by symmetry.
// For a carried boundary, assemble the signed coefficients before
// counting occupied faces. Coincident opposite faces have no children.
pub fn rim(grade: i64, prior: i64) -> Option<[i64; 3]> {
    if !(0..=4).contains(&grade) || !(0..=4).contains(&prior) {
        return None;
    }
    let k = if prior != 0 { prior } else { grade } as usize;
    let cell = 3usize.pow(k as u32) - 1;
    let mut terms = [0i64; 81];
    for i in 0..k {
        for side in 0..2 {
            let (face, s) = incidence(cell, i, side);
            if prior == 0 {
                terms[face] += s;
            } else {
                for j in 0..k {
                    if j == i {
                        continue;
                    }
                    for other in 0..2 {
                        let (edge, t) = incidence(face, j, other);
                        terms[edge] += s * t;
                    }
                }
            }
        }
    }
    let mut p = 0;
    let mut m = 0;
    for weight in terms {
        p += weight.max(0);
        m += (-weight).max(0);
    }
    Some([p, m, if p + m == 0 { 0 } else { grade - 1 }])
}
