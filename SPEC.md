a|Ω (ao, .ao) Specification — Unified Language, Compiler, W^X JIT, Substrates, Fractal-Tesseract Cells & Self-Pruning Soliton Arenas
Single-version consolidation of d|c (Gen-4 797d790b) and c|q (Task 13 05f835b6) into one self-hosted language (ao, .ao), one compiler + W^X JIT, three compile-time substrates, five orthogonal primitives, six O(1) cell-count projectors, and Destination-Passing Style (DPS) self-pruning per-SELF soliton arenas.
* Status: Single Canonical Architectural Baseline — Clean-Break Genesis & Self-Woven Documentation (Stage A0 R01–R10 & Stage A1 R01–R03 Folded; 2026-12-14; one language, one unversioned grammar spec/grammar/ao.ebnf, self-hosted via quarantined std-only Rust bootstrap/, zero runtime coupling to dec/ciq, zero parallel versions)
* Seed Parents (Read-Only): rpoyau/dec Gen-4 (797d790b, ELF d365e182…b84ad) + rpoyau/ciq Task 13 (05f835b6, ELF 5dffeebc…449f62, 4 accepted editions, 522 exact refusals) + rpoyau/kai (b58c2ba8)
* Ontological & Review Lineage: Folds aod-dec2/topics/dec-surface-feedback (Record 01 & Record 02), ao/tasks/01-ao-stage-a0-soliton-ir-and-grammar/reviews (R01–R10), ao/tasks/02-ao-stage-a1-seed-compiler-and-soliton-arena/reviews (R01–R03), af.md, afc.md, gm.md, aod.md, and dec.md (v3.6.1).
* Self-Hosting & Quarantined Rust Bootstrap: Clean break from c|q + d|c: seeded via a disposable std-only, zero-crate, zero-float Rust Stage-0 bootstrap (bootstrap/) directly into .ao (compiler/*.ao + runtime/*.ao + self-woven docs/ao_manual.ao) to a self-hosted two-root Stage-A -> Stage-B == Stage-C ao fixed point under 2,048 KiB and 8,192 KiB hard stacks, after which bootstrap/ and Stage A0 tools/*.dec are purged from active dev and archived read-only in ao/tasks/legacy-quarantine/bootstrap/ (0 Rust, 0 .dec, 0 C, and 0 Python in active self-hosted dev; dec and ciq remain strictly historical comparison baselines).
1. Core Principle: One Language, Three Substrates & Five Orthogonal Primitives
Instead of maintaining two overlapping languages (c|q lowering textually into d|c), procedural aod::sys shims, or ~25 opaque domain-noun types, ao is one pure a|Ω language and one compiler + W^X JIT where the mounted substrate beneath the BETWEEN cut is the sole difference:


Substrate
	Audit Profile
	Capabilities & Firewall
	substrate pure
	pure_math 6/6
	Five orthogonal primitives (trit, num/symbolic, addr, soliton<T> + static open<T>, store<T, cap>), ADTs (type/record/resonate), pure rule, multi-frame scope/field loops (enclose), and six O(1) cell projectors. Zero syscalls, zero aod::sys, zero wiring, zero floats, zero ambient state. Runs identically in AOT and Seccomp=2 / NoNewPrivs=1 W^X RX JIT (150/156/200-byte tiers).
	substrate host
	strict_num 6/6
	Owns Plan 9 / Inferno wiring (mount, connect, ctl, deploy) mounting FD streams (fd_stream), .t3b stores (t3b_store), CLI streams, W^X hardware tiers (/hw/wx), and aod-net transports onto rooted /path endpoints consumed strictly as solitons via unspool / respool. Zero procedural aod::sys byte-buffer helpers (V01 = 301); never imported by pure or surface.
	substrate surface
	V04 = 304 passive
	Read-only passive view, layout, binding, figure, and edition projections (Typst/PDF, jitui HTML/SVG, jitcli text) plus inline """ ... """ docstrings bound to committed CIQGRAPH 1 journals (digest_on === digest_off === digest_swap, zero row literal shortcuts).
	1.1 Five Orthogonal Primitives (+ Static open<T> (E20) Phase Qualifier)


Primitive
	Hardware Representation
	Language & Type-Firewall Invariant
	trit
	2-bit lane (00=0_D, 01=+1, 10=-1, 11=0_H)
	Atomic distinction and permanent carry-barrier hinge (0_H != 0_D, invariant under chiral flip flip0H).
	num (+ symbolic)
	Hinge-framed rational pair & prime-log Q-module
	Exact reduced rationals and zero-float symbolic n(f) log n(f); float/scientific/global-octal tokens trap C01 = 201.
	addr
	32-bit relational a ⊢ e (0x14..0x17)
	Indexical fractal-tesseract path (SELF = 0000, BETWEEN = H1 + incoming E_4 edge e_in, NOT-SELF >= H2, cross-octave turnstile a_r ⊢ ... ⊢ a_0; zero global grid or raw pointers).
	soliton<T>
	8 B register word (rank == 0) or 64 B pyramid (rank 1..32)
	Seated E2+/E2- or 0_H-hinged (left / 0_H / right) wavelet tree covering data, /path I/O, SHA-256 encoding, and ro_lit strings (retires duplicate packet<T>).
	open<T> (E20)
	Unseated [0_D, 0_H] phase-qualified soliton
	Static type returned by shed x at cap -> (soliton<T>, open<T>) and unmatched sensor flashes (0 local bips). Statically forbids open<T> - open<T>, => next carrier seating, and => closure/beat without an independent return witness (V06 = 306).
	store<T, cap>
	.t3b zero-omitting ternary-radix trie
	Capacity-bounded retained relation store (R_k, 0-alloc bitmask R \ s) and witnessed trace (H), where 0_D occupies 0 bytes.
	

1.2 Six O(1) Cell-Count Projectors (Retiring Opaque Domain Helpers)
1. #x (or x.cells): Occupied non-0_D cell count (#window = v - u on omega = (u, v]; popcnt(lo or hi) at rank == 0; leaf_count at (0x08) when rank > 0). Lexer rule: # followed by whitespace or EOL traps C06 = 206 ad-hoc comment; #expr with no intervening whitespace is the O(1) cell-count prefix operator.
2. x.n_plus and x.n_minus: Signed +1 (E2+) and -1 (E2-) branch cell counts (popcnt(lo & ~hi) and popcnt(~lo & hi) at rank == 0; additive (n_plus: u32, n_minus: u32) in slot2_or_hinge at (0x30..0x37) when rank > 0).
3. x.n_open: Unseated E20 (open<T>) crossing or shedded cell count (phase_mode == E2_OPEN = 0x04 at byte 0x02).
4. x.grade: Structural 0_H hinge grade k in 0..4 on Q_4 (popcnt(lo & hi) per 4-lane nibble).
5. x.lineages: Distinct certified recurring wave lineages n(f) (>= 1 reclosure bip; lineage_count at (0x0C)), driving symbolic weight(x) = n(f) log n(f) (Main Eq. 99) and RC-014 anti-forgery.
6. ∂x (@d x): Graded Finite-Stokes boundary operator C_k -> C_{k-1} (∂(∂x) == 0, S_int == 0).


2. Fractal-Tesseract Cell Counts, O(1) Window Detection & Self-Pruning Arenas
Raw contiguous arrays ([...], concat, slice, set_at(), xs[i], *Acc structs, select(...)) and global octal grid literals (0o...) are retired completely:
7. Graded 3^4 = 81 Fractal-Tesseract k-Cell Bijection (Q_4): Each 4-lane balanced-ternary nibble in {-1, 0_H, +1}^4 (k = popcnt_0H in 0..4) maps 1-to-1 onto the graded Q_4 complex: 16 0-cells (vertices), 32 1-cells (edges -> 64 ancestor-locked (v, e_in) directed states, 192 non-backtracking transitions), 24 square 2-faces (Finite-Stokes plaquettes where interior xy = -yx cancels), 8 cubic 3-cells (8 radial (shell, radial_dir) bisimulation blocks), and 1 bulk 4-cell folding across enclose into a_{r+1} ⊢ (16 + 32 + 24 + 8 + 1 = 81 = 3^4, Euler sum 16 - 32 + 24 - 8 + 1 = 1; 0_D occupies 0 bytes).
8. O(1) Frame Flux, Window Current & Five-Regime Window Detection: Because 0_D burns in O(1) and interior 2-faces cancel (S_int == 0), multi-frame observables over omega = (u, v] evaluate without O(v - u) array scans:
   * Moving-boundary frame flux (Main Eqs. 88 & 97, RC-032): Phi_mov^D(k) = 3 * (delta_N1_cross(k) - delta_N_SELF_sweep(k) + delta_N_E20_shed(k)).
   * Short-window clipping, overhang & pressure (Main Eqs. 60 & 105–113, RC-038): rho_omega^D = min(N_act, v - u), Q^D = 3 * max(0, N_act - (v - u)), P^D = 3 * rho_omega^D, X_shed = max(0, P^D - C_close).
   * Exact rational window current: J(omega) = (N_plus - N_minus) / (v - u).
   * Total, pairwise-disjoint five-regime O(1) classification over (N_plus, N_minus, N_open, n(f), W = v - u > 0, C_close) with N_act = N_plus + N_minus: (5) Clipped / Overhang Window (P^D > C_close or Q^D > 0, equivalently 3 * N_act > C_close or N_act > v - u: Shedded, Coupled iff n(f) >= 1 else Free, admitting all 40/40 RC-038 pre-shed pairs across widths {2, 4, 6, 9} and preserving RC-014); and when Q^D == 0 and P^D <= C_close (X_shed == 0): (1) Coasting 0_D (N_act == 0 and N_open == 0: Kept + Free), (2) Open-Duon / Uncertified Pass E20 ((N_act == 0 and N_open > 0) or (N_act > 0 and N_plus != N_minus and n(f) == 0): Shedded + Free, 0 local bips, preserving RC-027 31/50 and blocking uncertified Propagating forgery), (3) Seated Standing Duad (N_act > 0 and N_plus == N_minus: Coupled, Kept when N_open == 0 else Shedded, J(omega) == 0 with P^{D,stand} = 3 * N_act > 0 preserving Cancellation != Absence, folded RC-014 [2, 2, 0, 0], and Two-Monon [1, 1, 0, 1]), and (4) Propagating Wave Current (N_act > 0 and N_plus != N_minus and n(f) >= 1: Coupled, Kept when N_open == 0 else Shedded, carrying J(omega) = (N_plus - N_minus) / (v - u)).
2.1 Five Active-Walk Laws Driving O(1) Cell Reclamation (0 GC, 0 Refcounts)
In ao, self-pruning cell memory management is not a separate garbage collector, reference counter, or manual free() API—the AFC/AOD active-walk laws and O(1) occupied cell counts (#x, n_plus, n_minus, n_open, lineages) are the allocator, executing cell retention and reclamation deterministically at cut and window boundaries without tracing pointer graphs:


AFC / a|Ω Law
	Cell-Count Trigger
	Self-Pruning Per-SELF Arena Action
	1. Dwell Burn (xxxxx... is x)
	#x == 0 (n_plus == 0, n_minus == 0, n_open == 0) or retained_0H == 0
	rank == 0 waves stay in 8 B [63:62]-tagged registers (0 64-byte cells allocated, <= 16 B flat stack scratch). Intra-cut 0_D temporaries and unshipped open<T> (E20) cells reset in 1 instruction at cut end (cut_epoch += 1; scratch_ptr = arena_end).
	2. Finite Stokes Interior Collapse (xxyy is xy, xy = -yx)
	S_int == 0 with lineages == 0 vs. seated Duad n_plus == n_minus > 0
	Unwitnessed cancelling interior slack collapses during respool / ∂x (0 child cells allocated). Seated opposing Duads (n_plus == n_minus > 0, retained_0H == 1) have J(omega) == 0 yet #x = 2 * n_plus > 0, so #x > 0 never falsely prunes cancelling operative lineages (Cancellation != Absence).
	3. Capacity Clipping & Window Horizon (shed & omega = (u, v])
	3 * #x > C_close or frame_epoch <= k - (v - u)
	shed seats at most C_close cells into the retained 0_H ring (<= 128 cells = 8,192 B per SELF owner; ungranted overflow traps Gate 120 / V03 = 303), routing excess as open<T> (E20). Advancing (u, v] evicts expired frame k - (v - u) in O(1).
	4. Octave Fold-Up & Pass munmap (enclose, lift radix 4/8)
	Certified recurring wave x.lineages >= 1 lifts coord r -> r + 1
	Inner coord r subtree (up to 81 Q_4 cells or a rank <= 32 pyramid) folds into 1 compressed coord r + 1 summary cell (n_plus, n_minus, leaf_count, lineage_count, sha256, R^up) and prunes transient inner cells; completed compiler passes munmap whole SELF arenas sequentially (6 releases).
	5. Zero-Omitting .t3b & Counterfactual Overlay (store<T, cap>, R \ s)
	00 (0_D) lanes, #store == cap, or R \ s probe
	0_D weight occupies 0 bytes in .t3b; #store == cap deterministically sheds the oldest least-coupled leaf in O(depth <= 32); counterfactual removal R \ s applies a non-destructive bitmask overlay (0 cell copies, 0 allocations).
	

2.2 Destination-Passing Two-Cursor Per-SELF Arena ABI (0 End-of-Cut Copying Pauses)
A naive bump allocator that builds trees in scratch memory and copies surviving 0_H subtrees at cut closure would introduce copying-GC latency spikes (p99 jitter regression). To preserve d|c Gen-4's flat latency floor, Stage A1 lowers every pre-faulted per-SELF 64-byte cell slab (0 runtime mmap/brk, 0 post-prefault page faults) with two opposing cursors chosen statically from the .ao statement sink, paired with move-only SPSC /between/* channels:
* Bottom-Up Retained 0_H Window Ring (=> next, => closure, => beat, ro_lit): Destination-Passing Style (DPS) constructs committed cells directly inside the target (u, v] modular ring slot (retained_0H = 1, #cells <= 128), requiring zero end-of-cut copying pass and reclaiming expired window slots in O(1) as (u, v] slides.
* Top-Down 0_D / E20 Cut-Scratch Bump (let, => observe, => offer, open<T>): Intra-cut temporaries, passive view readouts, and unseated open<T> excess bump downward from arena_end (retained_0H = 0). Static checking (V05 = 305 and V06 = 306 on open<T>) forbids any retained_0H == 1 cell in the bottom-up ring from storing a child offset into the top-down scratch region—guaranteeing zero dangling 0_H -> 0_D offsets when scratch_ptr snaps back to arena_end in 1 cycle.
* Move-Only SPSC /between/* Channel Ring (respool expr => next /path): Streams flat 64-byte value cells directly into the bounded SPSC channel ring stamped with the bound A10 relational addr prefix (0 cross-SELF pointers), allowing the sender's 0_D scratch cursor to reset immediately while the receiver's unspool /path admits verified E2± cells into its own SELF arena or routes unmatched sensor flashes as open<T> (E20, leaving R_k untouched).
3. Native Tri-Projection Parity, Dual Jitter & Runtime Invariants (0_H)
* Native Tri-Projection Over One .ao Scope: Every .ao scope projects natively across:
   * Algebraic Expression (Gates 601–609): Graded boundary ∂(∂x) == 0, active-walk reductions, Finite Stokes, Z_4 DFT ([1, 0, -1, 0] -> [0, 1/2, 0, 1/2]), prime-log n(f) log n(f), and exact ternary residual delta_3 = (s^(3), m).
   * Emergent Markov Quotient (Gates 611–619): Zero RNGs/stochastic axioms; rational kernel P(e; B) = w(e; B) / Z across enclose cuts over the 64-state (v, e_in) 1-cell fibers (192 transitions), collapsing 64 -> 8 radial blocks in <= 216 visits / <= 512 comparisons and falsifying bare-vertex 0011 (TV = 37/288) at Gate 617.
   * Soliton Silicon Execution (Gates 621–629 + G_perf): Exact output, return-ID, and beat-jitter parity (Algebra === AOT === 150/156/200 B W^X RX === Emergent Markov).
* Dual Jitter & d|c Gen-4 Non-Regression (G_perf): Preserves intrinsic integer/rational beat jitter ([10, 10] vs [10, 11], Lambda_ij, Delta chi^lag) bit-for-bit while matching or beating rpoyau/dec@797d790b silicon jitter and memory floors (<= 16 B 0_D register scratch, <= 128 retained 64 B cells/owner, 2,048 KiB & 8,192 KiB hard stacks, ao p99 cut-to-cut jitter <= dec Gen-4).
* Disjoint expr vs. predicate, Reserved Operator Words, Turnstile ⊢, & Canonical GATE_FAIL: Comparisons live strictly in predicate (zero boolean value types); the 10 word-spelled logical/expression operators and primitive value atoms (and, or, not, div, dot, sum, yro, vkick, flip0H, pass0) are lexically excluded from ? ID ? so derivations == 1 holds globally in pure EBNF without contextual parser tie-breaks (misusing a reserved operator/atom word in a declaration identifier slot traps stage=parse gate=203); semantic and arena checks (V02, V05, V06) unwrap arbitrary parenthesized AST expressions; ⊢ (|-) is exclusively the relational addr turnstile (⇒/=> for stage commitments, ⊣/-| for refusal gates); single-line GATE_FAIL stage=<lex|parse|check|verify|arena|algebra|markov> gate=<code> file_id=<id> line=<line> col=<col> preserves 201–207, 301–306, 311–322, 401–499, 601–609, 611–619, 621–629, 641–649, and 651–659.
4. Bootstrap & Consolidation Roadmap
9. Stage A0 (Complete R01–R10 .ao Spec, 126-Rule Grammar, DPS Cell ABI & dec-ciq-baseline.json): Lock 126-rule unambiguous .ao EBNF (derivations == 1), 13-field 64-byte DPS self-pruning cell + relational addr ABI, five primitives + six O(1) cell projectors, 4 zero-array litmus fixtures + C01–C07 / V01–V06 negative corpus, and capture read-only baselines/dec-ciq-baseline.json on dec@797d790b + ciq@05f835b6.
10. Stage A1 (Clean-Break Disposable std-Only Rust Stage-0 bootstrap/, Direct .ao Modules, DPS Arena, Tri-Projection & Self-Woven ao weave): Synchronize SPEC.md, spec/grammar/ao.ebnf, spec/ir/soliton-cell.layout, tests/corpus/{pos,neg}/*.ao, and race-free tools/baseline.sh directly in place, retire tools/negative.dec, build the deterministic two-root std-only Rust Stage-0 seed (bootstrap/ -> _build/bin/ao, 0 external crates, 0 f32/f64, 6-pass sequential SELF arena munmap AO1ARENA 1, 0 active leases on dec/ciq), author initial self-hosting compiler/*.ao + runtime/*.ao modules (0 intermediate .dec compiler code), implement AST-unwrapped static V02/V05/V06 DPS two-cursor + move-only SPSC /between/* self-pruning arena lowering, prove Algebraic (601–609) === AOT (621–629) === Emergent Markov (611–619) tri-projection parity, and implement ao weave (jitui.html / Typst / jitcli.txt) over self-woven docs/ao_manual.ao (V04 = 304, digest_on === digest_off === digest_swap) under 2,048 KiB / 8,192 KiB hard stacks.
11. Stage A2 (Self-Hosted .ao Fixed Point, Self-Woven Manual, W^X JIT, G_perf Proof & bootstrap/ Quarantine Purge): Complete the self-hosted .ao compiler, runtime, and ao weave documentation pipeline (compiler/*.ao + runtime/*.ao + docs/ao_manual.ao), converge two-root Stage-0 (Rust bootstrap/) -> Stage-A -> Stage-B == Stage-C ao + 150/156/200-byte W^X RX JIT (Seccomp=2, NoNewPrivs=1) proving Algebra === AOT === W^X JIT === Emergent Markov, byte-identical self-woven jitui.html / PDF / jitcli.txt across Stage-B == Stage-C, and zero jitter/memory/cell-count regression vs. dec-ciq-baseline.json, and quarantine bootstrap/ + tools/*.dec out of active dev (git rm -r bootstrap/ tools/*.dec -> read-only ao/tasks/legacy-quarantine/bootstrap/) so active rpoyau/ao dev is 100% pure self-hosted .ao.
12. Stage A3 (Oracle Parity, Kai & aod-net Cutover): Reproduce accepted Task 13 (05f835b6) four editions (Main 58p, Manual I 6p, Manual II 5p, Manual III 3p) and 522+ exact refusals natively in .ao (retiring bind.sh, prepare.sh, and writer.dec), and run standalone Kai (<= 1,024 B) and aod-net DN02 directly on ao substrates.


5. Formal .ao Core EBNF (126 Reachable Rules, Global derivations == 1)



(* spec/grammar/ao.ebnf — Unified Unambiguous a|Ω (.ao) Grammar *)


(* Entry point: module. 126 reachable rules, global derivations == 1. *)


module          = [ doc ], substrate_decl, { import_decl }, top_decl, { top_decl } ;
doc             = docstring, eol ;
substrate_decl  = "substrate", ( "pure" | "host" | "surface" ), eol ;
import_decl     = "import", string, [ "as", id ], eol ;


top_decl        = map_decl | type_decl | record_decl | rule_decl
                | scope_decl | view_decl | layout_decl | binding_decl
                | figure_decl | wiring_decl | edition_decl ;


map_decl        = "map", path, "from", id, "to", id, "as", type_expr, eol ;




(* 1. Five Orthogonal Primitives, Static open<T> (E20), ADTs, Records & Rules *)


type_expr       = ( "soliton" | "open" ), "<", type_expr, ">"


                | "store", "<", type_expr, ",", uint, ">"
                | id ;


type_decl       = "type", id, ":", eol,
                  indent, [ doc ], variant_decl, { variant_decl }, dedent ;
variant_decl    = "|", id, [ "(", type_list, ")" ], eol ;
type_list       = type_expr, { ",", type_expr } ;


record_decl     = "record", id, ":", eol,
                  indent, [ doc ], field_sig, { field_sig }, dedent ;
field_sig       = id, ":", type_expr, eol ;


rule_decl       = "rule", id, "(", [ param_list ], ")", ( "->" | "→" ), type_expr, ":", eol,
                  indent, [ doc ], rule_body, dedent ;
param_list      = param_item, { ",", param_item } ;
param_item      = id, ":", type_expr ;


rule_body       = { let_stmt }, ( "yield", expr, eol
                                | "resonate", expr, ":", eol, indent, res_arm, { res_arm }, dedent ) ;
let_stmt        = "let", id, "=", expr, eol ;
res_arm         = "|", res_pat, ( "=>" | "⇒" ), ( expr, eol | eol, indent, rule_body, dedent ) ;
res_pat         = "0_D" | "0_H" | string | trit_lit | uint
                | "(", id, "|", ( "0_H" | id ), "|", id, ")"






                | id, ( "⊢" | "|-" ), id
                | id, [ "(", id_list, ")" ] ;




(* 2. Multi-Frame Self-Pruning Wave Scope at Relational Fractal-Tesseract `addr` *)


scope_decl      = ( "scope" | "field" ), id, [ "at", addr_spine ], "over", window, ":", eol,
                  indent, [ doc ],
                  { scope_hdr },
                  stage_or_lift, { stage_or_lift | blocked_blk },
                  [ audit_blk ], [ quarantine_blk ],
                  dedent ;
addr_spine      = ( id | uint | trit_lit ), { ( "⊢" | "|-" ), ( id | uint | trit_lit ) } ;
window          = "(", uint, ",", ( uint | "open" ), "]" ;


scope_hdr       = enclose_decl | cadence_decl | port_decl | input_decl
                | const_decl | carrier_decl | store_decl
                | rcd_edge_decl | link_edge_decl | ring_decl | boundaries_decl ;


enclose_decl    = "enclose", enclose_item, { ",", enclose_item }, eol ;
enclose_item    = id, "as", id ;
cadence_decl    = "cadence", "on", ( "cut" | "crossing" | "closure" | "beat" ), "of", id_list, eol ;
port_decl       = ( "in" | "out" | "tap" ), path, "as", type_expr, eol ;
input_decl      = "input", id, "as", type_expr, eol ;
const_decl      = ( "num" | "literal" | "group" ), id, "=", expr, eol
                | "nuclide", id, "=", nuclide_lit, eol ;
carrier_decl    = "carrier", id, "as", type_expr, "=", expr, eol ;
store_decl      = "store", id, "of", type_expr, "cap", uint, eol ;


rcd_edge_decl   = id, "--(RCD)-->", id, eol ;
link_edge_decl  = id, "-->", id, eol ;
ring_decl       = "ring", id, "<~(", expr, ")~>", "(", id, ",", id, { ",", id }, ")", eol ;
boundaries_decl = ( "boundaries" | "flow" ), id, order_op, id, { order_op, id }, eol ;
order_op        = "→" | "->" ;


stage_or_lift   = stage_blk | lift_blk ;
stage_blk       = "at", id, ":", eol,
                  indent, [ doc ], stmt, { stmt }, dedent ;
lift_blk        = "lift", id, "from", id, "to", id, "radix", ( "4" | "8" ), ":", eol,
                  indent, [ doc ], stmt, { stmt }, [ expose_top_stmt ], dedent ;
blocked_blk     = "on", "block", id, ":", eol,
                  indent, [ doc ], offer_stmt, { offer_stmt }, dedent ;


stmt            = send_stmt | recv_stmt | unspool_stmt | shed_stmt
                | commit_stmt | offer_stmt | refuse_stmt ;


send_stmt       = "respool", expr, effect_op, ( "next" | "observe" ), path, eol ;
recv_stmt       = "unspool", path, effect_op, ( "next" | "observe" ), bind_target, eol ;
unspool_stmt    = "unspool", expr, "into", "(", id, "|", ( "0_H" | id ), "|", id, ")", effect_op, "next", id, eol ;
shed_stmt       = "shed", expr, "at", expr, effect_op, ( "next" | "observe" ), bind_target, eol ;


commit_stmt     = expr, effect_op, live_or_obs, bind_target, eol ;
offer_stmt      = expr, effect_op, "offer", id, eol ;
refuse_stmt     = predicate, ( "⊣" | "-|" ), id, eol ;
expose_top_stmt = "expose_top", "when", predicate, eol ;


effect_op       = "⇒" | "=>" ;
live_or_obs     = "next" | "closure" | "beat" | "observe" ;
bind_target     = id | "(", id, ",", id, ")" ;


audit_blk       = ( "audit" | "verify" ), ":", eol,
                  indent, [ doc ], predicate, eol, { predicate, eol }, dedent ;
quarantine_blk  = "quarantine", id, ":", eol,
                  indent, [ doc ], qext_stmt, { qext_stmt }, dedent ;
qext_stmt       = obs_bind_stmt
                | id, ( "⊣" | "-|" ), id, "until", predicate, eol
                | "note", string, eol ;


(* 3. Passive Surface & Full Folio Declarations (`substrate surface`: V04 = 304) *)


view_decl       = "view", id, "over", id, [ "at", addr_spine ], "over", window, ":", eol,
                  indent, [ doc ],
                  { enclose_decl | cadence_decl | tap_port_decl | boundaries_decl },
                  view_stage, { view_stage },
                  [ audit_blk ], [ quarantine_blk ],
                  dedent ;
tap_port_decl   = "tap", path, "as", type_expr, eol ;
view_stage      = "at", id, ":", eol,
                  indent, [ doc ], view_stmt, { view_stmt }, dedent ;
view_stmt       = tap_recv_stmt | obs_bind_stmt | surface_stmt ;
tap_recv_stmt   = "tap", path, effect_op, "observe", bind_target, eol ;


obs_bind_stmt   = expr, effect_op, "observe", id, eol ;


surface_stmt    = "surface", surface_kind, "of", qual_id_list, [ flag_clause ], eol
                | "surface", "gates", "of", "audit", eol ;
surface_kind    = "topology" | "crossings" | "closures" | "waves" | "ledger" | "trace" ;
flag_clause     = "flag", "when", predicate ;


layout_decl     = "layout", id, [ "from", id ], ":", eol,
                  indent, [ doc ], prop_row, { prop_row }, dedent ;
binding_decl    = "binding", id, "over", id, ":", eol,
                  indent, [ doc ], bind_row, { bind_row }, dedent ;
bind_row        = "read", id, "from", qual_id, "as", type_expr, eol
                | "require", predicate, eol ;
figure_decl     = "figure", id, [ "over", id ], ":", eol,
                  indent, [ doc ], prop_row, { prop_row }, dedent ;
prop_row        = id, expr, { ",", expr }, eol ;


edition_decl    = "edition", id, ":", eol,
                  indent, [ doc ], edition_stmt, { edition_stmt }, dedent ;
edition_stmt    = "title", string, eol
                | "use_layout", id, eol
                | "owners", string, eol
                | "navigation", ( "local" | string ), eol
                | "include", id_list, eol
                | "embed", qual_id, eol
                | "audit_all", id_list, eol
                | "anchor", string, eol
                | "text", string, eol
                | "relation", string, string, eol
                | "equation", string, string, eol
                | "report", qual_id, uint, string, eol
                | "reference", string, string, eol
                | "citations", string, ":", string_list, eol
                | "receipt", "graph", eol
                | heading_blk
                | table_blk
                | chart_blk
                | use_fig_stmt
                | quarantine_blk ;


heading_blk     = ( "part" | "section" | "subsection" | "paragraph" ), string, ":", eol,
                  indent, [ doc ], edition_stmt, { edition_stmt }, dedent ;
table_blk       = "table", string, [ "over", id ], ":", eol,
                  indent, [ doc ], table_stmt, { table_stmt }, dedent ;
table_stmt      = "caption", string, eol
                | "columns", string_list, eol
                | "widths", expr_list, eol
                | "anchor", string, eol
                | "map_labels", id, ":", string_list, eol
                | "project", qual_id, "stride", uint, ":", string_list, eol ;
chart_blk       = ( "ledger" | "rings" | "timeline" ), id, ":", eol,
                  indent, [ doc ], chart_stmt, { chart_stmt }, dedent ;
chart_stmt      = "anchor", string, eol
                | "describe", string, eol
                | "caption", string, eol
                | "keys", string_list, eol
                | "columns", string_list, eol
                | "map_labels", id, ":", string_list, eol
                | "project", qual_id, "stride", uint, ":", string_list, eol ;
use_fig_stmt    = "show_figure", string, "use", id,
                  ( ":", eol, indent, prop_row, { prop_row }, dedent | eol ) ;
string_list     = string, { ",", string } ;


(* 4. Host Supervisor & Mounted Plan 9 /ctl Wiring (`substrate host`, 0 aod::sys) *)
wiring_decl     = "wiring", id, ":", eol,
                  indent, [ doc ], wiring_stmt, { wiring_stmt }, dedent ;
wiring_stmt     = "mount", endpoint, "at", path, "as", type_expr, eol
                | "connect", id, path, "to", id, path, "as", type_expr, eol
                | "ctl", path, "set", "(", opt_list, ")", eol
                | "deploy", id, "to", endpoint, eol ;
endpoint        = id, [ "(", [ opt_list ], ")" ] ;
opt_list        = opt_item, { ",", opt_item } ;
opt_item        = id, "=", expr ;


(* 5. Stratified Unambiguous Predicates (Disjoint from value `expr`) *)
predicate       = disj_pred ;
disj_pred       = conj_pred, { ( "∨" | "or" ), conj_pred } ;
conj_pred       = not_pred, { ( "∧" | "and" ), not_pred } ;
not_pred        = ( "¬" | "not" ), not_pred
                | "(", predicate, ")"
                | qual_id, ( "==" | "!=" ), nuclide_lit
                | expr, cmp_op, expr ;
cmp_op          = "==" | "!=" | "<=" | ">=" | "<" | ">" | "≡" | "===_dig" ;




(* 6. Stratified Value Expressions (Relational `⊢`, Six Cell Projectors, 0 Arrays/Floats) *)
expr            = worldtube_expr ;
worldtube_expr  = contact_expr, [ "@>", contact_expr ] ;
contact_expr    = topo_expr, [ ( "⋈" | "><" ), topo_expr ] ;
topo_expr       = add_expr, { topo_op, add_expr } ;
topo_op         = "↦" | "|->" | "↔" | "<->" | "⇝" | "~>" | "@" | "↠" | "->>" ;


add_expr        = mul_expr, { add_op, mul_expr } ;
add_op          = "+" | ".+" | "-" | ".-"
                | "⊕" | "@+" | "∖" | "\\"
                | "⊖₃" | "@-3" | "⊖_tv" | "@-tv" ;


mul_expr        = cluster_expr, { mul_op, cluster_expr } ;
mul_op          = "*" | ".*" | "/" | "./" | "÷" | "div" | "%" | "⋅" | "dot" ;


cluster_expr    = bath_expr, { ( "∥" | "||" ), bath_expr } ;
bath_expr       = link_expr, { "~", link_expr } ;
link_expr       = cut_expr, { ( "—" | "--" | "===" ), cut_expr } ;
cut_expr        = fuse_expr, { "|", fuse_expr } ;


fuse_expr       = addr_expr, { "++", addr_expr } ;
addr_expr       = group_expr, { ( "⊢" | "|-" ), group_expr } ;


group_expr      = range_expr, { ( ";" | "∶" | ":" ), range_expr }, [ "yro" | ":ring" ] ;
range_expr      = unary_expr, [ "..", unary_expr ] ;


unary_expr      = prefix_op, unary_expr | pow_expr ;
prefix_op       = "∂" | "@d" | "∑" | "sum" | "#" | "-" ;


pow_expr        = postfix_expr, [ "^", unary_expr ] ;


postfix_expr    = primary_expr, { postfix_op } ;
postfix_op      = ".", id | "↑" | "^kick" | "↓" | "vkick" ;




primary_expr    = uint | trit_lit | string
                | "0_D" | "0_H" | "0_sym" | "α" | "Ω"
                | "↺" | "flip0H" | "⊙" | "pass0"
                | branch_triple
                | id, "(", [ expr_list ], ")"
                | "(", expr, ")"
                | id ;


expr_list       = expr, { ",", expr } ;
branch_triple   = ( "⟨" | "<|" ), expr, ",", expr, ",", expr, ( "⟩" | "|>" ) ;
id_list         = id, { ",", id } ;
qual_id         = id, { ".", id } ;
qual_id_list    = qual_id, { ",", qual_id } ;




id              = ? ID ? ;         (* [A-Za-z_][A-Za-z0-9_]* \ { "and", "or", "not", "div", "dot", "sum", "yro", "vkick", "flip0H", "pass0" } ; decl keywords contextual *)
path            = ? PATH ? ;       (* cleanname (/seg)+ ; //, ./, ../ trap C02=202 *)


uint            = ? UINT ? ;       (* 0 | [1-9][0-9]* ; floats/sci/0o... trap C01=201 *)
trit_lit        = ? TRIT ? ;       (* 0t[+0-]+ balanced ternary literal *)
nuclide_lit     = ? NUCLIDE ? ;    (* Z.N allowed ONLY in nuclide decl & ==/!= predicate *)


string          = ? STRING ? ;     (* single-line UTF-8 JSON scalar -> immutable ro_lit soliton *)


docstring       = ? DOCSTRING ? ;  (* """ ... """ passive AST block; # space / // trap C06=206 *)
eol             = ? EOL ? ;
indent          = ? INDENT ? ;
dedent          = ? DEDENT ? ;
6. Reconciled 64-Byte Per-SELF Soliton Cell, Relational addr, Branchless POPCNT & DPS Two-Cursor Arena ABI
Every aggregate value, Plan 9 /path I/O stream chunk, encoded payload, and string literal lowers to fixed-width, 64-byte naturally aligned cells (0x00..0x3F, 13 naturally aligned fields) inside a pre-faulted two-cursor DPS per-SELF self-pruning arena while preserving d|c Gen-4's 8 B [63:62]-tagged register execution (M_LO_31 = 0x1555555555555555, 6-op branchless ANDN+POPCNT lane counts) inside 150/156/200-byte W^X RW -> RX loops:


Byte Offset
	Field
	Type / Width
	Invariant & Silicon Role
	0x00 - 0x01
	trit_lanes
	u16
	Preserves d|c 2-bit lane encoding (00 = 0_D burnable dwell, 01 = +1, 10 = -1, 11 = 0_H permanent carry-barrier hinge invariant under 01 <-> 10 chiral flip). Each 4-lane nibble encodes one Q_4 tesseract k-cell (16/32/24/8/1 = 81 = 3^4, .grade).
	0x02 - 0x03
	phase_flags
	u8 + u8
	phase_mode: 0x00 = DWELL_0D, 0x01 = E2_PLUS (seated +1), 0x02 = E2_MINUS (seated -1), 0x03 = HINGE_0H, 0x04 = E2_OPEN (open<T>[0_D, 0_H] unseated pass, 0 local bips, .n_open). flags: bit 0 sha256_valid, bit 1 retained_0H (1 = bottom-up DPS ring, 0 = top-down 0_D/E20 cut-scratch), bit 2 ro_lit.
	0x04 - 0x05
	rank
	u16
	Balanced wavelet pyramid height R in 0..32; R > 32 traps V03 = 303. Worst-case stack depth at <= 256 B/frame is 33 * 256 B = 8,448 B (8.25 KiB << 2,048 KiB / 8,192 KiB).
	0x06 - 0x07
	reserved_0
	u16
	Zero-filled alignment hinge (must == 0; misaligned cell address != 0 (mod 64) traps V05 = 305).
	0x08 - 0x0B
	leaf_count
	u32
	Exact occupied non-0_D cell count #x / x.cells (n_leaves >= 0, supports arbitrary non-2^R sizes across Main and Manuals I–III; 0_D occupies 0 cells).
	0x0C - 0x0F
	lineage_count
	u32
	Distinct non-aliased certified wave lineages x.lineages = n(f) (>= 1 reclosure bip), driving zero-float symbolic weight(f) = n(f) log n(f) (C07 = 207 rejects O(n(f)^2) cliques) and RC-014 anti-forgery.
	0x10 - 0x13
	cut_epoch
	u32
	Frame cut epoch enabling 1-cycle top-down 0_D/E20 cut-scratch reset (cut_epoch += 1; scratch_ptr = arena_end) and O(1) sliding (u, v] modular ring horizon eviction.
	0x14 - 0x17
	rel_addr
	u32
	Packed relational fractal-tesseract addr (a ⊢ e): [31:29] octave rank r (0..7), [28:26] incoming E_4 hinge ancestry e_in, [25:2] 6 nested Q_4 Z-order nibbles, [1:0] boundary role (00=Null, 01=SELF, 10=BETWEEN H1, 11=NOT-SELF; cross-SELF dereference or >= H2 direct contact traps V05 = 305).
	0x18 - 0x1F
	sha256_lo
	u64
	Low 64 bits of canonical native SHA-256 structural digest (lazy/cut-committed; zero foreign BLAKE3).
	0x20 - 0x27
	slot0_or_left
	u64
	rank > 0: relative byte offset to left child cell in same SELF arena (DPS firewall V05/V06: retained_0H == 1 parent never points to retained_0H == 0 scratch). rank == 0: inline [63:62]-tagged 8 B register word 0 (00 31-trit int, 01 inline 0_H Duon word, 10 rational num, 11 sub-handle).
	0x28 - 0x2F
	slot1_or_right
	u64
	rank > 0: relative byte offset to right child cell. rank == 0: inline [63:62]-tagged 8 B word 1 (exact rational denominator or packed trits 32..62).
	0x30 - 0x37
	slot2_or_hinge
	u64
	rank > 0: additive signed branch counts (n_plus: u32, n_minus: u32) across 0_H enabling single-cache-line O(1) window current J(omega) = (N_plus - N_minus) / (v - u), standing Duad burden (N_plus == N_minus > 0), and five-regime window detection. rank == 0: inline [63:62]-tagged 8 B word 2.
	0x38 - 0x3F
	sha256_hi_or_w3
	u64
	High 64 bits [127:64] of native SHA-256 structural prefix when sha256_valid == 1 (or 4th inline 8 B word on scratch rank == 0 leaves).
	13.