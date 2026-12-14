//! Exact, allocation-free projections shared with the freestanding AOT image.
//! 0 = algebra, 1 = transition counts, 2 = native. Outputs are signed words.
//! A zero length refuses invalid arity, out-of-domain data or broken invariants.
#[path = "kernel/arena.rs"]
mod arena;
#[path = "kernel/store.rs"]
mod store;
#[path = "kernel/topology.rs"]
mod topology;
#[path = "kernel/windows.rs"]
mod windows;

pub use arena::{trits, Dps};
pub use store::Relations;
pub use topology::rim;

fn reduced(n: i64, d: i64) -> (i64, i64) {
    let (mut a, mut b) = (n.abs(), d);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    (n / a, d / a)
}

fn emit(out: &mut [i64], values: &[i64]) -> usize {
    if values.len() > out.len() {
        return 0;
    }
    out[..values.len()].copy_from_slice(values);
    values.len()
}

pub fn project(id: u64, mode: u64, args: &[i64], out: &mut [i64]) -> usize {
    if mode > 2 {
        return 0;
    }
    match (id, args) {
        (1, []) => topology::cube(4, mode, out),
        (1, [h @ 1..=12]) => topology::cube(*h as usize, mode, out),
        (2, []) => topology::stokes([1, 0, -1, 0], mode, out),
        (2, [a, b, c, d]) if args.iter().all(|&a| (-1000000..=1000000).contains(&a)) => {
            topology::stokes([*a, *b, *c, *d], mode, out)
        }
        (3, [p, m, o, f, w, c]) => windows::classify([*p, *m, *o, *f, *w, *c], mode, out),
        (4, []) => windows::reference(mode, out),
        (5, []) => arena::dimer(256, 128, 128, mode, out),
        (5, [cuts, centers, capacity])
            if (1..=65536).contains(cuts)
                && (1..=128).contains(centers)
                && (1..=128).contains(capacity) =>
        {
            arena::dimer(
                *cuts as usize,
                *centers as usize,
                *capacity as usize,
                mode,
                out,
            )
        }
        (6, [bits]) if *bits >= 0 && (mode != 2 || arena::supported()) => {
            emit(out, &arena::lanes(*bits as u64, mode))
        }
        (7, [i @ 0..=55]) => windows::point(*i as usize, mode, out),
        (8, []) => arena::audit(out),
        (9, [s, m @ 0..=39]) => {
            // A base-three numerator at scale m represents s/3^m.
            // Keep an exact integer pair even at the deepest scale.
            let (mut s, mut scale) = (*s, *m);
            if mode == 1 {
                let mut step = 0;
                while step < *m && s.rem_euclid(3) == 0 {
                    s = s.div_euclid(3);
                    step += 1;
                }
                scale -= step;
            } else {
                while scale > 0 && s % 3 == 0 {
                    s /= 3;
                    scale -= 1;
                }
            }
            emit(out, &[s, scale])
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn equal(id: u64, args: &[i64]) -> [i64; 32] {
        let mut a = [0; 32];
        let n = project(id, 0, args, &mut a);
        assert!(n != 0);
        for mode in 1..=2 {
            let mut b = [0; 32];
            assert_eq!(project(id, mode, args, &mut b), n);
            assert_eq!(a, b);
        }
        a
    }
    #[test]
    fn projections_cover_lumped_and_unlumped_walks() {
        for t in 1..=12 {
            let r = equal(1, &[t]);
            assert_eq!(&r[..9], &[16, 32, 24, 8, 1, 81, 1, 64, 8]);
            assert!(r[9] <= 216 && r[10] <= 512);
            if t == 4 {
                assert_eq!(&r[11..14], &[37, 288, 617]);
            }
        }
        assert_eq!(
            &equal(2, &[])[..14],
            &[0, 216, 0, 1, 1, 2, 0, 1, 1, 2, 1, 1, 0, 2]
        );
        for x in -6..=6 {
            equal(2, &[x, -3, 4, x * x]);
        }
        for grade in 1..=4 {
            assert_eq!(rim(grade, 0), Some([grade, grade, grade - 1]));
            assert_eq!(rim(grade - 1, grade), Some([0; 3]));
        }
        assert_eq!(&equal(8, &[])[..5], &[64, 64, 13, 608, 4]);
        assert_eq!(&equal(9, &[-12, 3])[..2], &[-4, 2]);
        assert_eq!(&equal(9, &[0, 39])[..2], &[0, 0]);
    }
    #[test]
    fn windows_match_direct_and_indexed_engines() {
        for i in 0..56 {
            let p = equal(7, &[i]);
            let result = equal(3, &p[..6]);
            assert_eq!(&p[6..15], &result[..9]);
            if i < 40 {
                assert_eq!(p[4], [2, 4, 6, 9][i as usize / 10]);
                assert_eq!(p[0] + p[1], 9);
                assert_eq!(p[6], 5);
                assert_eq!(p[8] + p[9], 27);
            }
        }
        assert_eq!(&equal(4, &[])[..7], &[40, 16, 1, 3, 4, 3, 45]);
        for p in 0..=6 {
            for m in 0..=6 {
                for f in 0..=1 {
                    for o in 0..=1 {
                        for c in [0, 17, 18, 19, 36] {
                            equal(3, &[p, m, o, f, 6, c]);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn reject_out_of_range_data_without_partial_results() {
        let mut out = [41; 32];
        for (id, args) in [
            (1, &[13][..]),
            (2, &[0, 0, 0, 0]),
            (3, &[0, 0, 0, 0, 0, 18]),
            (5, &[6, 1, 129]),
            (5, &[1, 0, 64]),
            (6, &[-1]),
            (7, &[56]),
            (9, &[2, 40]),
        ] {
            assert_eq!(project(id, 2, args, &mut out), 0);
            assert_eq!(out, [41; 32]);
        }
    }
}
