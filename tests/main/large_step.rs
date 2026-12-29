//! Explicit steps whose duration exceeds the scalar's range once a tableau
//! weight multiplies it, although every clock, stage and endpoint is finite.
//!
//! Expected values come from the constant-rate solution `y = y0 + c h k`,
//! with `sum_j a[i][j] = c[i]` and `sum_j b[j] = 1`, and from the same step
//! taken at unit scale: every operation of a step is homogeneous under a
//! power-of-two change of the time or state unit, so the two runs must agree
//! bit for bit while nothing leaves the normal range.

use core::{
    cell::{Cell, RefCell},
    convert::Infallible,
};
use std::vec::Vec;

use aequitas::systems::si::quantities::Time;
use eunomia::{F16, FloatElement, RealField};
use horae::{
    integration::{
        EmbeddedOutputs, StepError, StepWorkspace, step_embedded_into, step_into,
        tableau::{DormandPrince, ExplicitTableau, Rk4},
    },
    system::ExplicitSystem,
    time::{Instant, StepSize},
};

/// Constant slopes that record each stage state and, like an equation of
/// state that only admits finite inputs, reject a non-finite one.
struct RecordedRate<'a, T> {
    slopes: &'a [T],
    stages: RefCell<Vec<Vec<T>>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct NonFiniteStage(usize);

impl<T: FloatElement> ExplicitSystem<T> for RecordedRate<'_, T> {
    type Error = NonFiniteStage;

    fn evaluate(
        &self,
        _time: Instant<T>,
        state: &[T],
        derivative: &mut [T],
    ) -> Result<(), NonFiniteStage> {
        let mut stages = self.stages.borrow_mut();
        stages.push(state.to_vec());
        if state.iter().any(|value| !value.is_finite()) {
            return Err(NonFiniteStage(stages.len()));
        }
        derivative.copy_from_slice(self.slopes);
        Ok(())
    }
}

/// Stage states, endpoint and signed error estimate of one step.
struct Step<T> {
    stages: Vec<Vec<T>>,
    end: Vec<T>,
    defect: Vec<T>,
}

fn bits<T: FloatElement>(values: &[T]) -> Vec<u64> {
    values
        .iter()
        .map(|value| value.to_f64().to_bits())
        .collect()
}

/// Take one Dormand--Prince step from time zero with both steppers, which
/// must agree on every stage and on the endpoint.
fn dormand_prince<T: FloatElement>(
    h: T,
    slopes: &[T],
    state: &[T],
) -> Result<Step<T>, StepError<NonFiniteStage>> {
    let start = Instant::new(Time::from_base(T::ZERO)).expect("invariant: finite zero");
    let step = StepSize::new(Time::from_base(h)).expect("invariant: positive finite duration");
    let mut workspace =
        StepWorkspace::<T, 7>::new(state.len()).expect("invariant: nonempty workspace");
    let recorded = || RecordedRate {
        slopes,
        stages: RefCell::new(Vec::new()),
    };

    let plain_rate = recorded();
    let mut plain = vec![T::ZERO; state.len()];
    let plain_result = step_into(
        &plain_rate,
        DormandPrince,
        start,
        step,
        state,
        &mut plain,
        &mut workspace,
    );
    let rate = recorded();
    let mut end = vec![T::ZERO; state.len()];
    let mut defect = vec![T::ZERO; state.len()];
    let result = step_embedded_into(
        &rate,
        DormandPrince,
        start,
        step,
        state,
        EmbeddedOutputs::new(&mut end, &mut defect),
        &mut workspace,
    );
    assert_eq!(plain_result, result);
    let _ = result?;
    let (stages, plain_stages) = (rate.stages.into_inner(), plain_rate.stages.into_inner());
    assert_eq!(stages, plain_stages);
    assert_eq!(bits(&end), bits(&plain));
    Ok(Step {
        stages,
        end,
        defect,
    })
}

/// Bound on `|computed - exact|`, in units of `|h k|`, for a row of `weights`.
///
/// Each product carries at most two relative roundings (weight conversion and
/// `h * weight`), and each of the `n` fused additions rounds a partial sum of
/// magnitude at most `|y0 / (h k)| + sum |w|`, so with `u = epsilon / 2` the
/// error is below `(n + 2) u (offset + sum |w|)` to first order. One more unit
/// covers the higher orders and the rounding of the expected value.
fn rounding_bound(weights: &[f64], offset: f64, epsilon: f64) -> f64 {
    let count = u32::try_from(weights.len()).expect("invariant: at most seven stages");
    let magnitude = offset + weights.iter().map(|weight| weight.abs()).sum::<f64>();
    f64::from(count + 3) * 0.5 * epsilon * magnitude
}

