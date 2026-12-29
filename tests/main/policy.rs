//! Validation and value semantics for time-orchestration policies.

use aequitas::systems::si::quantities::Time;
use horae::{
    adaptive::{AdaptiveError, AdaptiveParameter, StepDecision},
    events::{EventSchedule, ScheduleError},
    subcycling::{SubcycleError, SubcyclePlan},
    time::{Instant, StepSize, TimeError},
};

use super::support::{build_controller, observation};

#[test]
fn time_values_enforce_finite_positive_contracts() {
    assert_eq!(
        Instant::new(Time::from_base(f64::NAN)),
        Err(TimeError::NonFinite)
    );
    assert_eq!(
        StepSize::new(Time::from_base(0.0)),
        Err(TimeError::NonPositiveStep)
    );
    assert_eq!(
        StepSize::new(Time::from_base(-1.0)),
        Err(TimeError::NonPositiveStep)
    );
    assert_eq!(
        StepSize::new(Time::from_base(f64::INFINITY)),
        Err(TimeError::NonFinite)
    );
}

#[test]
fn adaptive_controller_accepts_and_rejects_by_mixed_tolerance() {
    let controller = build_controller::<f64>(1.0e-3, 1.0e-2, 0.9, 0.2, 5.0)
        .expect("invariant: valid controller");
    let step = StepSize::new(Time::from_base(0.1)).expect("invariant: positive fixture");

    let accepted = controller
        .assess::<4>(step, observation(0.005, 1.0))
        .expect("invariant: finite observation");
    assert_eq!(accepted.decision(), StepDecision::Accept);
    // One mixed-scale multiply/add and one normalization division contribute
    // at most four first-order rounding units for these exact decimal inputs.
    assert!((accepted.normalized_error() - 5.0 / 11.0).abs() <= 4.0 * f64::EPSILON);
    assert!(accepted.scale() > 1.0);

    let rejected = controller
        .assess::<4>(step, observation(0.022, 1.0))
        .expect("invariant: finite observation");
    assert_eq!(rejected.decision(), StepDecision::Reject);
    // The same mixed-scale evaluation and division use the bound above.
    assert!((rejected.normalized_error() - 2.0).abs() <= 4.0 * f64::EPSILON);
    assert!(rejected.scale() < 1.0);
}

#[test]
fn adaptive_controller_monomorphizes_mixed_tolerance_for_f32() {
    let controller = build_controller(1.0e-3_f32, 1.0e-2_f32, 0.9_f32, 0.2_f32, 5.0_f32)
        .expect("invariant: valid f32 controller");
    let step = StepSize::new(Time::from_base(0.1_f32)).expect("invariant: positive f32 fixture");

    let accepted = controller
        .assess::<4>(step, observation(0.005_f32, 1.0_f32))
        .expect("invariant: finite f32 observation");
    assert_eq!(accepted.decision(), StepDecision::Accept);
    assert!((accepted.normalized_error() - (5.0_f32 / 11.0_f32)).abs() <= 8.0 * f32::EPSILON);
    assert!(accepted.scale() > 1.0_f32);

    let rejected = controller
        .assess::<4>(step, observation(0.022_f32, 1.0_f32))
        .expect("invariant: finite f32 observation");
    assert_eq!(rejected.decision(), StepDecision::Reject);
    assert!((rejected.normalized_error() - 2.0_f32).abs() <= 8.0 * f32::EPSILON);
    assert!(rejected.scale() < 1.0_f32);

    assert_eq!(
        controller.assess::<4>(step, observation(f32::NAN, 1.0_f32)),
        Err(AdaptiveError::NonFiniteObservation)
    );
}

#[test]
fn adaptive_controller_reports_invalid_inputs() {
    assert_eq!(
        build_controller::<f64>(0.0, 1.0e-2, 0.9, 0.2, 5.0),
        Err(AdaptiveError::InvalidParameter(
            AdaptiveParameter::AbsoluteTolerance
        ))
    );
    let controller = build_controller::<f64>(1.0e-3, 1.0e-2, 0.9, 0.2, 5.0)
        .expect("invariant: valid controller");
    let step = StepSize::new(Time::from_base(0.1)).expect("invariant: positive fixture");
    assert_eq!(
        controller.assess::<0>(step, observation(0.0, 1.0)),
        Err(AdaptiveError::InvalidOrder)
    );
    assert_eq!(
        controller.assess::<4>(step, observation(f64::NAN, 1.0)),
        Err(AdaptiveError::NonFiniteObservation)
    );
    let overflow_controller = build_controller::<f64>(1.0, f64::MAX, 0.9, 0.2, 5.0)
        .expect("invariant: finite parameters satisfy construction");
    assert_eq!(
        overflow_controller.assess::<4>(step, observation(1.0, f64::MAX)),
        Err(AdaptiveError::NonFiniteTolerance)
    );
}

#[test]
fn event_schedule_clips_to_exact_next_boundary() {
    let start: Instant<f64> =
        Instant::new(Time::from_base(1.0)).expect("invariant: finite fixture");
    let events = [
        start,
        Instant::new(Time::from_base(1.25)).expect("invariant: finite fixture"),
        Instant::new(Time::from_base(2.0)).expect("invariant: finite fixture"),
    ];
    let schedule = EventSchedule::new(&events).expect("invariant: sorted fixture");
    assert!(core::ptr::eq(schedule.events().as_ptr(), events.as_ptr()));

    let proposed = StepSize::new(Time::from_base(0.5)).expect("invariant: positive fixture");
    let clipped = schedule
        .clip_step(start, proposed)
        .expect("invariant: finite endpoint");
    assert_eq!(
        (*clipped.step().as_time().as_base()).to_bits(),
        0.25_f64.to_bits()
    );
    assert_eq!(clipped.event(), Some(events[1]));
    assert!(clipped.was_shortened());

    let exact = schedule
        .clip_step(
            start,
            StepSize::new(Time::from_base(0.25)).expect("invariant: positive fixture"),
        )
        .expect("invariant: finite endpoint");
    assert_eq!(exact.event(), Some(events[1]));
    assert!(!exact.was_shortened());
}

