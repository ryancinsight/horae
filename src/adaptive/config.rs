//! Named adaptive-controller inputs.
//!
//! Absolute quantities stay in the caller-owned state's units. Relative
//! tolerances and step-scale limits are dimensionless ratios. The state slice
//! mixes component units, so the absolute fields are not an aequitas
//! `Quantity<T, D>`: that parameter would not be checked against the state.

use aequitas::systems::si::quantities::Dimensionless;

/// Absolute and relative acceptance tolerances.
///
/// Construct this by naming the fields. The absolute tolerance is a state
/// scalar and the relative tolerance is dimensionless, so the two cannot be
/// assigned to each other's fields.
///
/// ```compile_fail,E0308
/// use aequitas::systems::si::quantities::Dimensionless;
/// use horae::adaptive::AdaptiveTolerances;
/// let relative = Dimensionless::from_base(1.0e-8_f64);
/// let _tolerances = AdaptiveTolerances {
///     absolute: relative,
///     relative: Dimensionless::from_base(1.0e-5),
/// };
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptiveTolerances<T> {
    /// Absolute tolerance in the units of the caller-owned state.
    pub absolute: T,
    /// Relative tolerance as a dimensionless ratio.
    pub relative: Dimensionless<T>,
}

/// Safety factor and the multiplicative limits on a suggested step scale.
///
/// All three fields are dimensionless. Naming them keeps a safety factor out
/// of the minimum-scale position.
///
/// ```compile_fail,E0308
/// use aequitas::systems::si::quantities::Dimensionless;
/// use horae::adaptive::StepScaleLimits;
/// let _limits = StepScaleLimits {
///     safety: 0.9_f64,
///     min: Dimensionless::from_base(0.2),
///     max: Dimensionless::from_base(5.0),
/// };
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepScaleLimits<T> {
    /// Multiplier applied before the step scale is clamped. Finite, in `(0, 1]`.
    pub safety: Dimensionless<T>,
    /// Smallest permitted step scale. Finite, in `(0, 1)`.
    pub min: Dimensionless<T>,
    /// Largest permitted step scale. Finite and at least one.
    pub max: Dimensionless<T>,
}

/// Absolute error and reference scale for one adaptive assessment.
///
/// Both values are in the state's units. The field names are the only
/// distinction between them: the state slice has no single dimension that
/// could separate an error from a scale.
///
/// ```compile_fail,E0308
/// use aequitas::systems::si::quantities::Dimensionless;
/// use horae::adaptive::AdaptiveObservation;
/// let ratio = Dimensionless::from_base(5.0e-6_f64);
/// let _observation = AdaptiveObservation {
///     absolute_error: ratio,
///     reference_scale: 100.0,
/// };
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptiveObservation<T> {
    /// Aggregate absolute error in the units of the state.
    pub absolute_error: T,
    /// Reference magnitude of the state, in the same units as [`Self::absolute_error`].
    pub reference_scale: T,
}
