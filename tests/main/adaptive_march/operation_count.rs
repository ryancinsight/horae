//! The rounded-operation count of the march's deviation bound: its derivation
//! from the shape of the Dormand--Prince tableau, and the tests that bind the
//! count to the tableau and to measured roundoff.

use std::any::type_name;

use eunomia::{F32, RealField};
use horae::integration::{
    StepWorkspace,
    tableau::{DormandPrince, EmbeddedExplicitTableau, ExplicitTableau},
};

use super::{ESTIMATE_RESULTS, UNIT_ROUNDOFF_PER_EPSILON, trial};

/// Stages of the Dormand--Prince pair.
pub(super) const STAGES: f64 = 7.0;
/// Pairs `(stage, earlier stage)` that carry a coefficient `a[stage][earlier]`:
/// the strictly lower triangle, `0 + 1 + ... + 6`.
pub(super) const STAGE_PAIRS: f64 = STAGES * (STAGES - 1.0) / 2.0;
/// Rounded operations that fill the stage states, one product `h a` and one
/// fused accumulation per pair. `scalar_fmadd` rounds once: it is `mul_add` with
/// `std` and `libm::fmaf` or `libm::fma` without it (eunomia
/// `src/impls/primitives/numeric.rs:45-54` and `:116`, `:126`).
pub(super) const STATE_OPERATIONS: f64 = 2.0 * STAGE_PAIRS;
/// Rounded operations per stage that evaluate the stage: the fused stage time
/// `h c + t` and the derivative product of `-(t + t) y`, whose sum `t + t` and
/// negation are exact.
pub(super) const EVALUATION_OPERATIONS: f64 = 2.0 * STAGES;
/// Rounded operations per result of one stage combination: a product `h b` and
/// a fused accumulation for each stage.
pub(super) const COMBINATION_OPERATIONS: f64 = 2.0 * STAGES;
/// Roundings of tableau entries that reach one result: each `a` of a pair, each
/// node `c` and each weight `b` of the result. An entry is a rational rounded
/// to `f64` and, at `f32` and `F32`, to the scalar by `T::from_f64`
/// (`src/integration/workspace.rs:33,38,39`). A relative error in a coefficient
/// perturbs its product exactly as a rounding of that product, so each is one
/// more operation.
pub(super) const COEFFICIENT_ROUNDINGS: f64 = STAGE_PAIRS + STAGES + STAGES;
/// Rounded operations on any path to one result, counted for all seven stages.
///
/// Each stage's operations reach the result through its derivative, which is
/// linear in the stage state and in the stage time, so a relative error `u` in
/// either perturbs the derivative by at most `u`. The count is
/// `42 + 14 + 14 + 35 = 105`, an upper bound: a path visits each rounding at
/// most once. Of these, `a[6][1]`, `c[0]` and the weights `b[1]`, `b[6]` are
/// zero in the tableau, so their product, accumulation and conversion are
/// exact (3 + 2 + 6 = 11 in the primary result, 3 + 2 + 3 = 8 in the embedded
/// one). First-order accounting, `N u`, omits a factor `1 / (1 - N u)`
/// (`6.3e-6` above one at `f32`, `N u = 105 * 2^-24`) and the second rounding of
/// a coefficient at `f32` (`u(f64) / u(f32) = 2^-29` of a unit); the exact sites
/// are `8 / 105` of the count and absorb both.
pub(super) const ROUNDED_OPERATIONS: f64 =
    STATE_OPERATIONS + EVALUATION_OPERATIONS + COMBINATION_OPERATIONS + COEFFICIENT_ROUNDINGS;

/// Indices of the entries of `values` that are zero, so their products and
/// accumulations and their conversion are exact.
fn zero_indices(values: &[f64]) -> Vec<usize> {
    values
        .iter()
        .enumerate()
        .filter(|(_, value)| value.to_bits() == 0.0_f64.to_bits())
        .map(|(index, _)| index)
        .collect()
}

