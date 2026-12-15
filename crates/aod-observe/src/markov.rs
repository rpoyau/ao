//! Emergent cross-octave Markov quotient (G, P) over deterministic 64-state `(v, e_in)`
//! `Q4` walks preserving incoming `E4` ancestry (Gate 617, TV = 37/288), plus exact
//! branchless `3 -> 2` dwell-block hinge slide rational projection.

use afc_core::{BoundaryAdmissibility, DirectedQ4State, Q4Axis, Q4Vertex};

use crate::rational::Rational;

/// Exact rational projection of post-hinge continuations `[-eps, 0_D, +eps]`
/// driven purely by `BoundaryAdmissibility::post_hinge_masked_weights()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HingeSlideProjection {
    pub adm_dwell: u8,
    pub raw_masked_weights: [u32; 3],
    pub total_weight: u32,
    pub probs: [Rational; 3], // [-eps, 0_D, +eps]
    pub active_branches: usize,
}

pub fn evaluate_hinge_slide(adm: &BoundaryAdmissibility) -> Option<HingeSlideProjection> {
    let w = adm.post_hinge_masked_weights();
    let total = w[0] + w[1] + w[2];
    if total == 0 {
        return None;
    }
    let probs = [
        Rational::new(w[0] as i128, total as i128),
        Rational::new(w[1] as i128, total as i128),
        Rational::new(w[2] as i128, total as i128),
    ];
    let active_branches = w.iter().filter(|&&x| x > 0).count();
    Some(HingeSlideProjection {
        adm_dwell: adm.adm_dwell,
        raw_masked_weights: w,
        total_weight: total,
        probs,
        active_branches,
    })
}

/// Fail-closed witness proving premature bare-vertex merge at `0011` violates lumpability
/// (Gate 617).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate617Witness {
    pub gate: u16,
    pub vertex_bits: u8,
    pub state_a_index: usize,
    pub state_b_index: usize,
    pub prob_to_shell1_a: Rational,
    pub prob_to_shell1_b: Rational,
    pub prob_to_v0001_a: Rational,
    pub prob_to_v0001_b: Rational,
    pub bare_vertex_merge_falsified: bool,
}

/// Complete emergent cross-octave Markov quotient audit over deterministic Layer-0 `Q4` walks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkovQuotientReport {
    pub directed_states: usize,
    pub radial_blocks: usize,
    pub edge_visits: usize,
    pub block_comparisons: usize,
    pub lumpable_exact: bool,
    pub steps: usize,
    pub directed_shell_counts: [i128; 5],
    pub unrestricted_shell_counts: [i128; 5],
    pub tv_distance: Rational,
    pub gate_617: Gate617Witness,
}

/// Exact radial bisimulation block preserving incoming `E4` ancestry.
///
/// For state `(v, incoming)`:
/// - If bit `incoming` is `1` in `v` (arrived outward from shell `k - 1` to `k`): block `k - 1` (`0..4`).
/// - If bit `incoming` is `0` in `v` (arrived inward from shell `k + 1` to `k`): block `4 + k` (`4..8`).
#[inline]
pub fn radial_block(state: DirectedQ4State) -> usize {
    let v = state.vertex.bits() as usize;
    let k = state.vertex.hamming_weight() as usize;
    let axis = state.incoming.index();
    if (v & (1 << axis)) != 0 {
        k - 1
    } else {
        4 + k
    }
}

