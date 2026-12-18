# Manual I · Which information does a return need?

The [§4 source in Main](../../Main.ao) and [Manual I](../fields/closure.ao) declare the same preparation. [Read it once](return.ao) to answer two questions. Where can the next step end? Which steps certify a return?

## From Null to a cut

Before the first mark, the [unmarked reading](../../main/book/r07/origin.ao) has zero distinctions and zero ordered pairs. No clock starts there. Declare one `1:2:6` occurrence, a positive initial step on E1, three admitted vertices and two observation windows. The carrier explores every admitted continuation through cut 8. The observer receives each committed prefix once.

![Histories A and B trace the same vertices. A certifies at cut five. B certifies at cut three.](return.svg)

Follow A and B to cut 3. Both reach `0000`. B returns on `−1` while A takes `+1` and leaves its new opening available. Both then take the structural hinge `0_H`. At cut 5 both take `−1` to `0001`. Only A certifies there. Neither highlighted event is a bip.

The observer finds this pair by grouping on the cut, visible vertex history, previous token, next token and destination. A mixed group has at least one fresh return and at least one other event. The first such group occurs at cut 5. The seal comes from the carrier’s `tip` field.

## One family, two polynomials

Call `0000` $x$ and `0001` $y$. The two selected cut-4 parents each have three children. Dwell contributes $x$. Either sign on E1 contributes $y$. Sum all three letters into $G$ and the certified letters into $W$. Give each child equal mass within its family.

~~~ao
relation marked = edges mark after as site 0000=x 0001=y
relation terms = marked calc certified = site * tip
relation families = terms fold by k parent before prior count as n sum site as G sum certified as W
relation laws = families calc P = G / n
relation reads = laws calc Q = W / n
~~~

| Parent of | Endpoint law $P$ | Joint endpoint and fresh return $Q$ |
|---|---|---|
| A | $(x+2y)/3$ | $y/3$ |
| B | $(x+2y)/3$ | $0$ |

For either parent the probability of arriving at `0001` is $2/3$. The conditional probability of a fresh return given that arrival is $1/2$ for A and $0$ for B. The joint mass uses all three children in the denominator. Its coefficients can sum to less than one.

Across the whole run, grouping parents by cut and current vertex gives different endpoint laws in 13 of 14 groups with multiple parents. Adding the previous token removes all disagreements in 41 comparable groups. Even retaining the visible path and fixing the next step leaves 66 of 235 comparable groups split on certification. These counts describe this finite preparation and weighting. The two rows above suffice to show why reconstructing a seal requires more information.

## Replay and vary the declaration

From the repository root, set `ao` to the native executable. The first command alone produces the calculation. The replay also uses a POSIX shell, standard utilities and Node.js to test completed receipts and draw the figure.

~~~sh
"$ao" read Main.ao manual1/r08/return.ao
d=$(mktemp -d)
sh manual1/r08/replay.sh "$ao" "$d/check"
~~~

- Stop at cut 4. The mixed group is absent and `first` reports an unbound selection. Through cut 5 the complete pair is already recoverable.
- Reverse the initial sign. The mixed group now ends on `+1`.
- Admit `0010` as well. Each of these parents now has five children. A’s certified mass becomes $y/5$.

[Replay](replay.sh) checks the preparation byte for byte and compares Main with the isolated scene. [The checker](check.mjs) follows the two histories in an independent prefix export. Inverting the return bit in one expression fails the comparison. The a|Ω source checks both polynomials across 285 parent families and conditional probabilities across 513 occupied cells. No readout selects a step.