/// The count's structure is the tableau's: the pair count is the strictly lower
/// triangle of `A`, and the exact sites named at `ROUNDED_OPERATIONS` are
/// exactly the zero entries.
#[test]
fn the_rounded_operation_count_follows_the_tableau_shape() {
    let a = <DormandPrince as ExplicitTableau<7>>::A;
    let pairs: usize = (0..a.len()).sum();
    let pairs = u32::try_from(pairs).expect("invariant: 21 pairs fit in u32");
    assert_eq!(f64::from(pairs).to_bits(), STAGE_PAIRS.to_bits());
    let stages = u32::try_from(a.len()).expect("invariant: 7 stages fit in u32");
    assert_eq!(f64::from(stages).to_bits(), STAGES.to_bits());
    let lower_zeros: Vec<(usize, usize)> = a
        .iter()
        .enumerate()
        .flat_map(|(row, entries)| {
            zero_indices(&entries[..row])
                .into_iter()
                .map(move |column| (row, column))
        })
        .collect();
    assert_eq!(
        lower_zeros,
        [(6, 1)],
        "zero entries of A below the diagonal"
    );
    assert_eq!(zero_indices(&DormandPrince::C), [0], "zero nodes C");
    assert_eq!(zero_indices(&DormandPrince::B), [1, 6], "zero weights B");
    assert_eq!(
        zero_indices(&DormandPrince::B_EMBEDDED),
        [1],
        "zero embedded weights"
    );
}

/// `(start, state, step)` of the trials that measure roundoff: each is exact at
/// `f32`, and they cover small and large steps and states.
const ROUNDOFF_TRIALS: [(f64, f64, f64); 5] = [
    (0.0, 1.0, 0.5),
    (1.5, 0.75, 0.25),
    (2.5, 0.0625, 0.5),
    (0.5, 0.9375, 1.0),
    (1.0, 0.5, 2.0),
];

/// One trial at the narrow scalar `T` differs from the same trial at `f64`
/// by at most the counted roundoff, so the count is not an underestimate.
///
/// The truncation error is the method's and is the same at both widths, so
/// the difference is the roundoff of the two trials. A result at `T` carries
/// at most `ROUNDED_OPERATIONS` units of `u(T)` at `|y_k| + |y_k+1|`, and the
/// `f64` reference `ROUNDED_OPERATIONS` units of `u(f64)`; the estimate
/// subtracts two results. This tests the count and the scale hypothesis
/// stated at `ROUNDED_OPERATIONS` at five inputs; it does not prove them.
fn assert_count_bounds_the_roundoff_of_a_trial<T: RealField>() {
    let scalar = type_name::<T>();
    let unit_roundoff =
        T::EPSILON.to_f64() * UNIT_ROUNDOFF_PER_EPSILON + f64::EPSILON * UNIT_ROUNDOFF_PER_EPSILON;
    let mut measured = 0.0_f64;
    for (start, state, step) in ROUNDOFF_TRIALS {
        let mut narrow = StepWorkspace::<T, 7>::new(1).expect("invariant: nonzero workspace");
        let mut wide = StepWorkspace::<f64, 7>::new(1).expect("invariant: nonzero workspace");
        let (narrow_primary, narrow_error, _) = trial(
            T::from_f64(start),
            T::from_f64(step),
            [T::from_f64(state)],
            &mut narrow,
        );
        let (wide_primary, wide_error, _) = trial(start, step, [state], &mut wide);
        let scale = state.abs() + wide_primary[0].abs();
        let result_bound = ROUNDED_OPERATIONS * unit_roundoff * scale;
        let result_difference = (narrow_primary[0].to_f64() - wide_primary[0]).abs();
        let estimate_difference = (narrow_error[0].to_f64() - wide_error[0]).abs();
        assert!(
            result_difference <= result_bound,
            "{scalar}: the result at t = {start}, y = {state}, h = {step} differs by {result_difference:e}, beyond {result_bound:e}"
        );
        assert!(
            estimate_difference <= ESTIMATE_RESULTS * result_bound,
            "{scalar}: the estimate at t = {start}, y = {state}, h = {step} differs by {estimate_difference:e}, beyond {:e}",
            ESTIMATE_RESULTS * result_bound
        );
        measured = measured.max(result_difference).max(estimate_difference);
    }
    assert!(
        measured > 0.0,
        "{scalar}: no roundoff was measured, so the comparison is vacuous"
    );
}

#[test]
fn the_rounded_operation_count_bounds_the_roundoff_of_a_trial() {
    assert_count_bounds_the_roundoff_of_a_trial::<f32>();
    assert_count_bounds_the_roundoff_of_a_trial::<F32>();
}
