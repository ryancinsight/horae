//! Retry progress is a property of the represented time, not just the factor.
use aequitas::systems::si::quantities::Time;
use eunomia::{FloatElement, NumericElement};
use horae::{
    adaptive::{AdaptiveError, AdaptiveParameter, StepDecision},
    time::{Instant, StepSize, TimeError},
};

use super::support::{build_controller, observation};

fn step<T: FloatElement>(h: T) -> StepSize<T> {
    StepSize::new(Time::from_base(h)).expect("positive finite fixture")
}

fn boundary<T: FloatElement>() {
    let zero = <T as NumericElement>::ZERO;
    let one = <T as NumericElement>::ONE;
    let two = one + one;
    let half = one / two;
    assert_eq!(
        build_controller(one, zero, half, one, one),
        Err(AdaptiveError::InvalidParameter(
            AdaptiveParameter::MinimumScale
        ))
    );
    let controller = build_controller(one, zero, half, half, one).expect("minimum equals safety");
    let report = controller
        .assess::<1>(step(one), observation(two, one))
        .expect("exact half step");
    assert_eq!(
        (report.decision(), report.suggested_step()),
        (StepDecision::Reject, step(half))
    );
}

#[test]
fn minimum_boundary_across_scalar_formats() {
    boundary::<f32>();
    boundary::<f64>();
    boundary::<eunomia::F32>();
    boundary::<eunomia::F64>();
    boundary::<eunomia::F16>();
    boundary::<eunomia::Bf16>();
    boundary::<eunomia::F8>();
    boundary::<eunomia::Bf8>();
    boundary::<eunomia::F4>();
    boundary::<eunomia::Bf4>();
}

#[test]
fn minimum_above_safety_remains_binding() {
    let h = step(0.01_f64);
    for minimum in [0.9, 0.95, 1.0_f64.next_down()] {
        let controller = build_controller::<f64>(1e-8, 1e-5, 0.9, minimum, 5.).expect("admitted");
        let report = controller
            .assess::<4>(h, observation(1e-3, 1.))
            .expect("resolvable shrinkage");
        assert_eq!(report.decision(), StepDecision::Reject);
        assert_eq!(report.suggested_step(), step(0.01 * minimum));
        assert!(report.suggested_step() < h);
    }
}

#[test]
fn rounded_product_and_underflow_are_terminal_but_accept_may_hold() {
    let h = step(f32::from_bits(1));
    let controller = build_controller::<f32>(1., 0., 1., 0.25, 1.).expect("valid");
    // 1/sqrt(2) rounds the product up to one subnormal unit.
    assert_eq!(
        controller.assess::<1>(h, observation(2., 1.)),
        Err(AdaptiveError::NoRetryProgress)
    );
    assert_eq!(
        controller.assess::<1>(h, observation(16., 1.)),
        Err(AdaptiveError::SuggestedStep(TimeError::NonPositiveStep))
    );
    let report = controller
        .assess::<1>(h, observation(1., 1.))
        .expect("equal tolerance");
    assert_eq!(
        (report.decision(), report.suggested_step()),
        (StepDecision::Accept, h)
    );
}

#[test]
fn every_positive_f8_step_shrinks_or_reports_the_exact_failure() {
    use eunomia::F8;
    let controller = build_controller(
        F8::from_f32(1.),
        F8::from_f32(0.),
        F8::from_f32(0.75),
        F8::from_f32(0.75),
        F8::from_f32(1.),
    )
    .expect("valid");
    let mut count = 0;
    for bits in 0..=u8::MAX {
        let Ok(h) = StepSize::new(Time::from_base(F8(bits))) else {
            continue;
        };
        count += 1;
        let report = controller.assess::<1>(h, observation(F8::from_f32(4.), F8::from_f32(1.)));
        let expected = F8::from_f32(F8(bits).to_f32() * 0.75);
        if expected == F8(bits) {
            assert_eq!(report, Err(AdaptiveError::NoRetryProgress));
        } else {
            let report = report.expect("smaller step");
            assert_eq!(report.decision(), StepDecision::Reject);
            assert_eq!(report.suggested_step(), step(expected));
            assert!(report.suggested_step() < h);
        }
    }
    // E4M3 has 15 finite exponent fields, eight significands and one positive zero.
    assert_eq!(count, 15 * 8 - 1);
}

// Euler for y' = 2t has exact local defect h². At tolerance 1/N²,
// halving from one yields N equal steps with total error 1/N.
fn euler<T: FloatElement>() {
    let zero = <T as NumericElement>::ZERO;
    let one = <T as NumericElement>::ONE;
    let two = one + one;
    for levels in 1..=4 {
        let steps = 1_u32 << levels;
        let size = one / T::from_f64(f64::from(steps));
        let controller = build_controller(size * size, zero, one, one / two, one).expect("valid");
        let mut t = Instant::new(Time::from_base(zero)).expect("origin");
        let mut y = zero;
        let mut h = step(one);
        for i in 0..levels + steps {
            let dt = *h.as_time().as_base();
            let trial = y + two * *t.as_time().as_base() * dt;
            let report = controller
                .assess::<1>(h, observation(dt * dt, y))
                .expect("exact dyadic march");
            if i < levels {
                assert_eq!(report.decision(), StepDecision::Reject);
                assert!(report.suggested_step() < h);
            } else {
                assert_eq!(report.decision(), StepDecision::Accept);
                assert_eq!(h, step(size));
                y = trial;
                t = t.advance(h).expect("exact advance");
            }
            h = report.suggested_step();
        }
        assert_eq!((*t.as_time().as_base(), one - y), (one, size));
    }
}

#[test]
fn first_order_global_error_halves_per_refinement() {
    euler::<f32>();
    euler::<f64>();
    euler::<eunomia::F16>();
    euler::<eunomia::Bf16>();
}
