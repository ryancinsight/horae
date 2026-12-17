//! A positive step must move the represented clock before changing state.

use core::{cell::Cell, convert::Infallible};

use aequitas::systems::si::quantities::Time;
use eunomia::RealField;
use horae::{
    events::EventSchedule,
    integration::{
        BackwardEuler, EmbeddedOutputs, ImplicitStepError, ImplicitWorkspace, ResidualTolerance,
        StepError, StepWorkspace, step_embedded_into, step_implicit_into, step_into,
        tableau::{DormandPrince, Euler},
    },
    system::{ExplicitSystem, ImplicitSystem},
    time::{Instant, StepSize, TimeError},
};

#[derive(Default)]
struct ConstantRate(Cell<usize>);

impl<T: RealField> ExplicitSystem<T> for ConstantRate {
    type Error = Infallible;

    fn evaluate(
        &self,
        _time: Instant<T>,
        _state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Self::Error> {
        self.0.set(self.0.get() + 1);
        derivative.fill(T::from_f64(1.0));
        Ok(())
    }
}

impl<T: RealField> ImplicitSystem<T> for ConstantRate {
    fn jacobian(
        &self,
        _time: Instant<T>,
        _state: &[T],
        jacobian: &mut [T],
    ) -> Result<(), Self::Error> {
        jacobian.fill(T::from_f64(0.0));
        Ok(())
    }
}

fn endpoints<T: RealField>(epoch: T, small: T) -> (Instant<T>, StepSize<T>) {
    (
        Instant::new(Time::from_base(epoch)).expect("finite epoch"),
        StepSize::new(Time::from_base(small)).expect("positive step"),
    )
}

#[test]
fn clock_rejects_absorbed_positive_steps_in_both_precisions() {
    let (start32, step32) = endpoints(1000.0_f32, 1.0e-5);
    let (start64, step64) = endpoints(1.0e6_f64, 1.0e-11);
    assert_eq!(start32.advance(step32), Err(TimeError::NoProgress));
    assert_eq!(start64.advance(step64), Err(TimeError::NoProgress));
}

#[test]
fn one_ulp_still_advances_at_positive_and_negative_epochs() {
    for epoch in [1000.0_f32, -1000.0_f32] {
        let (start, step) = endpoints(epoch, epoch.next_up() - epoch);
        assert_eq!(
            start.advance(step),
            Instant::new(Time::from_base(epoch.next_up()))
        );
    }
    for epoch in [1.0e6_f64, -1.0e6_f64] {
        let (start, step) = endpoints(epoch, epoch.next_up() - epoch);
        assert_eq!(
            start.advance(step),
            Instant::new(Time::from_base(epoch.next_up()))
        );
    }
}

#[test]
fn endpoint_overflow_still_reports_non_finite() {
    let (start, step) = endpoints(f64::MAX, f64::MAX);
    assert_eq!(start.advance(step), Err(TimeError::NonFinite));
}

#[test]
fn fixed_step_errors_without_evaluating_or_replacing_output() {
    let (start, step) = endpoints(1000.0_f32, 1.0e-5);
    let system = ConstantRate::default();
    let mut output = [25.0_f32];
    let mut workspace = StepWorkspace::<f32, 1>::new(1).expect("nonzero dimension");
    let result = step_into(
        &system,
        Euler,
        start,
        step,
        &[0.0],
        &mut output,
        &mut workspace,
    );
    assert!(matches!(
        result,
        Err(StepError::Time(TimeError::NoProgress))
    ));
    assert_eq!(output.map(f32::to_bits), [25.0_f32.to_bits()]);
    assert_eq!(system.0.get(), 0);
}

#[test]
fn embedded_step_errors_without_evaluating_or_replacing_either_output() {
    let (start, step) = endpoints(1.0e6_f64, 1.0e-11);
    let system = ConstantRate::default();
    let mut output = [25.0_f64];
    let mut estimate = [31.0_f64];
    let mut workspace = StepWorkspace::<f64, 7>::new(1).expect("nonzero dimension");
    let result = step_embedded_into(
        &system,
        DormandPrince,
        start,
        step,
        &[0.0],
        EmbeddedOutputs::new(&mut output, &mut estimate),
        &mut workspace,
    );
    assert!(matches!(
        result,
        Err(StepError::Time(TimeError::NoProgress))
    ));
    assert_eq!(output.map(f64::to_bits), [25.0_f64.to_bits()]);
    assert_eq!(estimate.map(f64::to_bits), [31.0_f64.to_bits()]);
    assert_eq!(system.0.get(), 0);
}

#[test]
fn implicit_step_errors_before_the_predictor() {
    let (start, step) = endpoints(1000.0_f32, 1.0e-5);
    let system = ConstantRate::default();
    let mut output = [25.0_f32];
    let mut workspace = ImplicitWorkspace::<f32>::new(1).expect("nonzero dimension");
    let result = step_implicit_into(
        &system,
        BackwardEuler,
        start,
        step,
        &[0.0],
        &mut output,
        &mut workspace,
        ResidualTolerance::absolute(1e-5),
    );
    assert!(matches!(
        result,
        Err(ImplicitStepError::Time(TimeError::NoProgress))
    ));
    assert_eq!(output.map(f32::to_bits), [25.0_f32.to_bits()]);
    assert_eq!(system.0.get(), 0);
}

#[test]
fn schedule_exposes_the_unrepresentable_step() {
    let (start, step) = endpoints(1.0e6_f64, 1.0e-11);
    let schedule = EventSchedule::new(&[]).expect("empty schedule");
    assert_eq!(schedule.clip_step(start, step), Err(TimeError::NoProgress));
}