/// Derive the exact rational Markov quotient `(G, P)` purely from deterministic Layer-0
/// `DirectedQ4State` transitions (`afc-core`), verifying 64 -> 8 lumpability in 192 visits
/// and 448 comparisons, exact `TV = 37/288` at 4 steps, and Gate 617 falsification at `0011`.
pub fn audit_emergent_markov_q4(steps: usize) -> MarkovQuotientReport {
    let mut matrix = [[0i128; 8]; 8];
    let mut seen = 0u16;
    let mut visits = 0usize;
    let mut comparisons = 0usize;
    let mut lumpable_exact = true;

    for idx in 0..64usize {
        let st = DirectedQ4State::from_index(idx).unwrap();
        let src_block = radial_block(st);
        let mut hist = [0i128; 8];
        for succ in st.non_backtracking_successors() {
            hist[radial_block(succ)] += 1;
            visits += 1;
        }
        if (seen & (1 << src_block)) == 0 {
            seen |= 1 << src_block;
            matrix[src_block] = hist;
        } else {
            for dest in 0..8usize {
                comparisons += 1;
                if hist[dest] != matrix[src_block][dest] {
                    lumpable_exact = false;
                }
            }
        }
    }
    if seen != 0xFF {
        lumpable_exact = false;
    }

    // Exact deterministic path enumeration for `steps` transitions from origin `0000`:
    // 1. Ancestor-locked directed walks (64-state fiber, denominator 4 * 3^(steps - 1))
    // 2. Unrestricted bare-vertex walks (16-vertex graph, denominator 4^steps)
    let mut edges = [0i128; 64];
    let mut base = [0i128; 16];
    for ax in Q4Axis::ALL {
        let v1 = Q4Vertex::ORIGIN.step(ax);
        let st = DirectedQ4State::new(v1, ax);
        edges[st.index()] = 1;
    }
    base[0] = 1;

    for t in 0..steps {
        let mut next_base = [0i128; 16];
        let mut next_edges = [0i128; 64];
        for v_bits in 0..16u8 {
            let v = Q4Vertex::from_bits(v_bits).unwrap();
            for ax in Q4Axis::ALL {
                let w = v.step(ax);
                next_base[w.bits() as usize] += base[v_bits as usize];
            }
        }
        base = next_base;

        if t > 0 {
            for idx in 0..64usize {
                let count = edges[idx];
                if count == 0 {
                    continue;
                }
                let st = DirectedQ4State::from_index(idx).unwrap();
                for succ in st.non_backtracking_successors() {
                    next_edges[succ.index()] += count;
                }
            }
            edges = next_edges;
        }
    }

    let mut directed_shells = [0i128; 5];
    let mut unrestricted_shells = [0i128; 5];
    for v_bits in 0..16u8 {
        let v = Q4Vertex::from_bits(v_bits).unwrap();
        let k = v.hamming_weight() as usize;
        unrestricted_shells[k] += base[v_bits as usize];
        for a in 0..4usize {
            directed_shells[k] += edges[(v_bits as usize) * 4 + a];
        }
    }

    let ds: i128 = directed_shells.iter().sum();
    let fs: i128 = unrestricted_shells.iter().sum();
    let mut variation = 0i128;
    for k in 0..5usize {
        variation += (directed_shells[k] * fs - unrestricted_shells[k] * ds).abs();
    }
    let tv_distance = Rational::new(variation, 2 * ds * fs);

    // Gate 617: Premature bare-vertex merge at vertex 0011 (bits = 3).
    // Compare state_a = (0011, E4) (arrived inward from 1011 -> shell 3 -> 2; 2/3 to shell 1)
    // vs      state_b = (0011, E1) (arrived outward from 0010 -> shell 1 -> 2; 1/3 to shell 1)
    // AND compare transition mass specifically into vertex 0001:
    //   state (0011, E2) -> 0/3 into 0001 (E2 blocked) vs state (0011, E1) -> 1/3 into 0001.
    let v0011 = Q4Vertex::from_bits(0b0011).unwrap();
    let v0001 = Q4Vertex::from_bits(0b0001).unwrap();
    let st_inward = DirectedQ4State::new(v0011, Q4Axis::E4); // idx = 15
    let st_outward = DirectedQ4State::new(v0011, Q4Axis::E1); // idx = 12
    let st_e2 = DirectedQ4State::new(v0011, Q4Axis::E2); // idx = 13

    let shell1_inward = st_inward
        .non_backtracking_successors()
        .iter()
        .filter(|s| s.vertex.hamming_weight() == 1)
        .count() as i128;
    let shell1_outward = st_outward
        .non_backtracking_successors()
        .iter()
        .filter(|s| s.vertex.hamming_weight() == 1)
        .count() as i128;

    let to_0001_e2 = st_e2
        .non_backtracking_successors()
        .iter()
        .filter(|s| s.vertex == v0001)
        .count() as i128;
    let to_0001_e1 = st_outward
        .non_backtracking_successors()
        .iter()
        .filter(|s| s.vertex == v0001)
        .count() as i128;

    let prob_to_shell1_a = Rational::new(shell1_inward, 3);
    let prob_to_shell1_b = Rational::new(shell1_outward, 3);
    let prob_to_v0001_a = Rational::new(to_0001_e2, 3);
    let prob_to_v0001_b = Rational::new(to_0001_e1, 3);

    let gate_617 = Gate617Witness {
        gate: 617,
        vertex_bits: 0b0011,
        state_a_index: st_inward.index(),
        state_b_index: st_outward.index(),
        prob_to_shell1_a,
        prob_to_shell1_b,
        prob_to_v0001_a,
        prob_to_v0001_b,
        bare_vertex_merge_falsified: prob_to_shell1_a != prob_to_shell1_b
            && prob_to_v0001_a != prob_to_v0001_b,
    };

    MarkovQuotientReport {
        directed_states: 64,
        radial_blocks: 8,
        edge_visits: visits,
        block_comparisons: comparisons,
        lumpable_exact,
        steps,
        directed_shell_counts: directed_shells,
        unrestricted_shell_counts: unrestricted_shells,
        tv_distance,
        gate_617,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markov_quotient_64_to_8_and_tv_37_288() {
        let rep = audit_emergent_markov_q4(4);
        assert!(rep.lumpable_exact);
        assert_eq!(rep.directed_states, 64);
        assert_eq!(rep.radial_blocks, 8);
        assert_eq!(rep.edge_visits, 192);
        assert_eq!(rep.block_comparisons, 448);
        assert_eq!(rep.tv_distance, Rational::new(37, 288));
        assert!(rep.gate_617.bare_vertex_merge_falsified);
        assert_eq!(rep.gate_617.prob_to_shell1_a, Rational::new(2, 3));
        assert_eq!(rep.gate_617.prob_to_shell1_b, Rational::new(1, 3));
        assert_eq!(rep.gate_617.prob_to_v0001_a, Rational::ZERO);
        assert_eq!(rep.gate_617.prob_to_v0001_b, Rational::new(1, 3));
    }

    #[test]
    fn hinge_slide_3_to_2_exact() {
        let mut adm = BoundaryAdmissibility::UNIFORM_OPEN;
        let open = evaluate_hinge_slide(&adm).unwrap();
        assert_eq!(open.active_branches, 3);
        assert_eq!(open.probs, [Rational::new(1, 3), Rational::new(1, 3), Rational::new(1, 3)]);

        adm.adm_dwell = 0;
        let slide = evaluate_hinge_slide(&adm).unwrap();
        assert_eq!(slide.active_branches, 2);
        assert_eq!(slide.probs, [Rational::new(1, 2), Rational::ZERO, Rational::new(1, 2)]);
    }
}
