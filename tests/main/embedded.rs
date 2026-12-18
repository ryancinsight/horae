//! Value-semantic tests for embedded explicit Runge--Kutta stepping.

use core::{any::type_name, convert::Infallible};

use aequitas::systems::si::quantities::Time;
use eunomia::{F32, F64, FloatElement, RealField};
use horae::{
    integration::{
        EmbeddedOutputs, SliceRole, StepError, StepWorkspace, step_embedded_into, step_into,
        tableau::{DormandPrince, EmbeddedExplicitTableau, ExplicitTableau},
    },
    system::ExplicitSystem,
    time::{Instant, StepSize},
};

struct FourthDegreeRate;

impl<T: FloatElement> ExplicitSystem<T> for FourthDegreeRate {
    type Error = Infallible;

    fn evaluate(
        &self,
        time: Instant<T>,
        _state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Self::Error> {
        let t = *time.as_time().as_base();
        derivative[0] = t * t * t * t;
        Ok(())
    }
}

fn run<T: FloatElement>(rate: &FourthDegreeRate, step_value: T, initial: T) -> ([T; 1], [T; 1]) {
    let start = Instant::new(Time::from_base(T::from_f64(0.0))).expect("invariant: finite fixture");
    let step =
        StepSize::new(Time::from_base(step_value)).expect("invariant: positive finite fixture");
    let mut output = [T::from_f64(0.0)];
    let mut error = [T::from_f64(0.0)];
    let mut workspace = StepWorkspace::<T, 7>::new(1).expect("invariant: nonzero workspace");
    let report = step_embedded_into(
        rate,
        DormandPrince,
        start,
        step,
        &[initial],
        EmbeddedOutputs::new(&mut output, &mut error),
        &mut workspace,
    )
    .expect("invariant: polynomial rate is infallible");

    assert_eq!(report.evaluations(), 7);
    assert_eq!(
        report.end(),
        start.advance(step).expect("invariant: finite end")
    );
    let mut plain = [T::from_f64(0.0)];
    let plain_report = step_into(
        rate,
        DormandPrince,
        start,
        step,
        &[initial],
        &mut plain,
        &mut workspace,
    )
    .expect("invariant: polynomial rate is infallible");
    assert_eq!(plain_report, report);
    assert_eq!(output[0].to_f64().to_bits(), plain[0].to_f64().to_bits());
    (output, error)
}

#[test]
fn dormand_prince_has_fifth_order_primary_and_fourth_order_embedded_result() {
    assert_eq!(DormandPrince::ORDER, 5);
    assert_eq!(DormandPrince::EMBEDDED_ORDER, 4);
    let primary_sum: f64 = DormandPrince::B.into_iter().sum();
    let embedded_sum: f64 = DormandPrince::B_EMBEDDED.into_iter().sum();
    assert!((primary_sum - 1.0).abs() <= 8.0 * f64::EPSILON);
    assert!((embedded_sum - 1.0).abs() <= 8.0 * f64::EPSILON);
}

/// The polynomial oracle and the error-estimate scaling, at one scalar.
///
/// Both bounds are derived per scalar from that scalar's epsilon rather than
/// written once for `f64`: the seven stage evaluations, the coefficient
/// conversions, and the fused accumulation each round independently, so the
/// oracle bound is a fixed multiple of `T::EPSILON`. The scaling assertion is
/// looser at the narrower type for the same reason — the ratio of two
/// estimates carries the relative error of both.
fn assert_polynomial_oracle_and_error_scaling<T>(oracle_units: f64, ratio_units: f64)
where
    T: RealField,
{
    let rate = FourthDegreeRate;
    let large = T::from_f64(0.5);
    let small = T::from_f64(0.25);
    let (large_output, large_error) = run::<T>(&rate, large, T::from_f64(0.0));
    let (small_output, small_error) = run::<T>(&rate, small, T::from_f64(0.0));

    // The fifth-order primary result integrates t^4 exactly in exact
    // arithmetic, so the deviation is rounding alone.
    let large_exact = T::from_f64(0.5_f64.powi(5) / 5.0);
    let small_exact = T::from_f64(0.25_f64.powi(5) / 5.0);
    let bound = T::from_f64(oracle_units) * T::EPSILON;
    assert!(
        (large_output[0] - large_exact).abs() <= bound,
        "h = 0.5 integrated t^4 to {:?}, beyond {oracle_units} epsilon of the exact value",
        large_output[0]
    );
    assert!(
        (small_output[0] - small_exact).abs() <= bound,
        "h = 0.25 integrated t^4 to {:?}, beyond {oracle_units} epsilon of the exact value",
        small_output[0]
    );

    // The embedded fourth-order quadrature error for t^4 is proportional to
    // h^5, so halving h reduces the signed estimate by 2^5.
    assert!(
        large_error[0].abs() > T::from_f64(0.0),
        "a zero estimate would mean the embedded pair is not being evaluated"
    );
    let ratio = large_error[0] / small_error[0];
    let ratio_bound = T::from_f64(ratio_units) * T::EPSILON;
    assert!(
        (ratio - T::from_f64(32.0)).abs() <= ratio_bound,
        "halving h changed the estimate by {ratio:?}, not the 2^5 the h^5          scaling requires (within {ratio_units} epsilon)"
    );
}

#[test]
fn embedded_step_matches_polynomial_oracle_and_scales_error_estimate() {
    // The unit counts are the same derivation at both widths; only the epsilon
    // they multiply differs, which is the point of instantiating both.
    assert_polynomial_oracle_and_error_scaling::<f64>(128.0, 1.0e4);
    assert_polynomial_oracle_and_error_scaling::<f32>(128.0, 1.0e4);
}

fn assert_quartic_defect_is_offset_invariant<T: FloatElement>(step: f64, relative_bound: f64) {
    // Exact rational quadrature of t^4: the primary coefficient is 1/5,
    // and the embedded coefficient is 53929/270000.
    let exact = (71.0 / 270_000.0) * step.powi(5);
    let h = T::from_f64(step);
    let (_, [baseline]) = run(&FourthDegreeRate, h, T::from_f64(0.0));
    for initial in [1.0, -1.0, 1000.0] {
        let (_, [error]) = run(&FourthDegreeRate, h, T::from_f64(initial));
        assert_eq!(error, baseline, "nonzero state offset changed the estimate");
        assert!(
            (error.to_f64() - exact).abs() <= exact * relative_bound,
            "{} signed estimate {error:?} disagrees with rational reference {exact}",
            type_name::<T>()
        );
    }
}

#[test]
fn embedded_error_of_a_state_independent_rate_ignores_large_state_offsets() {
    assert_quartic_defect_is_offset_invariant::<f64>(0.125, 1e-12);
    assert_quartic_defect_is_offset_invariant::<f32>(0.125, 2e-4);
    // F16 uses a larger step to keep the estimate resolvable. The finite
    // sum of rounded stage terms remains conditioned by their cancellation.
    assert_quartic_defect_is_offset_invariant::<eunomia::F16>(0.5, 0.15);
}

struct InitialImpulseRate<T>(T);

impl<T: FloatElement> ExplicitSystem<T> for InitialImpulseRate<T> {
    type Error = Infallible;

