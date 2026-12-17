//! Shared constructors for the typed adaptive and implicit seams.
//!
//! Existing numerical contracts keep their original scalar order here. The
//! public call shape is covered in `adaptive_typing` and the crate doctests.

use aequitas::systems::si::quantities::Dimensionless;
use eunomia::FloatElement;
use horae::adaptive::{
    AdaptiveController, AdaptiveError, AdaptiveObservation, AdaptiveTolerances, StepScaleLimits,
};

pub fn build_controller<T: FloatElement>(
    absolute: T,
    relative: T,
    safety: T,
    min: T,
    max: T,
) -> Result<AdaptiveController<T>, AdaptiveError> {
    AdaptiveController::from_tolerances(
        AdaptiveTolerances {
            absolute,
            relative: Dimensionless::from_base(relative),
        },
        StepScaleLimits {
            safety: Dimensionless::from_base(safety),
            min: Dimensionless::from_base(min),
            max: Dimensionless::from_base(max),
        },
    )
}

pub fn observation<T>(absolute_error: T, reference_scale: T) -> AdaptiveObservation<T> {
    AdaptiveObservation {
        absolute_error,
        reference_scale,
    }
}
