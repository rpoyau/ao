# R07 · What the cut retains

Open the short edition and choose **Stokes**. Leave only vertex `0000` in the region at frame 8. The very same transitions give two different signed balances. Both agree with the boundary sum.

| Weighting | Memory at 0000 | Memory at 0001 | Outward flux from 0000 |
|---|---:|---:|---:|
| Each observed prefix equally | 96/396 | 215/396 | −1/11 |
| Each observed site equally | 1/3 | 1/3 | 163/7740 |

There are 40 transitions from 0000 to 0001 and 76 in the opposite direction. The conditional probabilities are 40/96 and 76/215. Under prefix weighting the net is (40 − 76)/396. Under site weighting it is (40/96 − 76/215)/3. The other off-diagonal entry from 0000 and its reverse both vanish. **The choice of memory can reverse flux while the accounting still balances.**

## Null and the first distinction

The proposed edition treats §1 as a starting convention. It has zero `axiom` declarations. The wording in the AFC citation remains attributed to that source. The identifier `eq:null-axiom` stays stable for existing cross-references.

The three Null readings are self-contained. The type annotation in the following excerpt describes the reader's empty schema. It places no entity in the model.

~~~ao
empty unmarked vertex:Vertex
fact distinctions = count unmarked
record nullName = Null()
arity slots = nullName
check distinctions == 0
check slots == distinctions
relation possible = unmarked cross unmarked take other=vertex
fact orderedPairs = count possible
check orderedPairs == 0
~~~

Writing N, ∞ or χ changes only the spelling. A third position also gives zero tuples. The replay extracts these exact readings from [origin.ao](origin.ao) and runs `ao derive` with no event tables, inherited facts or study inputs. All three produce the same statements as in the full edition. Substituting a reference to an observed event fails in that process. The endpoint `0000`, octal address `00₈` and an observed zero each require a distinction.

A finite family V, its cut R and the retained traversal are declarations. No calculation from empty support supplies a privileged first vertex, a kernel or a time parameter. Once V is marked, its complement outside R remains available for boundary accounting. Erasing those endpoints would erase the very crossings being measured.

## From the same events to finite Stokes

Choose nonnegative memory p with total one and row-stochastic P on a nonempty finite V. Set $J_{ij}=p_iP_{ij}$ and $\phi_{ij}=J_{ij}-J_{ji}$. Split the sum by the second endpoint.

$$
\sum_{i\in R}\sum_{j\in V}\phi_{ij}
=\underbrace{\sum_{i,j\in R}\phi_{ij}}_{0}
+\sum_{i\in R,\ j\notin R}\phi_{ij}.
$$

Inside R, interchanging i and j negates every summand, including a zero diagonal. This proves cancellation for every finite R. Only antisymmetry and finite addition are needed for that step. Normalization determines how to interpret the flux. The result uses no prior geometric or continuum law.

In [flux.ao](flux.ao), the declared §4 projection groups observed prefixes by endpoint and includes stays. With counts $n_{ij}$, positive row totals $n_i$ and population $n$, the prefix reading uses $p_i=n_i/n$ and $P_{ij}=n_{ij}/n_i$. It then holds P fixed and substitutes uniform site memory. This provides two one-step models on the same committed data. It does not establish that the underlying histories are Markovian.

- At cuts 1, 2 and 3 some destinations lack outgoing rows. The run exposes these gaps. It never inserts a transition or an absorbing state.
- At each cut from 4 through 8, every destination has a row. All nine ordered pairs of the three sites are represented, including supported zero entries. All eight regions are examined at each cut, including the empty region and the entire set.
- Of 40 region comparisons, 28 change their balance and 16 reverse sign under the second memory. Complementary regions count separately.
- The exact symbolic control assigns each ordered pair a distinct monomial $u_i^2u_j$. The coefficient of each such monomial in the divergence sum must equal its coefficient in the cut sum. This prevents a coincidental numerical cancellation from hiding a missing sign. The independent test checks both memories against the raw endpoints.
- The §5 moving-region study has its own support, sweep and delivery records. The 40 AFC comparisons use static cuts within each frame. Adding an extra emission from a different boundary would change the question.

## The 32 readings

