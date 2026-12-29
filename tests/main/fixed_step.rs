//! Value-semantic fixed-step integration tests.

use core::{convert::Infallible, fmt};

use aequitas::systems::si::quantities::Time;
use eunomia::{NumericElement, RealField};
use horae::{
    integration::{
        SliceRole, StepError, StepWorkspace, step_into,
        tableau::{DormandPrince, Euler, ExplicitTableau, Midpoint, Rk4},
    },
    system::ExplicitSystem,
    time::{Instant, StepSize},
};

#[derive(Clone, Copy)]
struct ConstantRate<T>(T);

impl<T> ExplicitSystem<T> for ConstantRate<T>
where
    T: RealField,
{
    type Error = Infallible;

    fn evaluate(
        &self,
        _time: Instant<T>,
        _state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Self::Error> {
        derivative.fill(self.0);
        Ok(())
    }
}

fn assert_constant_rate<T>()
where
    T: RealField,
{
    let start =
        Instant::new(Time::from_base(T::from_f64(0.25))).expect("invariant: finite start fixture");
    let step =
        StepSize::new(Time::from_base(T::from_f64(0.5))).expect("invariant: positive step fixture");
    let initial = [T::from_f64(1.0), T::from_f64(-2.0)];
    let expected = [T::from_f64(2.5), T::from_f64(-0.5)];
    let rate = ConstantRate(T::from_f64(3.0));

    let mut euler_output = [<T as NumericElement>::ZERO; 2];
    let mut euler_workspace = StepWorkspace::<T, 1>::new(2).expect("invariant: nonzero workspace");
    let euler_report = step_into(
        &rate,
        Euler,
        start,
        step,
        &initial,
        &mut euler_output,
        &mut euler_workspace,
    )
    .expect("invariant: infallible constant system");
    assert_eq!(euler_output, expected);
    assert_eq!(euler_report.evaluations(), 1);

    let mut midpoint_output = [<T as NumericElement>::ZERO; 2];
    let mut midpoint_workspace =
        StepWorkspace::<T, 2>::new(2).expect("invariant: nonzero workspace");
    let midpoint_report = step_into(
        &rate,
        Midpoint,
        start,
        step,
        &initial,
        &mut midpoint_output,
        &mut midpoint_workspace,
    )
    .expect("invariant: infallible constant system");
    assert_eq!(midpoint_output, expected);
    assert_eq!(midpoint_report.evaluations(), 2);

    let mut rk_output = [<T as NumericElement>::ZERO; 2];
    let mut rk_workspace = StepWorkspace::<T, 4>::new(2).expect("invariant: nonzero workspace");
    let rk_report = step_into(
        &rate,
        Rk4,
        start,
        step,
        &initial,
        &mut rk_output,
        &mut rk_workspace,
    )
    .expect("invariant: infallible constant system");
    for (actual, exact) in rk_output.into_iter().zip(expected) {
        // Four coefficient conversions, products, and additions contribute at
        // most 32 first-order rounding units at this fixture's result scale.
        let bound = T::from_f64(32.0) * T::from_f64(3.0) * T::from_f64(0.5) * T::EPSILON;
        assert!((actual - exact).abs() <= bound);
    }
    assert_eq!(rk_report.evaluations(), 4);
    assert_eq!(*rk_report.end().as_time().as_base(), T::from_f64(0.75));
}

#[test]
fn constant_rate_is_exact_for_each_method_and_scalar() {
    assert_constant_rate::<f32>();
    assert_constant_rate::<f64>();
}

#[derive(Clone, Copy)]
struct ExponentialRate;

impl<T> ExplicitSystem<T> for ExponentialRate
where
    T: RealField,
{
    type Error = Infallible;

    fn evaluate(
        &self,
        _time: Instant<T>,
        state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Self::Error> {
        derivative[0] = state[0];
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct TimeAffineRate;

impl<T> ExplicitSystem<T> for TimeAffineRate
where
    T: RealField,
{
    type Error = Infallible;

    fn evaluate(
        &self,
        time: Instant<T>,
        state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Self::Error> {
        derivative[0] = *time.as_time().as_base() + state[0];
        Ok(())
    }
}

fn march_system<T, System, Method, const STAGES: usize>(
    system: &System,
    method: Method,
    subdivisions: usize,
) -> f64
where
    T: RealField,
    System: ExplicitSystem<T>,
    System::Error: fmt::Debug,
    Method: ExplicitTableau<STAGES> + Copy,
{
    let subdivision_count = u32::try_from(subdivisions).expect("fixture count fits u32");
    let step_value = T::from_f64(1.0 / f64::from(subdivision_count));
    let step = StepSize::new(Time::from_base(step_value)).expect("invariant: positive step");
    let start = Instant::new(Time::from_base(T::from_f64(0.0))).expect("invariant: finite start");
    let mut time = start;
    let mut state = [T::from_f64(1.0)];
    let mut output = [<T as NumericElement>::ZERO];
    let mut workspace = StepWorkspace::<T, STAGES>::new(1).expect("invariant: nonzero workspace");

    for _ in 0..subdivisions {
        let report = step_into(
            system,
            method,
            time,
            step,
            &state,
            &mut output,
            &mut workspace,
        )
        .expect("invariant: exponential system is infallible");
        state.copy_from_slice(&output);
        time = report.end();
    }

    state[0].to_f64()
}

fn observed_order<T, System, Method, const STAGES: usize>(
    system: &System,
    method: Method,
    exact: f64,
    coarse_subdivisions: usize,
) -> (f64, f64, f64)
where
    T: RealField,
    System: ExplicitSystem<T>,
    System::Error: fmt::Debug,
    Method: ExplicitTableau<STAGES> + Copy,
{
    let coarse = march_system::<T, System, Method, STAGES>(system, method, coarse_subdivisions);
    let fine = march_system::<T, System, Method, STAGES>(
        system,
        method,
        coarse_subdivisions
            .checked_mul(2)
            .expect("invariant: refinement count does not overflow"),
    );
    let coarse_error = (coarse - exact).abs();
    let fine_error = (fine - exact).abs();
    let rate = (coarse_error / fine_error).ln() / core::f64::consts::LN_2;
    (coarse_error, fine_error, rate)
}

#[expect(
    clippy::float_cmp,
    reason = "the rounded convergence class is the discrete oracle"
)]
fn assert_formal_order<T, System, Method, const STAGES: usize>(
    system: &System,
    method: Method,
    exact: f64,
    coarse_subdivisions: usize,
) where
    T: RealField,
    System: ExplicitSystem<T>,
    System::Error: fmt::Debug,
    Method: ExplicitTableau<STAGES> + Copy,
{
    let (coarse_error, fine_error, observed) =
        observed_order::<T, System, Method, STAGES>(system, method, exact, coarse_subdivisions);
    let formal =
        f64::from(u32::try_from(Method::ORDER).expect("invariant: tableau order fits u32"));

    // The dyadic refinement ratio is classified by its nearest formal order.
    // This is an order-class check, not a fabricated decimal accuracy claim:
    // the closed-form oracle supplies the value and the classification has no
    // tunable tolerance.
    assert!(coarse_error > fine_error, "refinement must reduce error");
    assert_eq!(
        observed.round(),
        formal,
        "{} observed order {observed}",
        core::any::type_name::<Method>()
    );
}

#[test]
fn refinement_recovers_each_tableau_order_against_closed_form_solution() {
    let system = ExponentialRate;
    let exact = core::f64::consts::E;
    assert_formal_order::<f64, _, _, 1>(&system, Euler, exact, 16);
    assert_formal_order::<f64, _, _, 2>(&system, Midpoint, exact, 16);
    assert_formal_order::<f64, _, _, 4>(&system, Rk4, exact, 16);
    assert_formal_order::<f64, _, _, 7>(&system, DormandPrince, exact, 16);
}

#[test]
fn refinement_order_class_is_stable_for_f32() {
    // The f64 test covers all tableaus. At this finite dyadic range the
    // embedded fifth-order f32 signal is below its rounding floor, so the
    // f32 check is limited to the non-embedded tableaus with a resolvable
    // truncation signal; generic execution of Dormand--Prince remains covered
    // by the existing f32/f64 embedded tests.
    let system = ExponentialRate;
    let exact = core::f64::consts::E;
    assert_formal_order::<f32, _, _, 1>(&system, Euler, exact, 4);
    assert_formal_order::<f32, _, _, 2>(&system, Midpoint, exact, 4);
    assert_formal_order::<f32, _, _, 4>(&system, Rk4, exact, 4);
}

#[test]
fn refinement_recovers_each_tableau_order_for_time_dependent_solution() {
    let system = TimeAffineRate;
    // The exact solution of y' = t + y, y(0) = 1, at t = 1 is 2e - 2.
    let exact = 2.0_f64.mul_add(core::f64::consts::E, -2.0);
    assert_formal_order::<f64, _, _, 1>(&system, Euler, exact, 64);
    assert_formal_order::<f64, _, _, 2>(&system, Midpoint, exact, 64);
    assert_formal_order::<f64, _, _, 4>(&system, Rk4, exact, 64);
    assert_formal_order::<f64, _, _, 7>(&system, DormandPrince, exact, 64);
}

struct TimeRate;

impl ExplicitSystem<f64> for TimeRate {
    type Error = Infallible;

    fn evaluate(
        &self,
        time: Instant<f64>,
        _state: &[f64],
        derivative: &mut [f64],
    ) -> Result<(), Self::Error> {
        derivative.fill(*time.as_time().as_base());
        Ok(())
    }
}

#[test]
fn midpoint_uses_tableau_stage_time() {
    let start = Instant::new(Time::from_base(1.0)).expect("invariant: finite fixture");
    let step = StepSize::new(Time::from_base(0.5)).expect("invariant: positive fixture");
    let mut output = [0.0];
    let mut workspace = StepWorkspace::<f64, 2>::new(1).expect("invariant: valid workspace");
    let report = step_into(
        &TimeRate,
        Midpoint,
        start,
        step,
        &[0.0],
        &mut output,
        &mut workspace,
    )
    .expect("invariant: infallible system");
    assert_eq!(report.evaluations(), 2);
    // Integral of t over [1, 1.5] is exactly 0.625, and midpoint evaluates at
    // 1.25 so the method is exact for this linear time dependence.
    assert_eq!(output[0].to_bits(), 0.625_f64.to_bits());
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EvaluationFailure;

impl fmt::Display for EvaluationFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("fixture rejected evaluation")
    }
}

impl core::error::Error for EvaluationFailure {}

struct FailingSystem;

impl ExplicitSystem<f64> for FailingSystem {
    type Error = EvaluationFailure;

    fn evaluate(
        &self,
        _time: Instant<f64>,
        _state: &[f64],
        _derivative: &mut [f64],
    ) -> Result<(), Self::Error> {
        Err(EvaluationFailure)
    }
}

#[test]
fn shape_and_system_errors_preserve_failure_context() {
    let start = Instant::new(Time::from_base(0.0)).expect("invariant: finite fixture");
    let step = StepSize::new(Time::from_base(0.1)).expect("invariant: positive fixture");
    let mut workspace = StepWorkspace::<f64, 1>::new(2).expect("invariant: valid workspace");
    let mut short_output = [0.0];

    let shape_error = step_into(
        &FailingSystem,
        Euler,
        start,
        step,
        &[1.0, 2.0],
        &mut short_output,
        &mut workspace,
    )
    .expect_err("output dimension differs");
    assert_eq!(
        shape_error,
        StepError::DimensionMismatch {
            role: SliceRole::Output,
            expected: 2,
            actual: 1,
        }
    );

    let mut output = [0.0, 0.0];
    let system_error = step_into(
        &FailingSystem,
        Euler,
        start,
        step,
        &[1.0, 2.0],
        &mut output,
        &mut workspace,
    )
    .expect_err("fixture always rejects evaluation");
    assert_eq!(system_error, StepError::System(EvaluationFailure));
}

fn assert_tiny_rk4<T: RealField>(h: T, rate: T, exact: T, tolerance: f64) {
    let start = Instant::new(Time::from_base(T::from_f64(0.0))).expect("invariant: finite zero");
    let step = StepSize::new(Time::from_base(h)).expect("invariant: positive finite duration");
    let mut workspace = StepWorkspace::<T, 4>::new(1).expect("invariant: one-component workspace");
    let mut output = [T::from_f64(0.0)];
    let report = step_into(
        &ConstantRate(rate),
        Rk4,
        start,
        step,
        &[T::from_f64(0.0)],
        &mut output,
        &mut workspace,
    )
    .expect("invariant: valid infallible step");
    assert_eq!(*report.end().as_time().as_base(), h);
    let relative_error = ((output[0] - exact) / exact).to_f64().abs();
    assert!(
        relative_error <= tolerance,
        "expected {exact:?}, got {:?}",
        output[0]
    );
}

#[test]
fn rk4_preserves_representable_increment_at_minimum_native_steps() {
    assert_tiny_rk4(
        f64::from_bits(1),
        2.0_f64.powi(1022),
        2.0_f64.powi(-52),
        2.0 * f64::EPSILON,
    );
    assert_tiny_rk4(
        f32::from_bits(1),
        -2.0_f32.powi(126),
        -2.0_f32.powi(-23),
        2.0 * f64::from(f32::EPSILON),
    );
}

struct MidpointStage {
    seen: core::cell::Cell<u32>,
}

impl ExplicitSystem<f64> for MidpointStage {
    type Error = Infallible;

    fn evaluate(
        &self,
        time: Instant<f64>,
        state: &[f64],
        derivative: &mut [f64],
    ) -> Result<(), Self::Error> {
        let call = self.seen.get();
        self.seen.set(call + 1);
        assert_eq!(time.as_time().as_base().to_bits(), 0);
        if call == 0 {
            assert_eq!(state[0].to_bits(), 0);
            derivative[0] = 2.0_f64.powi(1022);
        } else {
            assert_eq!(state[0].to_bits(), 2.0_f64.powi(-53).to_bits());
            derivative[0] = -2.0_f64.powi(1022);
        }
        Ok(())
    }
}

#[test]
fn midpoint_preserves_tiny_stage_state_independently_of_rounded_clock() {
    let system = MidpointStage {
        seen: core::cell::Cell::new(0),
    };
    let start = Instant::new(Time::from_base(0.0)).expect("invariant: finite zero");
    let step = StepSize::new(Time::from_base(f64::from_bits(1)))
        .expect("invariant: positive finite duration");
    let mut workspace =
        StepWorkspace::<f64, 2>::new(1).expect("invariant: one-component workspace");
    let mut output = [0.0];
    let _ = step_into(
        &system,
        Midpoint,
        start,
        step,
        &[0.0],
        &mut output,
        &mut workspace,
    )
    .expect("invariant: valid infallible step");
    assert_eq!(output[0].to_bits(), (-2.0_f64.powi(-52)).to_bits());
    assert_eq!(system.seen.get(), 2);
}

#[test]
fn rk4_preserves_subnormal_weights_of_a_normal_step() {
    // The first and last weights make MIN_POSITIVE / 6 subnormal in binary32.
    let h = f32::MIN_POSITIVE;
    let slope = f32::MAX;
    assert_tiny_rk4(h, slope, h * slope, 2.0 * f64::from(f32::EPSILON));
}

#[test]
fn dormand_prince_tiny_step_with_maximum_slope_stays_finite() {
    use horae::integration::{EmbeddedOutputs, step_embedded_into};

    let h = f64::from_bits(1);
    let exact = h * f64::MAX;
    let start = Instant::new(Time::from_base(0.0)).expect("invariant: finite zero");
    let step = StepSize::new(Time::from_base(h)).expect("invariant: positive finite duration");
    let mut workspace =
        StepWorkspace::<f64, 7>::new(1).expect("invariant: one-component workspace");
    let mut output = [0.0];
    let mut defect = [0.0];
    let _ = step_embedded_into(
        &ConstantRate(f64::MAX),
        DormandPrince,
        start,
        step,
        &[0.0],
        EmbeddedOutputs::new(&mut output, &mut defect),
        &mut workspace,
    )
    .expect("invariant: valid infallible step");
    assert!((output[0] - exact).abs() <= 4.0 * f64::EPSILON * exact);
    assert!(defect[0].abs() <= 4.0 * f64::EPSILON * exact);
}

#[test]
fn sealed_tableau_weights_support_native_range_scaling() {
    fn check<M: ExplicitTableau<N>, const N: usize>(_: M) {
        assert!(
            M::A.into_iter()
                .flatten()
                .chain(M::B)
                .map(f64::abs)
                .filter(|&weight| weight > 0.0)
                .all(|weight| weight > 1.0 / 1024.0 && weight < 16.0)
        );
    }
    // All fixed explicit methods are sealed; check each concrete member.
    check(Euler);
    check(Midpoint);
    check(Rk4);
    check(DormandPrince);
}