/// `h k` equals plus or minus one in component 0 and `h` times a zero slope
/// in component 1; `unit` is `1 / h` and `epsilon` the format's ulp of one.
fn assert_unit_increment<T: FloatElement>(h: f64, unit: f64, epsilon: f64) {
    for sign in [1.0, -1.0] {
        let slopes = [sign * unit, 0.0].map(T::from_f64);
        let initial = [0.0, 3.0].map(T::from_f64);
        let step = dormand_prince(T::from_f64(h), &slopes, &initial)
            .expect("every stage of this step is representable");
        assert_eq!(step.stages.len(), 7);
        for (stage, state) in step.stages.iter().enumerate() {
            let bound = rounding_bound(&DormandPrince::A[stage], 0.0, epsilon);
            let expected = sign * DormandPrince::C[stage];
            let computed = state[0].to_f64();
            assert!(
                (computed - expected).abs() <= bound,
                "stage {stage}: {computed} is not {expected} within {bound}"
            );
            assert_eq!(state[1].to_f64().to_bits(), 3.0_f64.to_bits());
        }
        let bound = rounding_bound(&DormandPrince::B, 0.0, epsilon);
        assert!((step.end[0].to_f64() - sign).abs() <= bound);
        assert_eq!(step.end[1].to_f64().to_bits(), 3.0_f64.to_bits());
        // Both weight rows sum to one, so a constant rate has no defect.
        assert!(step.defect[0].to_f64().abs() <= bound);
        assert_eq!(step.defect[1].to_f64().abs().to_bits(), 0);

        let reference = dormand_prince(T::ONE, &[sign, 0.0].map(T::from_f64), &initial)
            .expect("the unit step is finite");
        for (large, unit) in step.stages.iter().zip(&reference.stages) {
            assert_eq!(bits(large), bits(unit));
        }
        assert_eq!(bits(&step.end), bits(&reference.end));
        assert_eq!(bits(&step.defect), bits(&reference.defect));
    }
}

#[test]
fn a_unit_increment_survives_a_step_that_overflows_under_a_stage_weight() {
    let (single, double) = (f64::from(f32::EPSILON), f64::EPSILON);
    // -25360/2187 and 64448/6561 both carry these durations out of range.
    assert_unit_increment::<f32>(2.0_f64.powi(126), 2.0_f64.powi(-126), single);
    assert_unit_increment::<f64>(2.0_f64.powi(1022), 2.0_f64.powi(-1022), double);
    // The largest power of two each format holds; the slope is then
    // subnormal, still exactly.
    assert_unit_increment::<f32>(2.0_f64.powi(127), 2.0_f64.powi(-127), single);
    assert_unit_increment::<f64>(2.0_f64.powi(1023), 2.0_f64.powi(-1023), double);
    // Ordinary steps on the other side of the threshold.
    assert_unit_increment::<f32>(2.0_f64.powi(123), 2.0_f64.powi(-123), single);
    assert_unit_increment::<f64>(2.0_f64.powi(1019), 2.0_f64.powi(-1019), double);
}

#[test]
fn a_unit_increment_survives_the_same_overflow_in_binary16() {
    assert_unit_increment::<F16>(2.0_f64.powi(14), 2.0_f64.powi(-14), 2.0_f64.powi(-10));
}

/// The products `h a k` of stage five exceed the format on their own and are
/// representable only because the fused addition cancels them against the
/// state: with `scale = 2^(emax + 1)`, `y0 = 0.4 scale` and `h k = 0.15 scale`
/// keep every partial sum below `scale`, while `11.6 h k = 1.74 scale`.
fn assert_cancellation<T: RealField>(scale_exponent: i32) {
    let state = [T::from_f64(0.4)];
    let rate = [T::from_f64(0.3)];
    let reference = dormand_prince(T::from_f64(0.5), &rate, &state).expect("unit scale is finite");
    let half_scale = T::from_f64(2.0_f64.powi(scale_exponent - 1));
    let two = T::from_f64(2.0);
    let large_state = [state[0] * two * half_scale];
    let large =
        dormand_prince(half_scale, &rate, &large_state).expect("the cancelled sums are finite");
    let rescale = |values: &[T]| bits(&values.iter().map(|v| *v / half_scale).collect::<Vec<_>>());
    let doubled = |values: &[T]| bits(&values.iter().map(|v| *v * two).collect::<Vec<_>>());
    for (stage, expected) in large.stages.iter().zip(&reference.stages) {
        assert_eq!(rescale(stage), doubled(expected));
    }
    assert_eq!(rescale(&large.end), doubled(&reference.end));

    for (index, stage) in reference.stages.iter().enumerate() {
        let increment = 0.15;
        let expected = 0.4 + DormandPrince::C[index] * increment;
        let bound = increment
            * rounding_bound(
                &DormandPrince::A[index],
                0.4 / increment,
                T::EPSILON.to_f64(),
            );
        assert!((stage[0].to_f64() - expected).abs() <= bound);
    }
}