    fn evaluate(
        &self,
        time: Instant<T>,
        _state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Infallible> {
        derivative[0] = if *time.as_time().as_base() == T::ZERO {
            self.0
        } else {
            T::ZERO
        };
        Ok(())
    }
}

fn assert_initial_impulse_defect<T: FloatElement>(h: f64, slope: f64, relative_bound: f64) {
    let start = Instant::new(Time::from_base(T::ZERO)).expect("finite start");
    let step = StepSize::new(Time::from_base(T::from_f64(h))).expect("positive step");
    let mut primary = [T::ZERO];
    let mut defect = [T::ZERO];
    let mut workspace = StepWorkspace::<T, 7>::new(1).expect("nonempty workspace");
    let rate = InitialImpulseRate(T::from_f64(slope));
    let report = step_embedded_into(
        &rate,
        DormandPrince,
        start,
        step,
        &[T::ZERO],
        EmbeddedOutputs::new(&mut primary, &mut defect),
        &mut workspace,
    )
    .expect("finite stages");
    let mut plain = [T::ZERO];
    let plain_report = step_into(
        &rate,
        DormandPrince,
        start,
        step,
        &[T::ZERO],
        &mut plain,
        &mut workspace,
    )
    .expect("finite stages");
    assert_eq!(report, plain_report);
    assert_eq!(primary[0].to_f64().to_bits(), plain[0].to_f64().to_bits());
    // Only the stage at t=0 is nonzero; b0 - b_hat0 = 71/57600.
    let exact = (h * slope) * (71.0 / 57_600.0);
    let computed = defect[0].to_f64();
    assert!(
        (computed - exact).abs() <= exact * relative_bound,
        "{} defect {computed} disagrees with {exact} for h={h}",
        type_name::<T>()
    );
}

#[test]
fn dormand_prince_defect_weights_support_native_range_scaling() {
    let weights = DormandPrince::B
        .into_iter()
        .zip(DormandPrince::B_EMBEDDED)
        .map(|(b, b_embedded)| (b - b_embedded).abs());
    assert!(
        weights
            .clone()
            .filter(|w| *w > 0.0)
            .all(|w| w > 1.0 / 1024.0)
    );
    assert!(weights.sum::<f64>() < 1.0);
}

#[test]
fn embedded_error_preserves_range_for_subnormal_steps() {
    assert_initial_impulse_defect::<eunomia::F16>(258.0 * 2.0_f64.powi(-24), 1024.0, 0.002);
    assert_initial_impulse_defect::<f32>(258.0 * 2.0_f64.powi(-149), 2.0_f64.powi(120), 1e-7);
    assert_initial_impulse_defect::<f64>(258.0 * f64::from_bits(1), 2.0_f64.powi(1000), 1e-13);
}

#[test]
fn embedded_error_does_not_first_multiply_unweighted_step_and_slope() {
    // 512 * 128 overflows binary16, but with b0 - b_hat0 the defect is ~81.
    assert_initial_impulse_defect::<eunomia::F16>(512.0, 128.0, 0.001);
}

#[test]
fn embedded_step_validates_error_estimate_dimension_before_evaluation() {
    let start = Instant::new(Time::from_base(0.0)).expect("invariant: finite fixture");
    let step = StepSize::new(Time::from_base(0.1)).expect("invariant: positive fixture");
    let mut output = [0.0];
    let mut workspace = StepWorkspace::<f64, 7>::new(1).expect("invariant: nonzero workspace");
    let result = step_embedded_into(
        &FourthDegreeRate,
        DormandPrince,
        start,
        step,
        &[0.0],
        EmbeddedOutputs::new(&mut output, &mut []),
        &mut workspace,
    );

    assert_eq!(
        result,
        Err(StepError::DimensionMismatch {
            role: SliceRole::ErrorEstimate,
            expected: 1,
            actual: 0,
        })
    );
}

/// The FSAL condition holds for this tableau, and is asserted rather than
/// described (H-FSAL-011).
///
/// "First Same As Last": the final stage is evaluated at `t + h` with the
/// state the step returns, so its derivative is exactly the next step's first
/// stage. The condition is `C[6] == 1` and `A[6] == B`. `docs/book/rk5.md`
/// records why the seventh evaluation is not reused; that explanation is only
/// meaningful while the property it describes is true, so it is checked here.
#[test]
fn dormand_prince_satisfies_the_fsal_condition() {
    let last_row = <DormandPrince as ExplicitTableau<7>>::A[6];
    let primary = DormandPrince::B;
    // Bit equality, deliberately: FSAL is coefficient *identity*, not
    // closeness. A pair that agreed only to a tolerance would not let the
    // final stage stand in for the next step's first one.
    assert_eq!(
        last_row.map(f64::to_bits),
        primary.map(f64::to_bits),
        "FSAL requires the final stage row to equal the primary weights"
    );
    assert!(
        (DormandPrince::C[6] - 1.0).abs() <= f64::EPSILON,
        "FSAL requires the final stage node at the step endpoint, got {}",
        DormandPrince::C[6]
    );

    // The seventh weight is zero, which is what makes the final stage free to
    // carry forward: it contributes nothing to the primary result it is
    // evaluated from.
    assert_eq!(
        primary[6].to_bits(),
        0.0_f64.to_bits(),
        "the final stage must not contribute to the primary result"
    );
}

/// Decay rates of the three components of the linear fixture, `y_i' = -r_i y_i`.
///
/// Each rate is distinct, so each component has its own error estimate.
const RATES: [f64; 3] = [4.0, 5.0, 6.0];

/// Initial component values, distinct in magnitude and sign.
///
/// With [`STEP`] and [`RATES`], each scaled rate `z_i = -STEP * r_i` is exact
/// at every scalar.
const INITIAL: [f64; 3] = [1.0, 0.75, -2.0];

/// The step size; `z_i` is `-2`, `-2.5` and `-3`, inside the real stability
/// interval of Dormand--Prince, where the estimate stays above the derived
/// bound at every scalar.
const STEP: f64 = 0.5;

/// Upper bound on rounded operations on any path to one result component.
///
/// One explicit step of the linear fixture performs, per component: one
/// rounded product `r_i y` for the derivative of each of 7 stages (7); for
/// each of the 21 pairs `j < i` one product `h a_ij` and one multiply-add into
/// the stage state; per stage one product and one multiply-add in the
/// combination (7 pairs); converting the 21 `A` entries and the 7 weights to
/// the scalar rounds each once (28); the estimate subtracts once (1). A
/// multiply-add counts as two roundings, the bound for an unfused
/// implementation, which covers a fused one. The total is
/// `7 + 21 * 3 + 7 * 3 + 28 + 1 = 120`. A path through the computation visits
/// each rounded operation at most once.
const STEP_ROUNDED_OPERATIONS: f64 = 120.0;

/// Upper bound on rounded `f64` operations on any path to one reference
/// coefficient `b A^(k-1) 1`.
///
/// `A` has at most six nonzero entries per row. Each of at most six
/// matrix-vector products rounds one product and at most five sums on a path
/// (36); the final dot product with the weights rounds one product and at
/// most six sums (7); the total is 43.
const COEFFICIENT_ROUNDED_OPERATIONS: f64 = 43.0;

/// Upper bound on rounded `f64` operations on any path to one reference
/// estimate component.
///
/// The coefficient (43), Horner evaluation of a degree-7 polynomial (7
/// products and 7 sums on the deepest term: 14), the product with the initial
/// value (1) and the difference of the primary and embedded polynomials (1).
const REFERENCE_ROUNDED_OPERATIONS: f64 = COEFFICIENT_ROUNDED_OPERATIONS + 16.0;

/// Relative error bound `n u / (1 - n u)` of `n` rounded operations, with
/// `u = epsilon`.
///
/// `epsilon` is the gap above one, twice the unit roundoff of
/// round-to-nearest, so the bound holds under either reading of the scalar's
/// `EPSILON`. This is Higham's `gamma_n` (Accuracy and Stability of Numerical
/// Algorithms, 2nd ed., section 3.1).
fn rounding_bound(operations: f64, epsilon: f64) -> f64 {
    let accumulated = operations * epsilon;
    accumulated / (1.0 - accumulated)
}

/// Coefficients `c_k` of the linear stability polynomial `sum c_k z^k`.
///
/// For `y' = lambda y` with `z = h lambda` an explicit tableau gives
/// `y_new = y (1 + z b.1 + z^2 b.A.1 + ...)`, so `c_0 = 1` and
/// `c_k = b . A^(k-1) . 1`. `A` is strictly lower triangular and `7 x 7`, so
/// `A^7 = 0` and the degree is at most 7. This path never forms stage
/// values, which keeps it independent of the stepper's stage recursion.
fn chain_coefficients(weights: [f64; 7], a: &[[f64; 7]; 7]) -> [f64; 8] {
    let mut coefficients = [1.0; 8];
    let mut chain = [1.0; 7];
    for coefficient in coefficients.iter_mut().skip(1) {
        *coefficient = weights.iter().zip(chain).map(|(w, c)| w * c).sum();
        chain = a.map(|row| row.iter().zip(chain).map(|(x, c)| x * c).sum());
    }
    coefficients
}

/// Horner evaluation of `sum c_k z^k`.
fn stability_polynomial(coefficients: &[f64; 8], z: f64) -> f64 {
    coefficients
        .iter()
        .rev()
        .fold(0.0, |accumulated, c| accumulated * z + c)
}

/// The coefficients with every tableau entry replaced by its magnitude: the
/// absolute majorant, which bounds the sum of all path terms of the
/// computation.
fn majorant_coefficients(weights: [f64; 7]) -> [f64; 8] {
    let a = <DormandPrince as ExplicitTableau<7>>::A;
    chain_coefficients(weights.map(f64::abs), &a.map(|row| row.map(f64::abs)))
}

/// The reference polynomials satisfy the order conditions, which guards the
/// oracle the multi-component test relies on.
///
/// A method of order `p` has `c_k = 1/k!` for `k <= p`. The primary weights
/// have order 5 and the embedded weights order 4, so their difference has
/// zero coefficients through `k = 4` and the estimate starts at `z^5`.
#[test]
fn reference_polynomials_satisfy_the_order_conditions() {
    let a = <DormandPrince as ExplicitTableau<7>>::A;
    let primary = chain_coefficients(DormandPrince::B, &a);
    let embedded = chain_coefficients(DormandPrince::B_EMBEDDED, &a);
    let primary_majorant = majorant_coefficients(DormandPrince::B);
    let embedded_majorant = majorant_coefficients(DormandPrince::B_EMBEDDED);
    // The reciprocal `1/k!` rounds once, so the bound takes one more operation.
    let unit = rounding_bound(COEFFICIENT_ROUNDED_OPERATIONS + 1.0, f64::EPSILON);
    let factorials = [1.0, 1.0, 2.0, 6.0, 24.0, 120.0];
    for (k, factorial) in factorials.into_iter().enumerate() {
        let expected = 1.0 / factorial;
        assert!(
            (primary[k] - expected).abs() <= unit * primary_majorant[k],
            "primary coefficient {k} is {}, not 1/{k}!",
            primary[k]
        );
        if k <= 4 {
            assert!(
                (embedded[k] - expected).abs() <= unit * embedded_majorant[k],
                "embedded coefficient {k} is {}, not 1/{k}!",
                embedded[k]
            );
        }
    }
    let leading = primary[5] - embedded[5];
    assert!(
        leading.abs() > unit * (primary_majorant[5] + embedded_majorant[5]),
        "the estimate must start at z^5 with a nonzero coefficient, got {leading}"
    );
}

/// `y_i' = -r_i y_i` over the components of [`RATES`].
struct LinearDecay;

impl<T: RealField> ExplicitSystem<T> for LinearDecay {
    type Error = Infallible;

