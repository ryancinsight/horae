//! The typed adaptive seam reproduces the scalar controller.
//!
//! The figures are the 2026-12-09 reproduction: absolute tolerance `1e-8`,
//! relative tolerance `1e-5`, safety `0.9`, scale limits `0.2` and `5`, step
//! `0.1`.

use aequitas::systems::si::quantities::{Dimensionless, Time};
use eunomia::{FloatElement, NumericElement};
use horae::{
    adaptive::{
        AdaptiveController, AdaptiveObservation, AdaptiveTolerances, StepDecision, StepScaleLimits,
    },
    integration::ResidualTolerance,
    time::StepSize,
};

fn limits(safety: f64, min: f64, max: f64) -> StepScaleLimits<f64> {
    StepScaleLimits {
        safety: Dimensionless::from_base(safety),
        min: Dimensionless::from_base(min),
        max: Dimensionless::from_base(max),
    }
}

fn typed() -> AdaptiveController<f64> {
    AdaptiveController::from_tolerances(
        AdaptiveTolerances {
            absolute: 1.0e-8,
            relative: Dimensionless::from_base(1.0e-5),
        },
        limits(0.9, 0.2, 5.0),
    )
    .expect("named tolerances are the documented controller")
}

fn step() -> StepSize<f64> {
    StepSize::new(Time::from_base(0.1)).expect("positive step")
}

#[test]
fn typed_assessment_matches_the_scalar_kernel_and_the_published_table() {
    let absolute = 1.0e-8_f64;
    let relative = 1.0e-5_f64;
    let safety = 0.9_f64;
    let error = 5.0e-6_f64;
    let scale = 100.0_f64;
    let tolerance = relative.scalar_fmadd(scale, absolute);
    let normalized = error / tolerance;
    let report = typed()
        .assess::<4>(
            step(),
            AdaptiveObservation {
                absolute_error: error,
                reference_scale: scale,
            },
        )
        .expect("finite observation");

    assert_eq!(report.decision(), StepDecision::Accept);
    assert_eq!(report.normalized_error().to_bits(), normalized.to_bits());
    assert!((report.normalized_error() - 0.005).abs() < 5.0e-5);
    let exponent = <f64 as FloatElement>::from_f64(1.0 / 5.0);
    let raw_scale = safety / <f64 as FloatElement>::powf(normalized, exponent);
    assert_eq!(report.scale().to_bits(), raw_scale.to_bits());
    assert_eq!(
        report.suggested_step(),
        step()
            .scaled(raw_scale)
            .expect("scaled step stays positive")
    );
}

#[test]
fn named_scale_limits_keep_the_published_rejection() {
    // Normalized error 2 at order 4: safety 0.9 proposes about 0.7835.
    // Putting that safety into the minimum field would clamp the proposal to 0.9.
    let reference = 1.0_f64;
    let tolerance = 1.0e-5_f64.scalar_fmadd(reference, 1.0e-8);
    let error = tolerance + tolerance;
    let report = typed()
        .assess::<4>(
            step(),
            AdaptiveObservation {
                absolute_error: error,
                reference_scale: reference,
            },
        )
        .expect("finite rejection");
    let normalized = error / tolerance;
    let exponent = <f64 as FloatElement>::from_f64(1.0 / 5.0);
    let proposed = 0.9 / <f64 as FloatElement>::powf(normalized, exponent);

    assert_eq!(report.decision(), StepDecision::Reject);
    assert_eq!(report.normalized_error().to_bits(), normalized.to_bits());
    assert_eq!(report.scale().to_bits(), proposed.to_bits());
    assert!((report.scale() - 0.7835).abs() < 5.0e-5);
    assert!(report.scale() < 0.9);
}

#[test]
#[allow(deprecated)]
fn deprecated_positional_constructor_matches_the_typed_controller() {
    let typed = typed();
    let positional = AdaptiveController::new(1.0e-8, 1.0e-5, 0.9, 0.2, 5.0)
        .expect("the deprecated constructor accepts the same scalars");
    let observation = AdaptiveObservation {
        absolute_error: 5.0e-6,
        reference_scale: 100.0,
    };
    let typed_report = typed
        .assess::<4>(step(), observation)
        .expect("typed observation");
    let positional_report = positional
        .assess::<4>(step(), observation)
        .expect("positional observation");

    assert_eq!(typed_report.decision(), positional_report.decision());
    assert_eq!(
        typed_report.normalized_error().to_bits(),
        positional_report.normalized_error().to_bits()
    );
    assert_eq!(
        typed_report.scale().to_bits(),
        positional_report.scale().to_bits()
    );
    assert_eq!(
        typed_report.suggested_step(),
        positional_report.suggested_step()
    );
}

#[test]
fn dimensionless_ratios_round_trip_through_the_base_unit() {
    for value in [0.0_f64, 1.0e-5, 0.2, 0.9, 5.0] {
        let ratio = Dimensionless::from_base(value);
        assert_eq!(ratio.into_base().to_bits(), value.to_bits());
        assert_eq!(
            Dimensionless::from_base(value).as_base().to_bits(),
            value.to_bits()
        );
    }
}

#[test]
fn residual_tolerance_preserves_the_absolute_bound() {
    let bound = 1.0e-8_f64;
    let tolerance = ResidualTolerance::absolute(bound);
    assert_eq!(tolerance.as_absolute().to_bits(), bound.to_bits());
    assert_eq!(tolerance.into_absolute().to_bits(), bound.to_bits());
}