The prior groups in [targets.tsv](targets.tsv) were recovered independently from the R06 plans. The two axes of the audit are input ancestry and claim basis. An observation can supply a witness, a counterexample or one operand of a conditional calculation.

| R06 inputs | Revisited | Now reach an observation | Remain local |
|---|---:|---:|---:|
| Earlier study premises alone | 15 | 15 | 0 |
| Local names and premises alone | 17 | 14 | 3 |
| Total | 32 | 29 | 3 |

These 32 contain 14 definitions, 3 identity checks, 10 conditional readings and 5 models. All 253 checks on them pass. Across all 217 readings, 214 now reach an observed input. The three that do not are the epitaph and the two Null presentations. The original 91 studies still link the other 71 displays.

| Source | What remains visible |
|---|---|
| [origin.ao](origin.ao) | Two siblings reach the same vertex. Only one carries the required seal. Of 373 certified words, 177 satisfy the single-hinge reduction exactly and 196 require the measured additional dwell. |
| [flux.ao](flux.ao) | Ten alternatives have 60 path positions through cut 7 but only 12 distinct commitments. Under the chosen capacity and waiting convention, gross crossing load is 18, signed load −12 and magnitude 36. |
| [shed.ao](shed.ao) | The proposed inner/outer level assignment requires an 8∶1 cadence. The observed contact gives 2∶1. The level identity holds, yet this assignment fails. Two lower results enter the upper fold in parallel. An adjacent chain has no witness in that table. |
| [wave.ao](wave.ao) | A retained cycle can occur in several participant roles. Inclusion and exclusion count it once. A role assignment requires its own evidence. |
| [appendix.ao](appendix.ao) | Four observed directions allow 64 free triples or 36 triples with immediate repeats excluded. The free-word support, edge shell and one-hinge assumptions give 68 + 1 + 68 = 137. The observed square does not force those extension rules. |

Use `review.tsv` for the 32 individual limits, `dependencies.tsv` for direct reading links and `derivations.tsv` for every statement. The historical derivations are under `main/book/r06`. The new plans are a complete editable set so that the two revisions can be replayed independently.

## Small language changes

| Need | a\|Ω |
|---|---|
| Name absence without asserting a law | `baseline` marks a manuscript root with no prerequisite or carrier effect. The legacy `axiom` form remains readable. |
| Represent no marked object | `empty unmarked vertex:Vertex` has no rows. `Null()` is a nullary name with no field to extract. |
| Test possible pairs before and after marking | `cross` forms the Cartesian product with explicit right-hand projections. It preserves multiplicity. |
| Check every cut of a finite support | `relation regions = vertices subsets by k before as cut inside` keeps each site under every membership mask, grouped by k. A mask number is only a local index. |
| Identify genuine sign reversals | `where testSign < 0` compares exact rationals directly. Symbolic values have no assumed ordering. |
| Execute a self-contained reading | `ao derive PLAN` runs the same observer with no external facts, studies or events and prints a TSV only after all checks pass. |

A group of n distinct sites emits $n2^n$ membership rows. This is an exhaustive audit for small supports. The existing observation budget bounds materialization. Duplicate sites and empty membership sources fail explicitly. The empty *region* on a nonempty support is represented by zero membership at every site. This differs from the unmarked baseline.

## Replay

Run from the source root with two directories of retained states, or omit both directories to recreate both sets.

~~~sh
d=$(mktemp -d)
sh main/book/r07/replay.sh "$d/check" ../retained ../short-retained
"$d/check/target/release/ao" derive "$d/check/empty/Null.ao"
"$d/check/target/release/ao" book serve "$d/check/proposal/AOD.ao" --derive main/book/r07
~~~

[shorter.diff](shorter.diff) is an optional manuscript edit against the original `AOD.ao`. Its changes are confined to the abstract, §1 and §5. The native comparison checks every block, label, dependency and calculation in both versions. The two manuscripts are independently retained, recovered and compared. Changed line numbers and source revisions are reconciled explicitly. The HTML presents the computed records and uses no browser arithmetic to manufacture cut results.

A passing test certifies the stated finite comparisons. It does not validate arbitrary Typst semantics, prove every proposed model, assign a physical clock or recover premises from Null. Browser tests cover the controls in an offline DOM and the local server. No PDF or visual layout test is part of this replay.
