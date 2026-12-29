# Horae backlog

[Atlas v1 dependency backlog and release checklist](docs/atlas-v1-handoffs.md)

<a id="horae-tiny-explicit-prefactors"></a>
## HORAE-TINY-EXPLICIT-PREFACTORS — Preserve tiny-step stage and output increments [patch]
- Baseline `6155656e`: explicit midpoint loses the intermediate state and RK4 loses the final increment when a weighted duration underflows before the stage slope is applied.
- Oracle: constant-rate analytic increments and the midpoint callback state, including a rounded stage clock distinct from the state calculation. See [checklist](checklist.md#stable-release-checklist).
- Scope: binary32/binary64 explicit tableaus; reduced-precision behavior and implicit methods are separate.

<a id="horae-stable-provider-consumer"></a>
## HORAE-STABLE-PROVIDER-CONSUMER — Qualify the released provider range with a consuming integrator [major] — todo
- priority: verification; milestone: M-stability; needs: none; scope: `gap_audit.md`, `examples/provider_boundary.rs`, `tests/main/provider_boundary.rs`; basis: `6dbe9a1cdb73`.
- Outcome: "Qualify the released provider-range contract and M-stability examples using a real consuming integrator. Record exactly which MSRV, feature and SemVer checks ran." ([checklist](checklist.md#stable-release-checklist))
- Oracle: a clean external Cargo project pinned to a merged consumer revision steps through released `horae-time` with typed values and passes its own value assertions; the record names each MSRV (1.95), feature (`--no-default-features`, `--all-features`) and `cargo semver-checks` run, and each that could not run with its reason.
- Existing evidence: resolution-only consumers in [the baseline](gap_audit.md#incremental-release-baseline); no stepping consumer is recorded beyond the Helios helical value test.
- Also: exercise rejected and accepted steps in that consumer and record solution, time and step history after a rejection (checklist 0.5.0 entry; the in-crate slice is `tests/main/adaptive_march.rs`).
- Next: run the matrix against the released archive and append the record to the baseline section.

<a id="horae-stable-step-atomicity"></a>
## HORAE-STABLE-STEP-ATOMICITY — Decide and test the output contract of a failed step [patch] — todo
- priority: verification; milestone: M-stability; needs: none; scope: `src/integration/stepper.rs`, `tests/main/fixed_step.rs`, ADR 0001; basis: `6dbe9a1cdb73`.
- Outcome: the Rustdoc of `step_into` and `step_embedded_into` states what `output` holds after `Err`, and a test asserts it; serves the M-stability exit "leave the caller's output untouched when an explicit step fails".
- Finding (unreproduced): `combine` writes `output` (`src/integration/stepper.rs:65`, `:118`) before `start.advance(step)` can return `StepError::Time` (`:73`, `:130`), so a method whose last stage time is below the end instant (Euler, Midpoint) may leave `output` written on `Err`; stage failures and dimension errors leave it untouched.
- Decision needed: recommended is "untouched on every `Err`" (compute `end` before `combine`; no signature change); the alternative documents `output` as unspecified on `Err`.
- Oracle: Euler step with a finite start and step whose sum overflows returns `StepError::Time` and leaves a sentinel `output` bitwise unchanged. The test is `a_failed_step_leaves_the_output_untouched` in `tests/main/fixed_step.rs`; the M-stability exit runs it by the exact name `fixed_step::a_failed_step_leaves_the_output_untouched`.

<a id="horae-stable-critical-features"></a>
## HORAE-STABLE-CRITICAL-FEATURES — Map every critical requirement to passing evidence [major] — todo
- priority: verification; milestone: M-1.0; needs: horae-stable-provider-consumer, horae-stable-step-atomicity; basis: `6dbe9a1cdb73`.
- Outcome: "Block 1.0 until every critical feature is fully implemented through the supported product path. Map each critical requirement, including time advancement, integration order and rejected-step recovery, to implementation and passing acceptance evidence on the release candidate. Any missing implementation or required result keeps this item open." ([checklist](checklist.md#stable-release-checklist))
- Oracle: a requirement-to-test table in the book or `gap_audit.md`, each row naming an existing test that passes at the release candidate; a requirement without one is a filed item.
- Existing evidence: order refinement `tests/main/fixed_step.rs` and `tests/main/order_of_accuracy.rs`; rejected-step recovery `tests/main/adaptive_march.rs`; invalid order `tests/main/adaptive_order_contract.rs`.
- Next: enumerate the critical requirements from [ADR 0004](docs/adr/0004-release-scope-1-0.md) and the README.

<a id="horae-stable-freeze"></a>
## HORAE-STABLE-FREEZE — Freeze, release-candidate and stable promotion [major] — blocked
- priority: verification; milestone: M-1.0; needs: horae-stable-critical-features; basis: `6dbe9a1cdb73`.
- Outcome: "**1.0.0-beta.1 → 1.0.0-rc.1 → 1.0.0.** Freeze the supported surface at beta. The packaged integrator reproduces the declared order and leaves caller-visible state consistent after a rejected step. Repeat the applicable exits on the exact RC before stable promotion. Run the [release scope](docs/adr/0004-release-scope-1-0.md) exits and attach reviewed, exact-revision evidence for this member’s [Atlas qualification criteria](https://github.com/ryancinsight/atlas/blob/17b0124a7548ad81e817284afc5cb115c1d1bc78/docs/parity/repositories.json)." ([checklist](checklist.md#stable-release-checklist))
- Oracle: ADR 0004 exits and the SemVer and package gates pass at the exact beta, RC and stable revisions.
- Blocker: release authority for each version and publication; re-open trigger: `horae-stable-critical-features` merged and M-stability closed.

<a id="horae-scalar-scope-reduced-precision"></a>
## HORAE-SCALAR-SCOPE-REDUCED-PRECISION — Decide the scalar set the public bounds admit [major] — todo
- priority: verification; milestone: M-coherence; needs: none; scope: `src/integration`, `src/adaptive`, `docs/book`, `docs/adr/0003-public-provider-boundary.md`; basis: `056714220c0a798de5281bafcd38fb34fe988df3`.
- Milestone: M-coherence plans 0.5.0, a new minor above the `v0.4.0` tag, so a 0.x break is admitted there.
- Outcome: the public scalar bounds and the tests name one scalar set; the book states it once.
- Finding: `step_embedded_into` (`src/integration/stepper.rs:101`) and `AdaptiveController` (`src/adaptive/controller.rs:62`) bound on `FloatElement`; Eunomia 0.12.1 implements it for six reduced-precision formats (F16, Bf16, Bf8, Bf4, F8, F4) beyond f32, f64, F32, F64 (reviewer reading of `eunomia` `src/impls`, unverified here), and the march test instantiates only f32, F32, f64, F64. `docs/book/explicit_systems.md:80` reads "Horae is generic over any `FloatElement` scalar: currently `f64` and `f32`."; `docs/book/adaptive.md:169` reads "The adaptive controller is generic over `FloatElement`, supporting both `f64` and `f32`."; ADR 0003 says "native and wrapped f32/f64".
- Oracle: either [major] (recommended): the bounds narrow to `RealField` and a `compile_fail` doctest instantiating `step_embedded_into` at `eunomia::F16` fails to compile; or [patch]: the march and controller tests instantiate every admitted format with tolerances derived per format. Either way the book and ADR 0003 state the same set.
- Next: read the resolved Eunomia `RealField` and `FloatElement` impl lists, then take the narrowing option unless a consumer needs a reduced format.

<a id="horae-scheduled-march-example"></a>
## HORAE-SCHEDULED-MARCH-EXAMPLE — March one checked integration through every seam [patch] — todo
- priority: feature; milestone: M-coherence; needs: none; scope: `examples/scheduled_march.rs`, `examples/ordered_decay.rs` (deleted), `docs/book/examples/`, `docs/book/SUMMARY.md`, `README.md`, `.github/workflows/ci.yml`; basis: `aded4be92f0bbbaca05fdc3066e775c9282f32a5`.
- Outcome: the M-coherence exit `cargo run --locked -p horae-time --example scheduled_march` exits 0 only when every value below holds. The example replaces `ordered_decay`, which prints without asserting (`examples/ordered_decay.rs:61-69`) and passes a literal error to `assess` (`:56-57`). All arithmetic is f64, with `u = f64::EPSILON / 2`, and each phase prints one line after its asserts under the file-level `#![expect(clippy::print_stdout, reason = "example stdout is the deliverable")]` that `ordered_decay.rs:3` carries.
- Phase 1: integrate `y' = 5t^4` (evaluate `5.0 * t * t * t * t`) from `y(0) = 0` with `DormandPrince` through `step_embedded_into`. Use `AdaptiveController::new(1e-8, 1e-8, 0.9, 0.2, 5.0)`, `assess::<5>(step, |estimate|, |y_next|)` and `EventSchedule` events `[0.5, 1.0]`. The first proposal is 1.0, and every proposal goes through `clip_step`. A Reject retries from the same state at `suggested_step`, and an Accept continues from `report.end()`. Assert at least one `StepDecision::Reject`. Assert that every accepted step whose clip carries an event ends with `report.end()` equal to `clip.event()` bitwise, and that such landings occur at 0.5 and at 1.0. At each event `E`, with `N_E` accepted steps so far, assert `|y - E^5| <= u·E^5·(198 + 10·N_E)`.
- Phase 2: from `t = 1` with phase 1's `y`, assert `SubcyclePlan::<4>` `child_step(0.5)` is 0.125 bitwise. Take four `Rk4` `step_into` steps and assert the end is 1.5 bitwise and `|Δy - (1.5^5 - 1 + 1/196608)| <= 427u`.
- Phase 3: integrate `y' = -1000y` (Jacobian -1000) with `step_implicit_into(BackwardEuler)` from `t = 1.5`, `y_n = 1`, `h = 0.5`, tolerance `1e-9`. Assert the end is 2.0 bitwise, `0 < y <= 1` and `|y - 1/501| <= 1501·f64::EPSILON`. Assert `Euler` `step_into` from the same state returns -499 bitwise.
- Derivation (put it in the example's doc comment). Phase 1: Dormand–Prince has order 5, so its weights integrate degree-4 integrands exactly, and the march equals `t^5` up to rounding. The stage time has relative error 3u, so `k` has 16u and each weighted term `h·b·k` has 19u. Each nonzero-weight fused add rounds by u relative to `|y| + h·Σ|b|·|k|`. Each accepted step also starts from the rounded end `fl(t_n + h)`, a shift of at most `u·E` at rate at most `5E^4`, which adds `5u·E^5` per step. With `Σ|b| = 5579/3392`, `|k| <= 5E^4`, march length E and S = 5 nonzero weights, the total is `u·((19 + S)·Σ|b|·5E^4·E + S·N_E·E^5 + 5·N_E·E^5)`, which is at most `u·E^5·(198 + 10N_E)`.
- Derivation, landing and phases 2 and 3. Landing: an Accept needs `κh^5 <= 2e-8`, with `κ = 71/54000` taken from the tableau's weights. That gives `h <= 0.11`, so each landing step starts within a factor two of its event, where Sterbenz makes `clip_step` reconstruct the event exactly (`src/events/schedule.rs:69-71`). Phase 2: RK4 on a state-free rate is Simpson's rule, whose error on `5t^4` is `+h^5/24` per step, so four steps of 1/8 give `1/196608`. Rounding is `(23·25.3125·0.5 + 4·4·7.6 + 6.6 + 6.6)u`, below 427u. Phase 3: backward Euler gives `y_n/(1 + 500)`. One Newton correction from the explicit-Euler predictor -499 has the exact residual -250000, so `Δ = 250000/501`, rounded once. `src/integration/implicit.rs:213-217` bounds the error by `3ε·(|Δ| + |y| + |y_n|) = 3ε·250502/501`, about 1500.01ε, and the rounding of `1/501` adds `ε/1002`. The total is about 1500.02ε, and 1501 covers the second-order terms.
- Oracle: the exit command exits 0 at the head. Each single mutation, run once and reverted with the result recorded in the PR, must make it exit nonzero: DP `B[5]` 11/84 to 11/85 (`src/integration/tableau/methods.rs:95-103`); RK4 `C[1]` 0.5 to 0.4 (`:44`); the decision at `src/adaptive/controller.rs:152` forced to Accept; `implicit.rs:368` `diagonal - h` changed to `diagonal + h`. `git grep -n ordered_decay -- ':!backlog.md' ':!gap_audit.md' ':!checklist.md'` prints nothing. The hits left in `gap_audit.md` and `checklist.md` sit in the dated 2026-08-20 audit records of what the file held then, and stay. CI runs the example in place of `ordered_decay` (`.github/workflows/ci.yml:113`).
- Next: write the example. Replace `docs/book/examples/ordered_decay.md` with `scheduled_march.md`, using the same `{{#include}}` and `# extern crate` lines, then update `SUMMARY.md:6`, `README.md:120,179` and CI. Leave the dated audit records in `gap_audit.md` and `checklist.md` as written.

<a id="horae-failed-step-recovery-example"></a>
## HORAE-FAILED-STEP-RECOVERY-EXAMPLE — Recover a march from failed steps with the output untouched [patch] — todo
- priority: feature; milestone: M-stability; needs: horae-stable-step-atomicity; scope: `examples/failed_step_recovery.rs`, `docs/book/examples/failed_step_recovery.md`, `docs/book/SUMMARY.md`, `README.md`, `.github/workflows/ci.yml`; basis: `aded4be92f0bbbaca05fdc3066e775c9282f32a5`.
- Outcome: the M-stability exit `cargo run --locked -p horae-time --example failed_step_recovery` exits 0 only when each failed `step_into` leaves the caller's output bitwise unchanged and the march finishes on closed-form values. The example is f64, uses `Midpoint`, prints one line per case after its asserts, and carries the same file-level `#![expect(clippy::print_stdout, reason = "example stdout is the deliverable")]`.
- System: `Reservoir { rate }` with `y' = -rate·y`. Its `evaluate` returns its own error `Drained` for any stage state `<= 0`. Before every call expected to fail, set `output = [-1.0]`, and after the call assert `output[0].to_bits() == (-1.0f64).to_bits()`.
- Case 1: rate 4, `t = 0`, `y = 1`, `h = 0.5`. The midpoint stage state is `1 + 0.5·0.5·(-4) = 0`, so assert `Err(StepError::System(Drained))` and an unchanged sentinel. Case 2: retry at `h = 0.25`, then take three more steps. Assert `t = 1.0` and `y = 1/16` bitwise: each step multiplies by `1 + z + z²/2 = 1/2` at `z = -1`, and every operand is dyadic, so every operation is exact.
- Case 3: rate 0, `t = 2^1023` (`f64::from_bits(0x7FE0_0000_0000_0000)`), `y = 1`, `h = 2^1023`. The stage time `1.5·2^1023` is finite but the end `2^1024` is not, so assert `Err(StepError::Time(TimeError::NonFinite))` and an unchanged sentinel. Case 4: retry at `h = 2^1022` (`0x7FD0_0000_0000_0000`). Assert the end is `1.5·2^1023` (`0x7FE8_0000_0000_0000`) bitwise and `y = 1` bitwise.
- Oracle: the exit exits 0 at the head. Run once at the commit before the atomicity fix with this file added, where `combine` writes `output` at `src/integration/stepper.rs:65` before `advance` fails at `:73`; case 3 must fail there. Changing Midpoint `A[1][0]` from 1/2 to 1/3 (`src/integration/tableau/methods.rs:24`) must make case 1 fail. Record both runs in the PR. CI runs the example.
- Next: write the example after the atomicity fix lands, add the book page `docs/book/examples/failed_step_recovery.md` with a `{{#include ../../../examples/failed_step_recovery.rs}}` line followed by `# extern crate aequitas;` and `# extern crate horae;`, and list it in `SUMMARY.md` and the README.

<a id="horae-implicit-step-output"></a>
## HORAE-IMPLICIT-STEP-OUTPUT — Decide and test the output contract of a failed implicit step [patch] — todo
- priority: verification; milestone: M-coherence; needs: horae-stable-step-atomicity; scope: `src/integration/implicit.rs`, `tests/main/`; basis: `aded4be92f0bbbaca05fdc3066e775c9282f32a5`.
- Outcome: the Rustdoc of `step_implicit_into` states what `output` holds after `Err`, and a test asserts it, under the contract `horae-stable-step-atomicity` decides.
- Finding (read): `step_implicit_into` writes the explicit-Euler predictor into `output` (`src/integration/implicit.rs:310-311`) before the first Newton evaluation, so every later `Err` (`:327`, `:340`, `:360`, `:378`, `:397`) can leave `output` written. Its `# Errors` section lists the error variants and not the state of `output`. The atomicity item covers `step_into` and `step_embedded_into` only, and its M-stability exit says "explicit step".
- Decision needed: follows the atomicity item. If it chooses "untouched on every `Err`", the Newton iterate moves to workspace storage and is copied to `output` only on `Ok`; if it chooses "unspecified", the Rustdoc says so and no test asserts content.
- Oracle (for "untouched"): a `step_implicit_into` call that fails after the predictor (a system whose `evaluate` returns its own error at the end instant) from a sentinel `output` leaves it bitwise unchanged. It fails at the basis, where the predictor has overwritten the sentinel.
- Next: read the atomicity item's decision, then `ImplicitWorkspace` for a spare dimension-sized buffer; add one at construction if none exists.

<a id="horae-embedded-bound-docs"></a>
## HORAE-EMBEDDED-BOUND-DOCS — Derive the rounding bound and state the rounding of the tableau constants [patch] — todo
- priority: verification; milestone: M-coherence; needs: none; scope: `tests/main/embedded.rs`; basis: `ab442bd77bee6a5c5f93358d32cb3940d42582ae`.
- Outcome: the Rustdoc of `rounding_bound` and `STEP_ROUNDED_OPERATIONS`, and the comment above the order-condition bound, state what `EPSILON` is, derive the bound they use, and count the rounding of every tableau constant where the comparison needs it.
- Finding (read): `rounding_bound` (`tests/main/embedded.rs:234-241`) says the bound holds "under either reading of the scalar's `EPSILON`" and cites Higham, section 3.1, which was recalled and not read when written. Eunomia defines `EPSILON` as the gap between 1 and the next value (`eunomia` `src/traits/field.rs:30-31`, read), so the unit roundoff is `EPSILON / 2` and no hedge is needed.
- Finding (read): the `STEP_ROUNDED_OPERATIONS` doc (`:203-215`) counts the 28 conversions of `A` entries and weights as one rounding each and a multiply-add as two. It omits that each constant is a rational rounded to `f64` and that `scalar_fmadd` rounds once (`eunomia` `src/impls/primitives/numeric.rs:45-54`, read). In the multi-component comparison the stepper and the reference use the same `f64` constants, so only the second rounding by `T::from_f64` (`src/integration/workspace.rs:33,38`) enters it.
- Finding (read, #152 F4): the order-condition test (`:292-293`) compares `chain_coefficients` with the exact `1/k!` under `rounding_bound(COEFFICIENT_ROUNDED_OPERATIONS + 1.0, f64::EPSILON)`, and its comment counts only the reciprocal's rounding. There the `f64` constants are roundings of rationals and are not shared with the comparand. In exact rationals over the constants (`src/integration/tableau/methods.rs:62-115`; Python `fractions`, run once, not in CI) the constants alone move `c_k` from `1/k!` by -1.39e-17 at `k = 1` and by at most 3.6e-16 (`k = 2`), against bounds of 5.4e-16 to 1.6e-13: the bound covers it (largest ratio 0.005), and the comment does not say why.
- Oracle: `git grep -n -E "either reading|Higham" -- tests/main/embedded.rs` prints two lines today and nothing after; the doc of `rounding_bound` derives `(1 + u)^n - 1 <= exp(n u) - 1 <= n u / (1 - n u)` for `n u < 1` (`git grep -n "exp(n u)" -- tests/main/embedded.rs` prints one line); the doc of `STEP_ROUNDED_OPERATIONS` contains the words `rational` and `from_f64`; `sed -n '/^fn reference_polynomials_satisfy_the_order_conditions/,/^}/p' tests/main/embedded.rs | grep -c "rational"` prints 0 today and at least 1 after, the comment stating the entries on a path (at most five for the asserted `k <= 5`: four of `A` and one weight) and whether the count includes their roundings or the unit `EPSILON`, twice the unit roundoff, absorbs them; `cargo nextest run -p horae-time -E "test(embedded)"` passes.
- Careless fix: deleting the hedge and the citation without the derivation fails the `exp(n u)` grep; changing 120 without recounting is rejected by re-deriving the count from `stepper.rs`, which the doc lists; adding a number to the order-condition count without naming the entries it counts fails the `rational` grep.
- Next: replace the three comments, then recount with the fused single rounding or keep two and say it is conservative.

<a id="horae-embedded-leading-coefficients"></a>
## HORAE-EMBEDDED-LEADING-COEFFICIENTS — Pin the estimate's leading coefficients to the tableau's values [patch] — todo
- priority: verification; milestone: M-coherence; needs: none; scope: `tests/main/embedded.rs`; basis: `ab442bd77bee6a5c5f93358d32cb3940d42582ae`.
- Outcome: `reference_polynomials_satisfy_the_order_conditions` asserts the three leading coefficients of the estimate polynomial `c_k` for `k = 5, 6, 7` equal their closed-form values, instead of asserting only that `c_5` is nonzero.
- Finding (read): `tests/main/embedded.rs:310-314` asserts `leading.abs() > bound` for `c_5` alone. From the repository's tableau constants in exact rationals (computed once, not rerun in CI) `c_5 = -97/120000`, `c_6 = 39/120000`, `c_7 = -5/120000`, matching the `#152` reviewer's values. Not yet compared with the published Dormand-Prince coefficients; read them before pinning.
- Oracle: the test asserts each of `c_5`, `c_6`, `c_7` within `gamma(43, f64::EPSILON)` times the sum of the two majorant coefficients; the mutant that adds `t * (0, 0, -1420/42559, 2485/3212, -201285/170236, 1, -448/803)` to `B_EMBEDDED` leaves `c_1` to `c_4` unchanged (exact rationals) and `c_5` shifted by `-0.0191 t`: at `t = 1e-3` it passes every test of `horae-time` at the basis (62 tests, `cargo nextest run -p horae-time`), after the change it fails the new assertion.
- Careless fix: asserting `c_5 < 0` or a looser magnitude passes that mutant for small `t`; the three-value assertion at the derived bound rejects it.
- Next: add the three assertions at the derived bound; the survival of the mutant is already measured.

<a id="horae-march-f32-tolerance"></a>
## HORAE-MARCH-F32-TOLERANCE — Derive the f32 tolerances or record that the march does not pin the tableau there [patch] — todo
- priority: verification; milestone: M-coherence; needs: none; scope: `tests/main/adaptive_march.rs`; basis: `ab442bd77bee6a5c5f93358d32cb3940d42582ae`.
- Outcome: the f32 and F32 march tolerances (`single`, `absolute_tolerance 1.0e-6`, `relative_tolerance 1.0e-4`) are either derived from a stated requirement and kill the wrong coefficient `a[2][1]` (9/40 to 9/41) at f32 and F32, or the test records that no tolerance above the roundoff floor does.
- Finding (read at the basis, run): the march fails that mutant at f64 and F64 and passes at f32 and F32; the tolerances are chosen inputs (comment above `single`). Reviewer numbers, not rerun here: deviation 1.483e-6 against bound 5.576e-6 at f32.
- Derivation to do: the relative tolerance must stay above the noise floor `ESTIMATE_RESULTS * ROUNDED_OPERATIONS * (EPSILON / 2) * ENDPOINT_SCALES` (asserted in `march`, about `2.5e-5` at f32); find the least bound that floor allows and compare it with the mutant's deviation.
- Oracle: either (a) `a[2][1]` `9/40` to `9/41` in `src/integration/tableau/methods.rs` fails `adaptive_march` at f32, F32, f64 and F64, with the tolerances named constants whose docs derive them, the march still rejecting after an accept; or (b) a doc line states the least bound the floor allows and that it exceeds the deviation, and `a[2][1]` stays recorded as killed elsewhere.
- Careless fix: lowering `relative_tolerance` below the floor to force the failure trips the floor assertion in `march`; the oracle requires the floor assertion to pass.
- Next: compute the least bound at f32 from the constants, then choose (a) or (b).

<a id="horae-controller-exponent-conversion"></a>
## HORAE-CONTROLLER-EXPONENT-CONVERSION — Convert the order exponent once [patch] — todo
- priority: tightening; milestone: M-coherence; needs: none; scope: `src/adaptive/controller.rs`; basis: `056714220c0a798de5281bafcd38fb34fe988df3`.
- Outcome: `AdaptiveController::assess` converts no loop-invariant constant into `T` on a call, or the closing commit records the codegen evidence that the conversion folds at f32, F32, f64 and F64.
- Finding (read): `src/adaptive/controller.rs:161`, in the `else` arm of `:157` (a zero normalized error takes `maximum_scale`; the returns at `:136`, `:139` and `:148` precede it), evaluates `normalized_error.powf(T::from_f64(exponent_reciprocal))` on each call that computes a scale. `exponent_reciprocal` is the payload of the `Option<f64>` constant `OrderParameters::<ORDER>::EXPONENT_RECIPROCAL` (`:20`), bound at `:138` and fixed by the const `ORDER`; the controller stores no `T` value for it.
- Hypothesis (unverified): at a monomorphized call the constant folds to a `T` immediate, so the runtime cost is nil; no assembly was inspected.
- Oracle: from the repository root `sed -n '/pub fn assess/,/^    }$/p' src/adaptive/controller.rs | grep -nE "::from(_[a-z0-9_]+)?\(|\.into\(\)"` prints one hit today (the `powf` line, `:161` of the file) and nothing after, a conversion made once in `new` being accepted; or the closing commit message records the `--emit=asm` listing of `assess::<5>` at f32, F32, f64 and F64 showing the exponent as an immediate, and the item is deleted.
- Next: inspect the codegen first; only a listing that shows a runtime conversion calls for a design change (a stored `T` value cannot depend on the call's `ORDER`).

<a id="horae-march-smallest-normal"></a>
## HORAE-MARCH-SMALLEST-NORMAL — Take the march's smallest normal value from the scalar [patch] — blocked
- priority: verification; milestone: M-coherence; needs: none; scope: `tests/main/adaptive_march.rs`; basis: `ab442bd77bee6a5c5f93358d32cb3940d42582ae`.
- Outcome: the generic march obtains the smallest positive normal value of `T` from the scalar, not from per-width data in `Parameters`.
- Finding (read): `Parameters::smallest_normal` (`tests/main/adaptive_march.rs:80-81`) is set per width (`:457` `f64::from(f32::MIN_POSITIVE)`, `:462` `f64::MIN_POSITIVE`) and feeds `stall_limit` (`:176-184`, called at `:232`), because `RealField` of Eunomia 0.12.1 (`src/traits/field.rs:17-31`: PI, TAU, FRAC_PI_2, E, LN_2, SQRT_2, EPSILON) has no such constant; its `:50` reads "Not the smallest positive normal value (`MIN_POSITIVE`)". Eunomia origin/main `bd1029f36802bf6a67cf6e8735c8c33d23427db0` has the same `field.rs:17-31` and `:50`, and a search of every file under `crates/eunomia/src/traits` for `MIN_POSITIVE|min_normal|smallest|least positive|tiny` hits only doc comments (`field.rs:50`, `float.rs:89,343,380,441`, `float/power.rs:64,113`).
- Blocker: Eunomia exposes no smallest-positive-normal constant on its field traits; re-open trigger: a Eunomia release that does, resolved in this repository's lock.
- Oracle: `git grep -n -E "(f32|f64)::MIN_POSITIVE" -- tests/main/adaptive_march.rs` prints lines 457 and 462 today and nothing after, `Parameters` (`:77-82`) has no smallest-normal field, no loop in the test derives the value, no test-local trait supplies it per width, and the value comes from the Eunomia constant resolved in the lock; `cargo nextest run --workspace -E "test(adaptive_march)"` passes at f32, F32, f64 and F64.
- Next: replace the field with the scalar's constant once the release is locked.

<a id="h-civil-time-001"></a>
## H-CIVIL-TIME-001 — Supply Atlas dates and wall-clock timestamps [minor] — todo

- priority: architecture; milestone: M-coherence; scope: horae-civil-time 0.1.0 and first-party report consumers.
- outcome: reuse Gregorian rules, exact UTC timestamps, and RFC 3339 records across RITK, Kwavers, CFDrs, and Hermes.
- evidence: all six calendar and timestamp contract tests pass, including the
  146,097-day Gregorian cycle and existing UTC JSON. Warning-denied all-feature
  Clippy and the Rust 1.95 no-std serde build pass.
- next: verify the isolated consumers and confirm fresh Git source resolution
  when the provider commit is available to those consumers.


<a id="h-provider-range-20261019"></a>
## H-PROVIDER-RANGE-20261019 — Current and next provider admission [patch] — blocked

- Priority: correctness;target:0.2.2;scope:requirements,versions,lock and records only.
- milestone: M-coherence.
- [x] Preserve current lower bounds and all Rust/test/policy bytes.
- [x] Verify baseline resolver refusals and four real current/future typed consumer cohorts.
- [x] Pass current native,strict,docs,MSRV and explicit patch API gates.
- [ ] Complete standard-package,exact-head independent review and hosted gates.
- [ ] Coordinate final canonical provider ordering;retain actual publication/auth holds.
- Basis:`docs/verification/provider-range-bridge.md`;no older source pin or policy exception.


## Integration renewal — 2026-10-17 [patch]

PR #101 integrates the coherent 0.2.0 provider tree at
[accepted main](https://github.com/ryancinsight/horae/commit/ab42e5707a3b9a3cc080cfbbb8aa8e36bd4fc56f) with the independently reviewed
tree, passing main CI/ADR and automatic Pages. The pending publisher selects
nothing because horae-time remains unpublished; no publication tag exists.
The isolated invalid-order rebase preserves its reviewed production fix and
regression leaf byte for byte, keeps all current main provider/registry pins,
and reserves 0.2.1 as the next patch after the frozen 0.2.0 first-publication
candidate. This does not claim 0.2.0 is published. The original checkout and
first-publication handoff remain unchanged. Fresh exact-head verification and
independent review are renewed separately; acceptance stays held until the
reviewed 0.2.0 publication is verified. Historical 0.1.1 evidence below belongs
to the original old-provider head and does not certify this rebased head.


<a id="h-adapt-order-range-001"></a>
## H-ADAPT-ORDER-RANGE-001 — Preserve invalid-order error contract [patch] — blocked

- Priority: correctness.
- milestone: M-coherence.
- Status: implementation verified locally; exact-head independent review, fresh Git provider coherence and release acceptance remain held.
- Owner: this bounded adaptive-order repair; H-ORDER-002 fixed-step and provider PRs #96/#98/#99 remain untouched.
- Baseline: [main snapshot](https://github.com/ryancinsight/horae/commit/6f09a96dbf8de6565eb27591ccd0c76c820b7d93). `assess::<{usize::MAX}>` fails compilation with E0080 because the associated `ORDER + 1` overflows before the error guard executes.
- Correction: guard coefficient derivation at const evaluation and represent unsupported orders with `None`. Preserve the existing supported range `1 <= ORDER < u32::MAX`, the coefficient formula, native scalar arithmetic and nonfinite-observation precedence. Align `InvalidOrder` text with that existing exclusive bound.
- Regression: native and wrapped f32/f64 cover zero, maximum supported order, its supported and unsupported neighbors, `usize::MAX`, computed valid-order values, and nonfinite observation precedence. The expanded regression fails compilation before the repair and all three new tests pass afterward.
- Verification: 45/45 native tests, zero skips; book tests, warning-denied Clippy/Rustdoc, two doctests, no-default-feature check, example, declared MSRV 1.95 and current supply-chain checks pass. Frozen baseline/current output bits and error classes match for 12,544 records at each of O0/O2/O3. Existing test leaves, timeout policy and 87 external lock records remain unchanged.
- Release scope: patch version 0.1.1; only the root package lock record changes. Registry lookup reports `horae-time` absent. The committed locked-source API comparison passes all 223 applicable checks (30 inapplicable checks skipped); package verification and publication dry-run pass. Fresh Git API generation is blocked because Aequitas main declares 0.3.0 while this manifest requires ^0.2.1. Fresh typed normalized-package consumers pass for native/wrapped f32/f64 against registry Aequitas 0.2.2/Eunomia 0.9.2; its 45-test suite, two doctests and no-default check pass. Unmodified main reproduces the same fresh Git resolution failure. Assess final hosted gates before acceptance; the current provider migration remains owned separately. No merge, publication, tag or service deployment is authorized by this repair. The pinned main push/schedule workflow plans publication and tagging, but skips a never-published crate until its separately authorized first token publication; the registry currently reports this name absent. Renew registry/ownership and publication-scope checks before any future merge.

<a id="h-provider-boundary-001"></a>
## H-PROVIDER-BOUNDARY-001 — Complete current provider compatibility [major] — blocked

- Priority: correctness.
- milestone: M-coherence.
- Scope: separate prerequisite stacked on [provider PR #99](https://github.com/ryancinsight/horae/pull/99); preserve that branch and [invalid-order PR #100](https://github.com/ryancinsight/horae/pull/100), its head and current review.
- Reproduction: fresh #99 root resolution rejects `mnemosyne-memory ^0.9.0` because current provider main declares 0.10.0. An unchanged typed consumer runs with matching old/new providers but fails against #99 with old Aequitas types (E0308) or old Eunomia bounds (E0277).
- Correction: retain Aequitas 0.3/Eunomia 0.10, admit Mnemosyne 0.10 and its current transitive defaults, and declare Horae 0.2.0 for the public nominal boundary. No numerical kernel, old test leaf, feature, timeout, toolchain or workflow change. ADR 0003 and the shared computed-value consumer record the contract.
- Local verification: 43 native tests pass with zero skips; all configured native/docs/MSRV checks, the public consumer and current supply-chain policy pass. All 74 registry lock records remain unchanged.
- Acceptance: renew fresh graph and external-consumer, native/docs/MSRV/supply-chain, API and package checks; exact-head independent review and publication-scope acceptance remain held. The absent registry name has no published API baseline. No merge, upload, tag, service deployment or credential change is performed. Existing release and owner/service holds remain separate.

<a id="h-implicit-doc-drift"></a>
## H-IMPLICIT-DOC-DRIFT — Reconcile documents with the shipped BackwardEuler [patch] — todo

- Priority: verification; milestone: M-coherence; needs: none; basis: `82e483cb6c`.
- Outcome: no document disowns the shipped `BackwardEuler` (`src/integration/implicit.rs`;
  tests `implicit_step`, `robertson`), and ADR 0002 carries a decided status.
- Oracle, each failing at filing: (1) `git grep -n -i -E "[n]onlinear or implicit solvers|[s]econd concret[e]|[i]mplicit, or IMEX surface|[d]efers implicit|[s]tiff/implicit stepping|[i]mplicit-integration claim|[e]xplicit-policy-only|[d]amped Newton|[n]o speculative implicit" -- README.md checklist.md gap_audit.md backlog.md docs`
  prints nothing; (2) ADR 0001 Consequences no longer lists implicit integration as
  absent (its dated revision note may name it); (3) the ADR 0002 row of `docs/adr/README.md`
  reads Accepted or Rejected.
- Scope: `README.md` boundary; `checklist.md` implicit entries; ADR 0001 Consequences (shared
  with H-ADR-STALE-006); ADR 0002 Decision (calls the full Newton correction damped);
  `gap_audit.md` integrator set, notes, row H-002; this file's deferred entry; `stack_position.md:84-86`.
- Next: decide the ADR 0002 status (recommended: Accepted as built, with a dated revision
  note), then correct every site in one change. Prior work: PR 121's head, `refs/pull/121/head`.

## H-ORDER-002 — Verify stage-time coefficients `verification` `patch` — in progress

- milestone: M-coherence.
- Owner: Atlas integration; scope is the non-autonomous refinement oracle in
  `tests/fixed_step.rs` and synchronized provider records. No tableau or
  consumer implementation changes are in scope.
- Finding: the H-ORDER-001 autonomous fixture ignores the stage-time input, so
  a regression in a tableau's `C` coefficients can pass its convergence test.
- Acceptance: integrate the exact solution of `y' = t + y`, `y(0) = 1`, at
  dyadic refinements; classify Euler, Midpoint, RK4, and Dormand–Prince by
  their declared orders without a tunable decimal tolerance; run the locked
  format, warning-denied Clippy, Nextest, doctest, and Rustdoc gates.
- Current evidence: the new time-dependent test passes with the other five
  fixed-step tests (6/6); the full locked all-featured Nextest run passes
  26/26, no-default-features Cargo check passes, warning-denied all-target
  Clippy passes, the doctest gate passes 1/1, and warning-denied Rustdoc
  generates successfully. Hosted PR and Pages evidence remain pending.

## H-ORDER-001 — Verify observed order of accuracy by refinement `verification` `patch` — done 2026-08-20

- Owner: current Atlas session; scope is the closed-form refinement oracle in
  `tests/fixed_step.rs`. No tableau, API, consumer, or dirty-primary changes
  are included.
- Acceptance met: the exact solution of `y' = y` is integrated from zero to
  one at dyadic refinements. The observed `log2(e(h)/e(h/2))` rounds to the
  declared order for Euler, Midpoint, RK4, and Dormand–Prince in f64. The
  generic f32 path verifies the non-embedded tableaus at a coarser signal
  range; existing embedded tests retain f32/f64 Dormand–Prince execution
  coverage because its fifth-order f32 truncation signal is roundoff-limited
  at this finite range.
- Evidence: clean lane `fix/horae-order-oracle` is based on fetched
  `origin/main` `a05dbeb`. The source-level mutation of the RK4 output weight
  fails the f64 refinement oracle and is restored. Exact provider gates pass:
  format, locked all-target check, warning-denied Clippy, all-feature Nextest
  25/25, doctest 1/1, and warning-denied Rustdoc. The no-default matrix is
  recorded in the delivery closeout.

## ATLAS-HORAE-WORKFLOW-PIN-2026-08-20 — Refresh shared book workflow pin [patch] — done 2026-08-20

- Owner: Atlas integration. Scope is the Pages caller and this PM/changelog
  record; the Horae implementation and lockfile remain unchanged.
- Acceptance: pin the caller to the current Atlas reusable workflow while
  preserving the existing executable book-test inputs, then pass the exact
  hosted source and Pages gates before advancing the Atlas gitlink.
- Evidence: source `aaed0cff8e777d62fcaff4f20b3347bb1eefa403`, PR #22, and
  merged default `c2e7766847e3ef28125b809d98fe07250acc6cec`. Exact PR
  `verify`, `supply-chain`, and Pages book-build checks pass; post-merge CI
  `32341053963`, Deploy mdBook `32341054529`, and dynamic Pages `32341052968`
  pass. Live Pages returns HTTP 200 with the expected Horae title.
- Delivery: the Atlas gitlink records the merged default and this provider
  item is closed.

Strategic roadmap; tags `[patch]`/`[minor]`/`[major]`/`[arch]` per SemVer class.
Horae is the Atlas typed-simulation-time and integration-policy SSOT: typed
time/duration values, explicit RK-family tableaus, adaptive step control,
event scheduling, and subcycle policy. The current production consumers use
typed time/subcycling in Harmonia and validated step sizes in Helios; the
CFDrs and Kwavers stepping migration remains a consumer-owned integration
item.

## Delivered — foundation (0.1.0)

- [x] [arch] Scaffold the provider: typed simulation time and duration values
  over Aequitas/Eunomia scalars, explicit integration tableaus, adaptive
  control, and event scheduling contracts. Decision:
  [ADR 0001](docs/adr/0001-time-integration-boundary.md).
  Evidence: value-semantic tests for time arithmetic, fixed-step policy, and
  layout invariants.

- [x] [minor] Fixed-step and explicit integration policy: RK4 tableau,
  ordered propagation, and failure-context preservation on shape/system
  errors. Evidence: `fixed_step` and `policy` suites.

- [x] [minor] Adaptive step control with a generic `f32`/`f64` adaptive-policy
  contract, error-estimate-driven step selection, and bounded refinement.
  Evidence: `adaptive` suite plus the f32 adaptive-policy contract landed in
  PR #7 (`docs(horae): Complete book chapter prose and add f32 adaptive-policy
  contract`).

- [x] [minor] Event scheduling semantics: `EventSchedule` with duplicate-skip
  and no-clip-without-crossing guarantees, ordered event application, and
  deterministic time-ordered dispatch. Evidence: `events` suite
  (`b6fa57f docs(horae): Pin EventSchedule duplicate-skip and no-clip-without-crossing semantics`).

- [x] [patch] Numerical boundary contracts: event identity is authoritative
  through `EventClip::event()`, reconstruction is qualified by the Sterbenz
  condition, and ratio-three subcycle reconstruction carries a derived
  `gamma_4` bound. Evidence: large-magnitude event regression and policy
  rounding-bound test.

- [x] [patch] Refresh the generated ADR index from ADR 0001's existing
  canonical status header; no decision content changes.

- [x] [minor] Subcycle policy: nested time refinement with a bounded
  subcycling budget and rounded parent/child time alignment. Evidence: `subcycling`
  suite.

- [x] [patch] Author and close the provider book (ATLAS-HORAE-PROVIDER-DOCS-001):
  adaptive, events, explicit systems, RK4, and subcycling chapters with
  runnable examples. Evidence: mdBook build and the f32 adaptive-policy
  contract merged as PR #7 (`4ce76ca` on `horae-book-rebase`).
- [x] [patch] Make the provider book test hermetic (H-004): every Rust example
  has standalone hidden setup, non-Rust fences are typed as text, and CI runs
  `mdbook test docs/book` after building the locked all-feature dependency set.
  Evidence: the complete six-chapter book suite passes locally in a staged
  dependency view.
- [x] [patch] Remove Atlas development-overlay `[[patch.unused]]` records from
  the committed standalone `Cargo.lock`. Standalone offline metadata resolves
  the Aequitas and Eunomia Git sources with `--locked`; the lock no longer
  carries umbrella-only patch state that invalidates the hosted locked book
  build. The exact hosted verification is tracked by PR #14.

## Gate evidence (2026-08-12 foundation audit)

- [x] [patch] Canonical provider gates at the audited revision: strict
  all-target check with `-D warnings`, Clippy `-D warnings`
  (all-targets/all-features), Nextest 16/16 (all-features), doctests, and
  `--no-default-features` check all pass. See the Atlas root
  `ATLAS-FOUNDATION-PLANNING-002` entry for the verified matrix.

## Deferred (documented boundary)

- [x] [minor] Higher-order adaptive tableaus: `DormandPrince` provides a
  seven-stage fifth/fourth-order embedded pair through the shared recurrence;
  `step_embedded_into` writes the primary result and local-error estimate
  without allocation. Evidence: polynomial exactness, embedded-error scaling,
  dimension-negative, doctest, and provider gates.
- [x] [patch] Audit the stiff/implicit integration boundary (2026-08-19).
  The current production search finds no consumer implementation of
  `ExplicitSystem` and no consumer call to `step_into` or
  `step_embedded_into`; Harmonia uses Horae's typed time/subcycle contracts
  and Helios uses `StepSize`. Athena's roadmap requires a second concrete
  residual/Jacobian consumer before a shared nonlinear policy is added.
  ADR 0001 therefore remains correct: no implicit solver is added without
  that contract.
- [ ] [patch] Add an implicit integration policy only after a second concrete
  consumer supplies a residual/Jacobian contract, analytical oracle, and
  bounded convergence tests.
- [ ] [patch] Registry publication remains `publish = false` (occupied name);
  facade/publication work is an owner-gated follow-up.

## HORAE-LOCKSTEP-074 — Aequitas/Eunomia consumer pin [patch] — closed 2026-08-16

- Owner: current Atlas session; scope: Horae's `Cargo.lock` and provider-local
  dependency-coherence records. No Horae source or peer checkout files are in
  scope.
- Acceptance: the locked Aequitas and Eunomia revisions equal the fetched
  provider defaults `5114cd1` and `88c685f`, while the manifest remains
  Git-sourced with its existing semver requirements. The locked provider
  compile, tests, lint, documentation, and supply-chain gates must pass.
- No path dependency, compatibility shim, or overlay-only lock state is
  permitted.
- Evidence: `65cb253` pins Aequitas at `5114cd12b6d7769628f2ebff83e26f9c5e19caed`
  and Eunomia at `88c685f2a733df73f753f2351b2e4d2ede8ff478`. From outside the
  Atlas overlay, formatting, locked build/check, strict Clippy, 20/20 Nextest,
  1/1 doctest, warning-free rustdoc, seven-chapter `mdbook test`,
  `ordered_decay`, and cargo-deny all pass.
- Hosted evidence: PR #16 merged at default `379f506`; post-merge CI
  `31964298702` passes verify and supply-chain, and Pages deployment
  `31964297946` passes. Atlas's Horae gitlink remains a separate integration
  step owned by the parent repository.

## HORAE-LOCKSTEP-075 — Refresh merged Aequitas/Eunomia lock heads [patch] — closed 2026-08-19

- Owner: Atlas integration session; scope: `Cargo.lock` plus this provider's
  lock-coherence evidence. No Horae source or manifest change is in scope.
- The lock now records Aequitas `260ad10dd5480eef8c82958d1d148199656db59e`
  and Eunomia `85e590b789505c66f5174043c2e7e851c20547a5`, the current merged
  provider defaults used by Atlas. The Git-sourced dependency boundary is
  unchanged and no overlay-only records or compatibility paths were added.
- Local-graph evidence: format, locked metadata, all-feature check,
  no-default-features check, warning-denied Clippy, Nextest 20/20, doctest
  1/1, and rustdoc pass while the Atlas overlay resolves the refreshed local
  provider graph. `cargo deny check` passes advisories, bans, licenses, and
  sources; it reports only the existing unmatched-source warnings for the two
  Git origins.
- Evidence limit: after restoring the committed standalone lock form, root
  overlay `cargo nextest --locked --all-features` refuses before test
  execution because local patches are not represented in the lock. The exact
  standalone locked closure is therefore the hosted PR gate, not the local
  overlay run.
- Commit `9cc9fd8` is pushed on `codex/horae-lockstep-075` and merged through
  PR #19 at default `1ed6a17`. Post-merge CI run `32202560133` passes the
  provider verification and supply-chain jobs; Pages deployment
  `32202559349` passes. The Atlas parent may consume this exact default head.

## Gap audit 2026-08-20 — scope-vs-delivery items

Filed by the Atlas gap-audit pass at detached head `a05dbeb`. Evidence is
recorded in `gap_audit.md` under
`Finding 2026-08-20: horae scope-vs-delivery audit`. No item below is claimed
verified; each carries its own acceptance oracle.

### H-ORDER-001 — Verify observed order of accuracy by refinement [patch] — status: done 2026-09-02

- Outcome: each sealed tableau's declared `ORDER` is verified against a
  measured convergence rate, so the constant consumed by
  `AdaptiveController::assess::<ORDER>` (`src/adaptive/controller.rs:122`) is
  evidence-backed rather than declared.
- Scope: `tests/`. Non-goals: no source, tableau, or API change; no stability
  or CFL criteria (ADR 0001 excludes them).
- Acceptance oracle: for Euler, Midpoint, `Rk4`, and `DormandPrince`, a
  timestep-refinement study over a smooth initial-value problem with a
  closed-form solution recovers `log2(e(h)/e(h/2))` within a derived tolerance
  of the formal order (1, 2, 4, 5), with the refinement range chosen so
  truncation error dominates rounding and the tolerance derived from that
  separation, not tuned.
- Dependencies: none. Risk/change class: [verification] [patch]. Effort M.
- Note: `tests/embedded.rs:85` establishes the `h^5` scaling of the *embedded
  error estimate* only; no study covers the order of the integrated solution.
- **Delivered 2026-09-02** as `tests/order_of_accuracy.rs`: a four-level
  refinement study on `y' = −y` over `t ∈ [0, 1]`, one clause per tableau.
  Every declared `ORDER` is recovered — Euler 1, Midpoint 2, `Rk4` 4,
  `DormandPrince` 5.
- **The tolerance is derived from the run, not chosen.** The two-level
  estimate `log2(e(h)/e(h/2))` carries a defect `K·h + M·h² + …`; Richardson
  on that estimate cancels the linear term, four levels give two extrapolants,
  and the distance between them measures what the finer one still neglects.
  That distance plus the rounding floor propagated through the same logarithms
  is the bound. A separate clause asserts the raw pair estimates are
  converging, so the extrapolation cannot be arithmetic over a diverging
  sequence, and each level is asserted clear of the rounding floor by 100x so
  the study cannot measure the floor instead of the method.
- Evidence that the clauses bite: declaring `Rk4::ORDER = 3` fails
  `rk4_recovers_its_declared_fourth_order` and leaves the other three passing.

### H-ADAPT-LOOP-002 — Close the adaptive control loop in a test [patch] — status: done 2026-09-02

- Outcome: the adaptive controller is verified against a real embedded local
  error estimate rather than synthetic scalars.
- Scope: `tests/`. Non-goals: no controller API change.
- Acceptance oracle: a test drives `step_embedded_into` on a system with a
  closed-form solution, feeds the resulting error-estimate slice and state
  scale into `AdaptiveController::assess_embedded`, asserts a `Reject` at a step
  that exceeds tolerance, re-steps at the suggested step, asserts `Accept`,
  and asserts the accepted state against the closed-form oracle within a
  derived bound.
- Dependencies: none. Risk/change class: [verification] [patch]. Effort M.
- Note: all eight current `assess` call sites (`tests/policy.rs:38`–`:103`,
  `examples/ordered_decay.rs:57`) pass hand-written error values; the
  estimator-to-controller composition is untested.
- **Delivered 2026-09-02** as `tests/adaptive_loop.rs`. A real
  `step_embedded_into` estimate on `y' = -y` drives `assess_embedded`: the coarse
  step is rejected, each proposal is asserted strictly smaller, the loop runs
  to `Accept`, and the accepted state is asserted against `e^(-h)` within twice
  the local error the controller just certified — the estimate is accurate to
  the next order, so that is a sound bound rather than a chosen one.
- **A first attempt asserted the wrong contract** and is worth recording: it
  expected one re-step to clear tolerance. The controller clamps its scale
  factor, so from a large overshoot it takes several rejections — the test was
  wrong, not the controller. The rejection count is now bounded by the clamp
  (`0.2^5` per rejection against the initial normalized error), which is what
  proves the controller drives itself to a decision instead of stalling.
- A second clause pins determinism by bit equality: the same step on the same
  state must produce the same estimate and the same decision.
- Evidence the clauses bite: a controller patched to propose the step it just
  rejected fails the loop clause and leaves the determinism clause passing.

### H-MULTISTEP-003 — Value-semantic multi-step accumulation test [patch] — status: done 2026-09-02

- Outcome: repeated stepping is verified for accumulated state, not only for
  allocation behavior.
- Scope: `tests/`. Non-goals: no source change.
- Acceptance oracle: an N-step march over a closed-form system asserts the
  final state within a derived accumulated-error bound and asserts the final
  `StepReport::end()` against the analytic end instant.
- Dependencies: none. Risk/change class: [verification] [patch]. Effort S.
- Note: the only multi-step loop is `tests/allocation.rs:44`, whose assertions
  are allocation counts.
- **Delivered 2026-09-02** as `tests/multi_step_march.rs`. A 64-step `Rk4`
  march over `y' = -y` on `[0, 1]` asserts the final state against `e^(-1)`
  within `10·h^4/120` — the fourth-order local truncation constant
  accumulated over `1/h` steps, carrying an order of magnitude rather than a
  fitted factor — and the reported `StepReport::end()` against the analytic
  end instant within `STEPS · eps`. A companion clause asserts the deviation
  is nonzero, so the bound cannot pass vacuously on a march that is not
  integrating.
- Two further clauses: splitting a 32-step march into two 16-step marches
  must give the bit-identical result (the stepper carries nothing between
  calls beyond what it is handed), and a workspace/state dimension mismatch
  must be reported by name rather than absorbed.

### H-DP-SCALAR-004 — Instantiate the embedded pair for `f32` [patch] — status: done 2026-09-02

- Outcome: `DormandPrince` and `step_embedded_into` are covered at every
  shipped scalar, matching the generic coverage already present for the
  fixed-step methods and the controller.
- Scope: `tests/embedded.rs`. Non-goals: no new scalar type.
- Acceptance oracle: the polynomial-oracle and error-scaling assertions run
  from a generic helper instantiated at `f32` and `f64`, with per-scalar
  derived bounds.
- Dependencies: none. Risk/change class: [verification] [patch]. Effort S.
- Note: `tests/fixed_step.rs:36` already uses this generic-helper shape.
- **Delivered 2026-09-02.** `FourthDegreeRate` and `run` are generic over the
  scalar, and the polynomial-oracle and error-scaling assertions moved into
  `assert_polynomial_oracle_and_error_scaling<T>`, instantiated at `f64` and
  `f32`. The bounds are stated in units of `T::EPSILON` rather than as
  absolute constants, so the same derivation holds at both widths and only
  the epsilon it multiplies changes — which is what instantiating the second
  scalar is for.
- Evidence the clauses bite at both widths: expecting a `2^5` ratio of `31.9`
  instead of `32.0` fails the test.

<a id="h-stab-doc-005"></a>
### H-STAB-DOC-005 — Derive the book stability statements [patch] — status: todo

- Priority: verification; milestone: M-coherence; needs: none; basis: `82e483cb6c`.
- Outcome: the book's stability and stiffness text is derived and true against the code.
- Scope: `docs/book/rk4.md` (stability lines, Method Selection); `subcycling.md` multi-rate
  paragraph; `stack_position.md:31` and its allocation paragraph. Non-goal: no stability API.
- Oracle: `git grep -n -i -E "[2].8 times CFL|[m]oderately larger|[r]ough, nonlinear dynamics only|[o]r stiff dynamics|[m]oderately stiff|[s]tiff system might take|[s]tiffness limits, and implicit" -- docs/book`
  prints nothing (7 hits at filing); explicit stability text gives derived real-λ intervals
  (RK4 `[-2.785, 0]`, Euler and Midpoint `[-2, 0]`); BackwardEuler text claims only the residual
  bound the code tests, `|(1-z)y_(n+1) - y_n| <= tol` up to rounding, with no `1/(1-z)` multiplier
  and non-growth only within the validity range of the `step_implicit_into` Rustdoc (decoupled
  decay, `a >= 1`, first order in `ε`, normal range); `stack_position.md` names
  `ImplicitWorkspace::new` beside `StepWorkspace` as allocating; `mdbook test docs/book` passes.
- Next: port the four book commits on `refs/pull/121/head`, cure their verdict-3 GATING 1 and 2,
  then run this oracle.

<a id="h-implicit-seal"></a>
### H-IMPLICIT-SEAL — Seal ImplicitMethod [major] — status: todo

- Priority: architecture; milestone: M-stability; needs: none; basis: `e70b02b72d`.
- Outcome: `ImplicitMethod` is sealed, since `BackwardEuler` is the only implementor and
  `step_implicit_into` reads no method behaviour.
- Oracle: a `compile_fail` doctest rejects a downstream impl; the delivering commit subject
  carries `!` with a `BREAKING CHANGE:` footer; an ADR record states the migration note;
  `cargo semver-checks` against `horae-time` 0.2.2 reports major (`trait_newly_sealed`,
  `trait_added_supertrait`).
- Scope: `src/integration/implicit.rs`, `docs/adr/`.
- Next: reuse the crate seal in `src/integration/tableau/model.rs` rather than add a second.

<a id="h-rk5-cost-claim"></a>
### H-RK5-COST-CLAIM — Source or drop the rk5 cost generalization [patch] — status: todo

- Priority: verification; milestone: M-coherence; needs: none; basis: `82e483cb6c`.
- Outcome: `docs/book/rk5.md:103-104` no longer asserts that stiff or expensive right-hand
  sides usually make the seventh evaluation a material cost without a source.
- Oracle: the clause is removed or cites a measurement; `mdbook test docs/book` passes.
- Scope: `docs/book/rk5.md`.
- Next: delete the clause; the following sentence already says nothing measures it.

### H-ADR-STALE-006 — Revise ADR 0001 for the delivered embedded pair [patch] — status: todo

- Outcome: the one current record of the time-integration boundary decision
  matches the delivered surface.
- Scope: `docs/adr/0001-time-integration-boundary.md`, `docs/adr/README.md`.
  Non-goals: no boundary change; the dense-output exclusion stands. The
  implicit exclusion is retired by H-IMPLICIT-DOC-DRIFT.
- Acceptance oracle: the Consequences sentence listing "Adaptive embedded-pair
  estimation, dense output, implicit integration, and device-resident stage
  storage" as absent is rewritten in place to record the delivered embedded
  pair, the Decision section names `EmbeddedExplicitTableau` and
  `step_embedded_into`, and a dated revision note records what changed and
  why; the ADR index still passes its check.
- Dependencies: none. Risk/change class: [docs] [patch]. Effort S.
- Note: contradicted by `src/integration/tableau/methods.rs:107` and
  `src/integration/stepper.rs:88`.

### H-ADRIDX-007 — Restore or retarget the ADR index generator [patch] — status: done 2026-09-02

- Outcome: the ADR index stated regeneration procedure is executable in this
  repository.
- Scope: `docs/adr/README.md` and, if the generator is adopted, a committed
  script plus its CI check. Non-goals: no ADR content change.
- Acceptance oracle: either the referenced generator exists and its `check`
  mode runs in CI, or the "do not hand-edit" header is replaced with the
  procedure that actually applies.
- Dependencies: none. Risk/change class: [pm-hygiene] [patch]. Effort S.
- Note: `docs/adr/README.md:3` names `scripts/adr-index.py`; the repository
  has no `scripts/` directory.
- **Closed 2026-09-02 on the merged tree.** The note is stale: the header now
  names atlas's generator, called through the shared reusable workflow
  (`.github/workflows/adr-index.yml` → `adr-index-guard.yml`, `strict: true`).
  The item's "commit a generator here" branch was the wrong one — atlas owns
  one generator for the fleet, so adopting it is what keeps the index from
  drifting per repo.

### H-CI-LOCKED-008 — Run CI cargo steps against the committed lock [patch] — status: done 2026-09-02

- Outcome: hosted gates verify the committed `Cargo.lock` instead of
  re-resolving, and every CI job carries a bounded wait.
- Scope: `.github/workflows/ci.yml`. Non-goals: no lock content change.
- Acceptance oracle: the feature-check, clippy, nextest, doctest, doc, and
  example steps pass with `--locked`; the `supply-chain` job declares
  `timeout-minutes`; both jobs pass on a hosted run at the exact revision.
- Dependencies: the standalone lock must stay overlay-free (already closed by
  the `[[patch.unused]]` removal item). Risk/change class: [verification]
  [patch]. Effort S.
- Note: only `.github/workflows/ci.yml:34` currently passes `--locked`; the
  `supply-chain` job at `:52` has no `timeout-minutes`.
- **Delivered 2026-09-02.** Feature-check, clippy, nextest, doctest, doc and
  example all carry `--locked`; `supply-chain` and the new MSRV job carry
  `timeout-minutes`. **`Swatinem/rust-cache` builds its key with
  `cargo metadata` run without `--locked`**, so on a drifted lockfile it
  rewrites the file and every `--locked` step after it would verify a lock
  that is not the committed one — the gate passing for the wrong reason. Each
  cache step is now followed by `git diff --exit-code -- Cargo.lock`.

### H-MSRV-009 — Verify or drop the declared MSRV [patch] — status: done 2026-09-02

- Outcome: the `rust-version` claim is either enforced by a run or removed.
- Scope: `.github/workflows/ci.yml`, `Cargo.toml`. Non-goals: no dependency
  change to reach an older floor.
- Acceptance oracle: a CI job builds and checks the crate on the declared
  floor toolchain and passes, or `rust-version` is raised to the pinned
  toolchain with the change recorded in the changelog.
- Dependencies: none. Risk/change class: [verification] [patch]. Effort S.
- Note: `Cargo.toml:5` declares `rust-version = "1.95"`; `rust-toolchain.toml`
  pins `1.97.0` and every CI step uses the pin, so the floor is never
  exercised.
- **Delivered 2026-09-02** as the `MSRV (1.95)` job, which builds
  `--locked --all-features --all-targets` at the floor. **The floor is
  requested through `RUSTUP_TOOLCHAIN`, not the setup action**: the committed
  `rust-toolchain.toml` pin outranks what the action selects, so the obvious
  spelling would have re-tested 1.97.0 and left the claim as unverified as
  before. The job prints `rustc --version` and fails if it is not the floor,
  so it cannot pass vacuously.
- The floor was verified locally before the job was written —
  `RUSTUP_TOOLCHAIN=1.95.0 cargo check --locked --all-features --all-targets`
  compiles horae, eunomia and aequitas clean — so this does not ship a red
  check.
- Also adopted atlas's shared workflow linter, which catches the class that
  would otherwise make a broken `ci.yml` register no check at all.

### H-MODDOC-010 — Correct the integration module summary [patch] — status: done 2026-09-02

- Outcome: the module doc describes the module's actual surface.
- Scope: `src/integration/mod.rs`. Non-goals: none.
- Acceptance oracle: the `//!` summary covers embedded as well as fixed-step
  stepping; `cargo doc` stays warning-clean.
- Dependencies: none. Risk/change class: [docs] [patch]. Effort S.
- Note: `src/integration/mod.rs:1` reads "Fixed-step explicit integration."
  while the module re-exports `step_embedded_into` and `EmbeddedOutputs`.
- **Delivered 2026-09-02.** The summary names both stepping forms and says what
  the embedded one writes, with intra-doc links to the two entry points.
  `cargo doc` stays warning-clean under `RUSTDOCFLAGS=-D warnings`.

### H-FSAL-011 — Record or exploit the Dormand--Prince FSAL property [patch] — status: done 2026-09-02

- Outcome: the per-step evaluation cost of the embedded pair is either reduced
  to six evaluations for a continuing accepted step or explicitly documented
  as seven by design.
- Scope: `src/integration/`, `docs/book/rk5.md`, `tests/`. Non-goals: no
  tableau coefficient change; no dense output.
- Acceptance oracle: either a stage-reuse path is added whose accepted-step
  evaluation count is six and whose result matches the current seven-stage
  result bit-for-bit on a fixture, or `rk5.md` states that FSAL reuse is not
  exploited and why. Benchmark evidence is required for the former.
- Dependencies: H-ADAPT-LOOP-002 supplies the loop the reuse applies to.
  Risk/change class: [perf] [patch]. Effort M.
- Note: `DormandPrince::B` equals `A[6]`
  (`src/integration/tableau/methods.rs:85`–`:103`), the FSAL condition;
  `evaluate_stages` (`src/integration/stepper.rs:143`) evaluates all seven
  stages every call.
- **Delivered 2026-09-02 by the documenting branch, with the property made
  executable.** `dormand_prince_satisfies_the_fsal_condition` asserts
  `A[6] == B` bit-for-bit and `C[6] == 1`, so `docs/book/rk5.md` cannot go on
  describing a tableau that no longer has the property; perturbing one
  coefficient of the final stage row fails it.
- **Why not the reuse branch.** `step_into` and `step_embedded_into` are pure
  functions of their arguments — `tests/multi_step_march.rs` asserts that by
  splitting a march and comparing bit-for-bit. A carried derivative is valid
  only for a step that begins where the previous one ended *and was accepted*,
  so passing it as a plain argument makes a silent wrong answer reachable from
  safe code after a rejection, a step-size change, or an event; passing it as a
  typed continuation is a public API change to the whole stepping surface. The
  item's own oracle requires benchmark evidence for that branch and none
  exists, so the cost is documented as seven by design with the measurement
  that would reopen it named.