#[test]
fn event_clip_preserves_large_same_sign_endpoint_under_sterbenz() {
    let start_value = 1.0e8_f64;
    let start = Instant::new(Time::from_base(start_value)).expect("invariant: finite fixture");
    let event =
        Instant::new(Time::from_base(start_value + 1.0e-6)).expect("invariant: finite fixture");
    assert!(event > start, "fixture must survive scalar quantization");
    let schedule =
        EventSchedule::new(core::slice::from_ref(&event)).expect("invariant: singleton is sorted");
    let proposed = StepSize::new(Time::from_base(2.0e-6)).expect("invariant: positive fixture");

    let clipped = schedule
        .clip_step(start, proposed)
        .expect("invariant: finite endpoint");

    assert_eq!(clipped.event(), Some(event));
    assert_eq!(start.advance(clipped.step()), Ok(event));
}

#[test]
fn event_schedule_skips_duplicates_and_does_not_clip_without_crossing() {
    let start = Instant::new(Time::from_base(1.0)).expect("invariant: finite fixture");
    let events = [
        start,
        start,
        Instant::new(Time::from_base(2.0)).expect("invariant: finite fixture"),
    ];
    let schedule = EventSchedule::new(&events).expect("duplicate events remain sorted");

    assert_eq!(schedule.next_after(start), Some(events[2]));
    let proposed = StepSize::new(Time::from_base(0.5)).expect("invariant: positive fixture");
    let unchanged = schedule
        .clip_step(start, proposed)
        .expect("invariant: finite endpoint");
    assert_eq!(unchanged.step(), proposed);
    assert_eq!(unchanged.event(), None);
    assert!(!unchanged.was_shortened());

    let empty = EventSchedule::new(&[]).expect("empty schedule is valid");
    let empty_result = empty
        .clip_step(start, proposed)
        .expect("invariant: finite endpoint");
    assert_eq!(empty_result.step(), proposed);
    assert_eq!(empty_result.event(), None);
}

#[test]
fn event_schedule_rejects_decreasing_instants() {
    let events = [
        Instant::new(Time::from_base(2.0)).expect("invariant: finite fixture"),
        Instant::new(Time::from_base(1.0)).expect("invariant: finite fixture"),
    ];
    assert_eq!(
        EventSchedule::new(&events),
        Err(ScheduleError::Unsorted { index: 1 })
    );
}

#[test]
fn subcycle_plan_derives_only_ratio_and_child_step() {
    let plan = SubcyclePlan::<4>::new().expect("invariant: nonzero bounded ratio");
    let parent: StepSize<f64> =
        StepSize::new(Time::from_base(1.0)).expect("invariant: positive fixture");
    let child = plan
        .child_step(parent)
        .expect("invariant: representable child");
    assert_eq!(plan.ratio(), 4);
    assert_eq!((*child.as_time().as_base()).to_bits(), 0.25_f64.to_bits());
    assert_eq!(SubcyclePlan::<0>::new(), Err(SubcycleError::ZeroRatio));
}

#[test]
fn subcycle_ratio_three_reconstructs_with_derived_rounding_bound() {
    let plan = SubcyclePlan::<3>::new().expect("invariant: nonzero bounded ratio");
    let parent_value = 0.7_f64;
    let parent = StepSize::new(Time::from_base(parent_value)).expect("invariant: positive fixture");
    let child = plan
        .child_step(parent)
        .expect("invariant: representable child");
    let child_value = *child.as_time().as_base();
    let reconstructed = (child_value + child_value) + child_value;

    // Reciprocal, scaling multiplication, and two left-associated additions
    // contribute four round-to-nearest operations. With unit roundoff
    // u = epsilon / 2, the standard gamma_n bound is n*u/(1 - n*u).
    let unit_roundoff = f64::EPSILON / 2.0;
    let operation_count = 4.0_f64;
    let gamma_four = operation_count * unit_roundoff / (1.0 - operation_count * unit_roundoff);
    let bound = gamma_four * parent_value.abs();

    assert!((reconstructed - parent_value).abs() <= bound);
}

fn assert_ratio_three_reconstruction<T>()
where
    T: eunomia::RealField,
{
    let parent_value = T::from_f64(7.0);
    let parent =
        StepSize::new(Time::from_base(parent_value)).expect("invariant: positive parent step");
    let child = SubcyclePlan::<3>::new()
        .expect("invariant: nonzero ratio")
        .child_step(parent)
        .expect("invariant: representable child step");
    let child_value = *child.as_time().as_base();
    let reconstructed = child_value * T::from_f64(3.0);

    // One reciprocal and one scaling multiply contribute at most four first-
    // order rounding units at this fixed parent magnitude.
    let bound = T::from_f64(4.0) * T::EPSILON * parent_value.abs();
    assert!((reconstructed - parent_value).abs() <= bound);
}

#[test]
fn subcycle_ratio_three_reconstructs_within_scalar_rounding_bound() {
    assert_ratio_three_reconstruction::<f32>();
    assert_ratio_three_reconstruction::<f64>();
}
