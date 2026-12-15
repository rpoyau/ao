# R03 · A candidate contact alphabet for text

One local Q₄ carries an ordered relation on eight distinct vertices. The first contact supplies the entry. The next seven must be recoverable in order from the surrounding relations. The order is part of the preparation and costs support. Equal letters at two occurrences need separate commitment identities in the surrounding chain. The local alphabet only identifies content.

## What survives a change of frame

An automorphism of Q₄ translates by XOR and permutes the four axes. Indeed, after fixing an origin, its four neighbors may permute. Their distances to every vertex determine that vertex. In a graph with arbitrary names, choose the first contact as origin, assign the four neighbors any distinct axes, and set bit i when the site is closer to neighbor i than to the origin. This recovers relative coordinates from adjacency. Applying XOR by the first site and minimizing lexicographically across the 24 axis permutations gives a canonical ordered tuple. Order reversal or independent movement of a site can change the reading. Coordinates must describe one coherent cube.

## Exact count and access

Write (a)ₘ for the falling factorial, zero for m > a. A permutation g of the four axes fixes 2^c(g) vertices, since bits agree within each of its c(g) cycles. After anchoring the first contact, the number of classes for k distinct ordered sites is

    N(k) = Σ[g in S₄] (2^c(g) − 1)ₖ₋₁ / 24.

Each fixed tuple must be fixed pointwise. The formula averages the fixed counts over the group, as in Burnside’s lemma.

| Ordered sites | Classes |
|---:|---:|
| 4 | 169 |
| 6 | 15,645 |
| 7 | 151,410 |
| 8 | 1,352,610 |

There are 1,112,064 Unicode scalar values. Eight contacts are minimal **in this ordered, distinct, single-cube construction** for one scalar per motif. There are 240,546 unassigned classes.

For a prefix of length p, use the subgroup H fixing all its entries pointwise. A canonical next site is the smallest unused representative in its H-orbit. For that extension take the stabilizer K of the new site within H. The subtree has exactly

    Σ[g in K] (2^c(g) − p − 1)ₖ₋ₚ₋₁ / |K|

classes because the p+1 occupied vertices are fixed and unavailable. Distinct next-site orbits give disjoint subtrees. Lexicographic rank sums preceding subtree sizes. Its inverse subtracts whole subtrees until the target falls inside one. Each operation visits at most 15 candidates per level under groups of at most 24 elements. No catalogue of a million scalar shapes is needed.

## Convention and limits

The external text adapter assigns Unicode scalar order, skipping U+D800 through U+DFFF, to the first 1,112,064 ranks starting at zero. It preserves exact scalar sequences without normalization. The ordinal is calculated at the adapter. The contact input to the reader contains only the ordered sites. Invalid lengths, repeated vertices, out-of-range vertices, surrogate inputs and unused ranks fail. The alphabet has no built-in guarantee against a different valid motif replacing a contact. Fusion, recurrence, coherent exposure and retention remain separate questions.

Run `python3 -B orbits.py` to regenerate `orbits.json`. The checks include all anchored width-four tuples, arbitrary relabelling followed by adjacency-based coordinate recovery, 384 isometries per boundary sample, inverse sampling at widths 1–16 and malformed inputs. The counts are exact. The scalar round-trip checks sample the larger alphabet.