    fn evaluate(
        &self,
        _time: Instant<T>,
        state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Self::Error> {
        for ((slope, value), rate) in derivative.iter_mut().zip(state).zip(RATES) {
            *slope = -(T::from_f64(rate) * *value);
        }
        Ok(())
    }
}

/// The first pair of components whose reference estimates `r_i`, `r_j` lie
/// within the sum of their estimate bounds `b_i`, `b_j`, if any.
///
/// An estimate `e` copied from one component to the other passes both
/// components' checks `|e - r_i| <= b_i` and `|e - r_j| <= b_j` exactly when
/// the intervals `r +- b` meet, that is when `|r_i - r_j| <= b_i + b_j`. A
/// fixture is therefore able to expose every copy only if it has no such pair.
fn first_copyable_pair(
    reference_estimates: [f64; 3],
    estimate_bounds: [f64; 3],
) -> Option<(usize, usize)> {
    [(0, 1), (1, 2), (0, 2)].into_iter().find(|&(i, j)| {
        (reference_estimates[i] - reference_estimates[j]).abs()
            <= estimate_bounds[i] + estimate_bounds[j]
    })
}

/// Hand-derived cases for [`first_copyable_pair`].
///
/// With `r_i = 0`, `b_i = 1`, `r_j = 1.5`, `b_j = 1` the copy `e = 1` passes
/// both checks, so the pair is reported; at `r_j = 2.5` the copy fails the
/// check of component `i`, so it is not. Equal intervals touching at
/// `|r_i - r_j| = b_i + b_j` still admit `e = 1`, so the boundary is reported.
/// Distances of 1.5 and 1.2 exceed the bound of one component, or of both,
/// but not the sum, which separates the sum from either bound alone. The last
/// two cases relate only the third pair, and order the references so that the
/// difference `r_i - r_j` is negative.
#[test]
fn a_pair_is_copyable_exactly_when_its_intervals_meet() {
    let unit_bounds = [1.0; 3];
    assert_eq!(
        first_copyable_pair([0.0, 1.5, 10.0], unit_bounds),
        Some((0, 1))
    );
    assert_eq!(
        first_copyable_pair([0.0, 2.0, 10.0], unit_bounds),
        Some((0, 1))
    );
    assert_eq!(first_copyable_pair([0.0, 2.5, 10.0], unit_bounds), None);
    assert_eq!(
        first_copyable_pair([0.0, 1.2, 10.0], [0.25, 1.0, 1.0]),
        Some((0, 1))
    );
    assert_eq!(
        first_copyable_pair([0.0, 10.0, 0.5], unit_bounds),
        Some((0, 2))
    );
    assert_eq!(first_copyable_pair([0.0, 5.0, 10.0], unit_bounds), None);
}

/// Every component of the primary result and of the error estimate equals
/// the independent stability-polynomial value, on a three-component state.
fn assert_each_component_matches_the_stability_polynomials<T: RealField>() {
    let scalar = type_name::<T>();
    let a = <DormandPrince as ExplicitTableau<7>>::A;
    let primary = chain_coefficients(DormandPrince::B, &a);
    let embedded = chain_coefficients(DormandPrince::B_EMBEDDED, &a);
    let primary_majorant = majorant_coefficients(DormandPrince::B);
    let embedded_majorant = majorant_coefficients(DormandPrince::B_EMBEDDED);
    let unit = rounding_bound(STEP_ROUNDED_OPERATIONS, T::EPSILON.to_f64())
        + rounding_bound(REFERENCE_ROUNDED_OPERATIONS, f64::EPSILON);

    let start = Instant::new(Time::from_base(T::from_f64(0.0))).expect("invariant: finite start");
    let step =
        StepSize::new(Time::from_base(T::from_f64(STEP))).expect("invariant: positive finite step");
    let state = INITIAL.map(T::from_f64);
    let mut output = [T::from_f64(0.0); 3];
    let mut error = [T::from_f64(0.0); 3];
    let mut workspace = StepWorkspace::<T, 7>::new(3).expect("invariant: nonzero workspace");
    let report = step_embedded_into(
        &LinearDecay,
        DormandPrince,
        start,
        step,
        &state,
        EmbeddedOutputs::new(&mut output, &mut error),
        &mut workspace,
    )
    .expect("invariant: linear rates are infallible");
    assert_eq!(report.evaluations(), 7);

    let mut expected_estimates = [0.0; 3];
    let mut estimate_bounds = [0.0; 3];
    let components = RATES.into_iter().zip(INITIAL).zip(output).zip(error);
    for (index, (((rate, initial), result), estimate)) in components.enumerate() {
        let z = -STEP * rate;
        let primary_value = stability_polynomial(&primary, z);
        let expected_result = initial * primary_value;
        let expected_estimate = initial * (primary_value - stability_polynomial(&embedded, z));
        let result_bound = unit * stability_polynomial(&primary_majorant, -z) * initial.abs();
        let estimate_bound = unit
            * (stability_polynomial(&primary_majorant, -z)
                + stability_polynomial(&embedded_majorant, -z))
            * initial.abs();

        assert!(
            expected_estimate.abs() > estimate_bound,
            "{scalar}: component {index} reference estimate {expected_estimate} is not above its bound {estimate_bound}"
        );
        let result = result.to_f64();
        assert!(
            (result - expected_result).abs() <= result_bound,
            "{scalar}: component {index} result {result} differs from {expected_result} by more than {result_bound}"
        );
        let estimate = estimate.to_f64();
        assert!(
            (estimate - expected_estimate).abs() <= estimate_bound,
            "{scalar}: component {index} estimate {estimate} differs from {expected_estimate} by more than {estimate_bound}"
        );
        expected_estimates[index] = expected_estimate;
        estimate_bounds[index] = estimate_bound;
    }
    assert_eq!(
        first_copyable_pair(expected_estimates, estimate_bounds),
        None,
        "{scalar}: reference estimates {expected_estimates:?} are within the sum of their bounds {estimate_bounds:?}, so a copied estimate would pass"
    );
}

#[test]
fn embedded_estimate_of_a_three_component_state_matches_the_stability_polynomials() {
    assert_each_component_matches_the_stability_polynomials::<f32>();
    assert_each_component_matches_the_stability_polynomials::<F32>();
    assert_each_component_matches_the_stability_polynomials::<f64>();
    assert_each_component_matches_the_stability_polynomials::<F64>();
}
