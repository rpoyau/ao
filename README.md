# a|Ω · .ao v0.1

Stage A0 fixes the language, cell layout and non-regression floor. Start with
[the specification](SPEC.md), then compare the
[grammar](spec/grammar/ao-v0.1.ebnf) with the [four programs](tests/corpus/pos).
The [layout](spec/ir/soliton-cell.layout) places the byte map first, followed
by the projector definitions, reclamation laws and arena contract.

## Reproduce the checks

Use Linux x86-64 with BMI1, BMI2, POPCNT, RDTSCP and an executable /tmp.
From the repository root, set `D`, `C` and `K` to the absolute paths of
these clean retained worktrees.

| Seed | Commit | Required local artifacts |
| --- | --- | --- |
| d\|c | `797d790b7d3db8c295f5f721bcff873a06ba5cff` | Gen-4 in `_build/bin/dec` and both D4 B/C pairs |
| c\|q | `05f835b6634471a8fa778274b9973c2a797da2de` | Task 13 in `_build/bin/ciq`, Typst 0.13.1 and both promoted B/C pairs |
| Kai | `b58c2ba8aacba4dfd3931072b84845e610fd8ebc` | Read-only main |

```sh
sh tools/verify.sh "$D" "$C" "$K"
```

The runner sets the locale to C, disables cores and enters separate processes
with hard and soft stack limits of 2,048 and 8,192 KiB. It checks both roots
against each installed seed, the 1,039-file c|q digest, the source hashes and
the recorded floor. It compiles the auditors in private scratch space.

- **Grammar.** The interpreter reads EBNF productions, follows references
  from `module` and counts complete derivations with multiplicity. The
  acceptance claim covers the four fixtures. An ambiguous miniature grammar
  checks that two parses reaching one offset still count twice.
- **Contextual words.** The ID annotation leaves lexical priority implicit.
  At operand positions the audit reads bare `pass0` and `flip0H` as
  literals and `sum` before an operand as a prefix, including `sum(x)`.
  Without this choice each of those probes has two derivations. Declaration
  names stay contextual. The four fixtures pass with either interpretation.
- **Passive text.** Each fixture is parsed with its original docstrings,
  then without them and with substitute text. SHA-256 covers length-framed
  token families, values and layout after omitting each doc and its own EOL.
  This is a structural check at A0. Execution and journal parity belong to
  later stages.
- **Cell.** The audit checks the source slices, all offsets, widths and
  alignments. A W^X witness counts tagged lanes with six instructions after
  preparing the bit planes. Bounded models exercise the five laws, all
  128 horizon widths, the two cursors, channel interleavings and store
  overlays. The 8,448-byte stack bound assumes 256 bytes per frame.
- **Refusals.** The [expectations](tools/negative.expected) identify the
  stage, gate and one-based scalar span for each isolated file. The native
  auditor sees the same input path on every run. The driver checks status,
  stdout, stderr, input integrity and the empty output directory. Concrete
  `ArenaCell` records exercise V05 with owner, byte offset, packed address,
  retained flag and two child offsets. These checks cover the corpus forms.

## Capture another measurement run

Preserve the [recorded baseline](baselines/dec-ciq-baseline.json). For a fresh
sample, first verify the worktrees above. Run the following in a new shell
from this directory.

```sh
set -eu
export LC_ALL=C GIT_OPTIONAL_LOCKS=0
ulimit -c 0
tmp=$(mktemp -d /tmp/ao-measure.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/dec" "$tmp/ciq"
git -C "$D" archive 797d790b7d3db8c295f5f721bcff873a06ba5cff | tar -xf - -C "$tmp/dec"
git -C "$C" archive 05f835b6634471a8fa778274b9973c2a797da2de | tar -xf - -C "$tmp/ciq"
mkdir -p "$tmp/dec/_build/bin" "$tmp/ciq/_build/bin"
cp "$D/_build/bin/dec" "$tmp/dec/_build/bin/"
cp "$C/_build/bin/ciq" "$tmp/ciq/_build/bin/"
sh tools/baseline.sh "$tmp/dec" "$tmp/ciq" > "$tmp/fresh.json"
"$tmp/dec/_build/bin/dec" build -I "$tmp/dec/vendor/r2-candidate" tools/record.dec -o "$tmp/record"
"$tmp/record" "$tmp/fresh.json"
cat "$tmp/fresh.json"
```

Each clock and tier contributes 10,000 measured cuts after 240 warmups.
The clock, loop and result check are inside the interval. Timing and
sampled VmHWM vary between runs. The compiler ledger binds six arena
releases. The attempt archive also contains separate syscall traces.
Window signatures are projections of the pinned witnesses. RC-038 fixes
nine active units and leaves their signs unspecified, so the record retains
all ten compatible splits for the four clipping widths.

## Source fidelity

`SPEC.md` preserves the complete Drive text export, including its UTF-8
byte order mark, CRLF, table separators and code-block markers. The EBNF
uses the identical 222 native text paragraphs from §5 and the task's §2.4,
with LF separators and the Docs code-block marker removed. Drive's plain
text renderer adds different blank lines in the two documents.
The v0.1 grammar itself is unchanged.

Stage A0 ends at the owner review gate. No Stage A1 compiler is included.
