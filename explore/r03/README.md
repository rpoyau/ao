# a|Ω · R03 relational language experiment

An AO field names a boundary at SELF. A name exposed there refers to a committed history. The observer can count its cells, resolve oriented flux per frame and retain the current across the window. Processing changes which relations are carried onward. A total may cancel while its contributors remain available to a later fold.

[Grammar](#proposed-grammar) · [Worked manual](MANUAL.md) · [Contact alphabet](ORBIT.md) · [Examples](examples/)

This directory is an isolated language proposal. The A1 compiler does not implement these programs. The companion R03 bundle contains a small executable observer, its checks and the older grammar inventories. The experiment leaves the active grammar, runtime, ABI, bootstrap and release gates alone.

## What is primitive?

The minimal declaration is an oriented incidence at a cut, with its boundary and retained identity. A frame supplies the accounting slice. Retained frames supply the window. Neither a free scalar value nor an array of memory addresses enters the live account. The names below are views and operations on the same evidence.

| Form | Meaning |
|---|---|
| `field F at SELF` | Bind the local orientation. A connecting boundary is BETWEEN relative to this SELF. NOT-SELF is outside that relationship. Re-evaluate the roles when changing scope. Null is distinct from all three. |
| `unspool /between/p into x` | Bind one complete committed exposure. It does not debit, predict, manufacture a return or rewrite the source. |
| `x --(RCD)--> y => offer encounter` | Name a possible directed relation. Keep both histories. The offer supplies no elapsed time, closure or causal response. |
| `respool x => next /between/q` | Commit a new delivery referencing the existing presentation and source. |
| `respool x against y => next /between/q` | Hold y as the reference. Expose x against it, keep both origins and carry the signed comparison or unmatched ordered relations. |
| `cells x`, `visits x` | Distinguish occupied support from incidence multiplicity. The reference set, if present, is counted separately. |
| `flux x`, `current x`, `rate x` | Observe the signed frame sequence, its sum, or the sum divided by the number of frames. Rate on an empty window is undefined. |
| `expose x => observe result` | Project the retained account through its declared reference or ordered-contact convention. Read-only. |

The five measurements and exposure are passive and use `=> observe name`. A sink is never a source. `offer` is reserved for available relations. Only a successful `next` changes the next cut. Removing a readout or an offer leaves the committed trace unchanged.

## Cut and ownership contract

A program is a finite collection of fields. Identical path names provide the directed map between a single writer and a single reader in distinct fields. The local names are scoped. Field order and row order are immaterial to the cut. The observer takes a frozen snapshot, activates fields with every required delivery present, stages the responses, and commits the batch at k+1. Outputs cannot feed a sibling at k. Each field activates once in this finite profile. An unseeded cycle remains pending. No absence is filled with zero. A malformed preparation or comparison refuses the run.

A source may lead one response per activation. A reference may participate in more than one passive comparison. A result names its input deliveries in orientation order, with path, cut and occurrence ancestry. Relative source frames are retained inside delivery. Their indices do not constitute transport cuts, bips or return certificates. The runner only accepts its own immutable, single-writer frames at this boundary. It is not a distributed transport verifier. Across mutable endpoints require a coherent commitment and matching ancestry before exposure. A torn but valid shape can silently change content.

## How counts become numbers

In an oriented slice count the contributions with their signs. For a general declared window,

    Φ(t) = Σ ε(e) C₃(e)    over crossings in frame t
    J(W) = Σ Φ(t)           over t in W
    mean = J(W) / |W|       only if W is nonempty

Unit examples have C₃ = 1. An occupied cell visited twice contributes one to support and two to visits. Two opposite visits can give zero net current. In a moving boundary account use actual old and new membership, include the sweep and distinguish realized shedding. The small grammar has no motion constructor.

A number is a reading J/R against a positive count R of reference cells. A signed integer has a one-cell reference. The source spelling `2/4` prepares two crossings and four reference cells. The observer can read 1/2 without losing the original support. This is distinct from the structural motif 2:4. In a comparison of J₁/R₁ against J₂/R₂, the reference cells are the Cartesian incidence pairs. Extend left visits across the right reference and orient right visits oppositely across the left reference. The new signed count is J₁R₂ − J₂R₁ over R₁R₂. The result follows from incidence multiplicity. Host arithmetic, including fraction reduction, implements the readout. A residual of zero does not imply a missing reference.

## How relations become words

A word is an ordered chain of distinguishable contact occurrences. In the finite example each position contributes a unit crossing with eight ordered contact sites on a local Q₄. Character identity comes from counting inequivalent contact arrangements before the observed one, under a declared ordering. The adapter maps that count into Unicode scalar order. The reader requires no stored character or numeric code point on the site. The prototype stores ordered tuples of sites as a host representation of incidence order. It pays for that order. This is one reversible convention, with no claim of spontaneous admission or optimal storage.

A word with m positions has m source frames, m visits and 8m selected sites in separate local charts. A site count excludes unselected chart vertices and connector costs. Two different words can have exactly the same totals. The ordered incidence is essential. Comparison aligns positions, pairs equal contacts until the first mismatch and exposes both remaining chains. Opposite contributions can cancel numerically even when the shapes differ. The output retains every matched pair. A comparison of two residual pairs requires a new explicit selection and is outside this profile. A ratio against a word is rejected.

## Recursive cancellation and folding

Awareness here means recursive cancellation relative to SELF, BETWEEN and NOT-SELF. The same account can recur at an enclosing boundary. No extra faculty, predicate, classifier, forecast or awareness operator is required. A scalar zero does not entitle the compiler to erase a retained relation. The parent can still use orientation, origin, incidence and timing in a later comparison.

Nesting does not admit a physical octave. A certified contact fusion needs its own outer return. A higher link also requires admitted lifted support and a later independent closure. Recurrent evidence is needed to claim a wave. An opaque host label, a counter, the name of a field or an offer cannot supply any of them. The observer does not add a SADAR update law or force the matching policy on a physical kernel.

## Source and host

The BNF subset below is executable input to the companion parser. One field per header, one row per line, four spaces inside the field, no tabs. Blank lines and comments beginning with # outside quotes are ignored. Operators and paths are contiguous. ID uses ASCII letters or underscore followed by letters, underscores or decimal digits. Quoted grammar terminals are reserved. PATH is /between/ followed by one identifier-shaped segment. NUMBER is a signed decimal integer with optional minus, no redundant leading zeros, and an optional slash with a strictly positive integer denominator. WORD uses JSON string escapes and valid Unicode scalars without normalization. These two spellings occur only at preparation and disappear on elaboration. EPS denotes an empty production. The lexer supplies NL, INDENT and DEDENT.

The Python laboratory sets an explicit 100,000-unit expansion guard per literal or comparison product. It materializes the incidences to make the cost visible. Host identifiers, tuples, structs, byte arrays, register words, storage, allocation, rendering, deployment and binary packing live below the authored surface. A ternary-on-binary HAL must still distinguish dwell from hinge and preserve occurrence order. No commitment is made here about shipping ABI, self-hosting, memory use or timing.

## Proposed grammar

This is the review text. Only the original A1 grammar is installed on this branch. The detached observer reads the following productions verbatim from its companion file.

```ebnf
program ::= field fields
fields ::= field fields | EPS
field ::= "field" ID "at" "SELF" ":" NL INDENT rows DEDENT
rows ::= row tail
tail ::= row tail | EPS
row ::= receive | send | read | relation
receive ::= "unspool" PATH "into" ID NL
send ::= "respool" source "=>" "next" PATH NL
source ::= NUMBER | WORD | ID complement
complement ::= "against" ID | EPS
read ::= lens ID "=>" "observe" ID NL
lens ::= "cells" | "visits" | "flux" | "current" | "rate" | "expose"
relation ::= ID "--(RCD)-->" ID "=>" "offer" ID NL
```