#[test]
fn fused_cancellation_against_a_large_state_is_kept() {
    assert_cancellation::<f32>(128);
    assert_cancellation::<f64>(1024);
}

#[test]
fn an_unrepresentable_increment_stays_non_finite() {
    // The endpoint 2^1023 * 4 has no binary64 value: the finite-state check
    // sees a non-finite stage rather than a finite wrong one.
    for (rate, sign) in [(4.0, 1.0), (-4.0, -1.0)] {
        let result = dormand_prince(2.0_f64.powi(1023), &[rate], &[0.0]);
        assert!(matches!(
            result,
            Err(StepError::System(NonFiniteStage(stage))) if stage > 1
        ));

        // RK4's unit weights never leave the ordinary product; it reports the
        // same overflow with its sign when the system does not object.
        let start = Instant::new(Time::from_base(0.0)).expect("invariant: finite zero");
        let step = StepSize::new(Time::from_base(2.0_f64.powi(1023)))
            .expect("invariant: positive finite duration");
        let mut workspace = StepWorkspace::<f64, 4>::new(1).expect("invariant: one component");
        let mut end = [0.0];
        let _ = step_into(
            &Unchecked(rate),
            Rk4,
            start,
            step,
            &[0.0],
            &mut end,
            &mut workspace,
        )
        .expect("the clock is finite and the system accepts any state");
        assert_eq!(end[0].to_bits(), (sign * f64::INFINITY).to_bits());
    }
}

struct Unchecked(f64);

impl ExplicitSystem<f64> for Unchecked {
    type Error = Infallible;

    fn evaluate(&self, _: Instant<f64>, _: &[f64], slopes: &mut [f64]) -> Result<(), Infallible> {
        slopes.fill(self.0);
        Ok(())
    }
}

/// Rejects the stage evaluation numbered `at`, starting from one.
struct RejectAt {
    at: usize,
    calls: Cell<usize>,
}

impl ExplicitSystem<f64> for RejectAt {
    type Error = usize;

    fn evaluate(&self, _: Instant<f64>, _: &[f64], slopes: &mut [f64]) -> Result<(), usize> {
        self.calls.set(self.calls.get() + 1);
        slopes.fill(2.0_f64.powi(-1022));
        if self.calls.get() == self.at {
            Err(self.at)
        } else {
            Ok(())
        }
    }
}

#[test]
fn a_rejected_stage_of_a_large_step_leaves_the_outputs_alone() {
    let start = Instant::new(Time::from_base(0.0)).expect("invariant: finite zero");
    let step = StepSize::new(Time::from_base(2.0_f64.powi(1022)))
        .expect("invariant: positive finite duration");
    let mut workspace = StepWorkspace::<f64, 7>::new(1).expect("invariant: one component");
    for at in 1..=7 {
        let reject = || RejectAt {
            at,
            calls: Cell::new(0),
        };
        let (mut plain, mut end, mut defect) = ([-1.25], [-2.5], [-3.75]);
        let plain_result = step_into(
            &reject(),
            DormandPrince,
            start,
            step,
            &[0.0],
            &mut plain,
            &mut workspace,
        );
        assert_eq!(plain_result, Err(StepError::System(at)));
        let result = step_embedded_into(
            &reject(),
            DormandPrince,
            start,
            step,
            &[0.0],
            EmbeddedOutputs::new(&mut end, &mut defect),
            &mut workspace,
        );
        assert_eq!(result, Err(StepError::System(at)));
        assert_eq!(
            [plain[0], end[0], defect[0]].map(f64::to_bits),
            [-1.25, -2.5, -3.75].map(f64::to_bits)
        );
    }
}
