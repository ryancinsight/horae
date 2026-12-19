use aequitas::systems::si::quantities::Dimensionless;
use eunomia::{FloatElement, NumericElement};

use crate::{integration::tableau::EmbeddedExplicitTableau, time::StepSize};

use super::{
    AdaptiveError, AdaptiveObservation, AdaptiveParameter, AdaptiveReport, AdaptiveTolerances,
    StepDecision, StepScaleLimits,
};

/// The order guard precedes the addition so unsupported orders cannot overflow.
const fn exponent_reciprocal(order: usize) -> Option<f64> {
    if order > 0 && order < u32::MAX as usize {
        Some(1.0 / exact_float_from_bits(order + 1))
    } else {
        None
    }
}

/// Convert a non-negative integer below `2^53` to a float exactly.
///
/// The value is rebuilt from its binary digits so the crate keeps its
/// no-`as`-cast property under the pedantic lint floor. Every supported order
/// plus one is far below the `2^53` exactness bound.
const fn exact_float_from_bits(value: usize) -> f64 {
    let mut result = 0.0_f64;
    let mut scale = 1.0_f64;
    let mut remaining = value;
    while remaining > 0 {
        if remaining & 1 == 1 {
            result += scale;
        }
        remaining >>= 1;
        scale *= 2.0;
    }
    result
}

/// Mixed absolute-relative adaptive step controller.
///
/// The caller supplies an aggregate absolute error and reference-state scale;
/// Horae applies `error / (absolute + relative * scale)`. It does not own an
/// embedded estimator or a state norm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptiveController<T> {
    absolute_tolerance: T,
    relative_tolerance: Dimensionless<T>,
    safety_factor: Dimensionless<T>,
    minimum_scale: Dimensionless<T>,
    maximum_scale: Dimensionless<T>,
}

impl<T> AdaptiveController<T>
where
    T: FloatElement,
{
    /// Validate named tolerances and scale limits.
    ///
    /// Absolute tolerance, safety, and both scale limits must be finite and
    /// positive. Relative tolerance may be zero. Safety may equal one. The minimum
    /// scale must be below one and the maximum at least one. A minimum
    /// above safety deliberately limits the shrinkage per retry.
    ///
    /// # Errors
    ///
    /// Returns [`AdaptiveError::InvalidParameter`] naming the first invalid
    /// input.
    ///
    /// # Examples
    ///
    /// ```
    /// use aequitas::systems::si::quantities::{Dimensionless, Time};
    /// use horae::adaptive::{
    ///     AdaptiveController, AdaptiveObservation, AdaptiveTolerances, StepDecision, StepScaleLimits,
    /// };
    /// use horae::time::StepSize;
    ///
    /// let controller = AdaptiveController::from_tolerances(
    ///     AdaptiveTolerances {
    ///         absolute: 1.0e-8,
    ///         relative: Dimensionless::from_base(1.0e-5),
    ///     },
    ///     StepScaleLimits {
    ///         safety: Dimensionless::from_base(0.9),
    ///         min: Dimensionless::from_base(0.2),
    ///         max: Dimensionless::from_base(5.0),
    ///     },
    /// )?;
    /// let step = StepSize::new(Time::from_base(0.1))?;
    /// let report = controller.assess::<4>(
    ///     step,
    ///     AdaptiveObservation {
    ///         absolute_error: 5.0e-6,
    ///         reference_scale: 100.0,
    ///     },
    /// )?;
    /// assert_eq!(report.decision(), StepDecision::Accept);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn from_tolerances(
        tolerances: AdaptiveTolerances<T>,
        limits: StepScaleLimits<T>,
    ) -> Result<Self, AdaptiveError> {
        Self::validated(
            tolerances.absolute,
            tolerances.relative.into_base(),
            limits.safety.into_base(),
            limits.min.into_base(),
            limits.max.into_base(),
        )
    }

    /// Validate controller tolerances and scaling limits.
    ///
    /// Prefer [`Self::from_tolerances`]. This positional constructor remains
    /// for one release so existing callers keep compiling. Its five scalars
    /// are still easy to swap.
    ///
    /// # Errors
    ///
    /// Returns [`AdaptiveError::InvalidParameter`] naming the first invalid
    /// input.
    #[deprecated(
        since = "0.8.0",
        note = "positional tolerances can be swapped; use `from_tolerances` with `AdaptiveTolerances` and `StepScaleLimits`"
    )]
    pub fn new(
        absolute_tolerance: T,
        relative_tolerance: T,
        safety_factor: T,
        minimum_scale: T,
        maximum_scale: T,
    ) -> Result<Self, AdaptiveError> {
        Self::validated(
            absolute_tolerance,
            relative_tolerance,
            safety_factor,
            minimum_scale,
            maximum_scale,
        )
    }

    fn validated(
        absolute_tolerance: T,
        relative_tolerance: T,
        safety_factor: T,
        minimum_scale: T,
        maximum_scale: T,
    ) -> Result<Self, AdaptiveError> {
        let zero = <T as NumericElement>::ZERO;
        let one = <T as NumericElement>::ONE;
        require(
            absolute_tolerance.is_finite() && absolute_tolerance > zero,
            AdaptiveParameter::AbsoluteTolerance,
        )?;
        require(
            relative_tolerance.is_finite() && relative_tolerance >= zero,
            AdaptiveParameter::RelativeTolerance,
        )?;
        require(
            safety_factor.is_finite() && safety_factor > zero && safety_factor <= one,
            AdaptiveParameter::SafetyFactor,
        )?;
        require(
            minimum_scale.is_finite() && minimum_scale > zero && minimum_scale < one,
            AdaptiveParameter::MinimumScale,
        )?;
        require(
            maximum_scale.is_finite() && maximum_scale >= one,
            AdaptiveParameter::MaximumScale,
        )?;
        Ok(Self {
            absolute_tolerance,
            relative_tolerance: Dimensionless::from_base(relative_tolerance),
            safety_factor: Dimensionless::from_base(safety_factor),
            minimum_scale: Dimensionless::from_base(minimum_scale),
            maximum_scale: Dimensionless::from_base(maximum_scale),
        })
    }

    /// Assess a trial step with an error estimate of order `ORDER`.
    ///
    /// Use `ORDER = q` when the supplied local error scales as `O(h^(q+1))`.
    /// This is not necessarily the order of the accepted state. For embedded
    /// estimates prefer [`Self::assess_embedded`] to select the lower order.
    ///
    /// The suggested factor is `safety / normalized_error^(1/(ORDER + 1))`,
    /// clamped to the configured scale interval. A zero error selects the
    /// maximum scale directly. Every successful rejection supplies a strictly
    /// smaller positive finite step. Discard trial state and retry from the
    /// same instant. Propagate errors without retrying the unchanged trial.
    ///
    /// # Errors
    ///
    /// Returns [`AdaptiveError::NonFiniteObservation`] for NaN or infinite
    /// observations, [`AdaptiveError::NonFiniteTolerance`] when their mixed
    /// scale overflows, [`AdaptiveError::InvalidOrder`] for an unsupported
    /// order, or [`AdaptiveError::SuggestedStep`] when scaling cannot produce
    /// a valid positive finite step. Returns [`AdaptiveError::NoRetryProgress`]
    /// if rounding leaves a rejected step unchanged or larger.
    ///
    /// # Examples
    ///
    /// Positional error and scale arguments no longer type-check:
    ///
    /// ```compile_fail,E0061
    /// use aequitas::systems::si::quantities::{Dimensionless, Time};
    /// use horae::adaptive::{AdaptiveController, AdaptiveTolerances, StepScaleLimits};
    /// use horae::time::StepSize;
    ///
    /// let controller = AdaptiveController::from_tolerances(
    ///     AdaptiveTolerances {
    ///         absolute: 1.0e-8,
    ///         relative: Dimensionless::from_base(1.0e-5),
    ///     },
    ///     StepScaleLimits {
    ///         safety: Dimensionless::from_base(0.9),
    ///         min: Dimensionless::from_base(0.2),
    ///         max: Dimensionless::from_base(5.0),
    ///     },
    /// )
    /// .expect("valid tolerances");
    /// let step = StepSize::new(Time::from_base(0.1)).expect("positive step");
    /// let _report = controller.assess::<4>(step, 5.0e-6, 100.0);
    /// ```
    pub fn assess<const ORDER: usize>(
        &self,
        step: StepSize<T>,
        observation: AdaptiveObservation<T>,
    ) -> Result<AdaptiveReport<T>, AdaptiveError> {
        self.assess_with_exponent(step, observation, exponent_reciprocal(ORDER))
    }

    /// Assess the error from an embedded Runge–Kutta pair using its lower order.
    ///
    /// The caller supplies a norm of the signed defect from
    /// [`crate::integration::step_embedded_into`] and a reference-state scale.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::assess`].
    #[inline]
    pub fn assess_embedded<const STAGES: usize, M: EmbeddedExplicitTableau<STAGES>>(
        &self,
        _method: M,
        step: StepSize<T>,
        observation: AdaptiveObservation<T>,
    ) -> Result<AdaptiveReport<T>, AdaptiveError> {
        self.assess_with_exponent(step, observation, exponent_reciprocal(M::EMBEDDED_ORDER))
    }

    #[inline]
    fn assess_with_exponent(
        &self,
        step: StepSize<T>,
        observation: AdaptiveObservation<T>,
        exponent_reciprocal: Option<f64>,
    ) -> Result<AdaptiveReport<T>, AdaptiveError> {
        let AdaptiveObservation {
            absolute_error,
            reference_scale,
        } = observation;
        if !absolute_error.is_finite() || !reference_scale.is_finite() {
            return Err(AdaptiveError::NonFiniteObservation);
        }
        let Some(exponent_reciprocal) = exponent_reciprocal else {
            return Err(AdaptiveError::InvalidOrder);
        };

        // Ratios are unwrapped once. The arithmetic below is the scalar kernel.
        let relative_tolerance = self.relative_tolerance.into_base();
        let safety_factor = self.safety_factor.into_base();
        let minimum_scale = self.minimum_scale.into_base();
        let maximum_scale = self.maximum_scale.into_base();
        let error = absolute_error.abs();
        let scale_reference = reference_scale.abs();
        let tolerance = relative_tolerance.scalar_fmadd(scale_reference, self.absolute_tolerance);
        if !tolerance.is_finite() {
            return Err(AdaptiveError::NonFiniteTolerance);
        }
        let normalized_error = error / tolerance;
        let one = <T as NumericElement>::ONE;
        let decision = if normalized_error <= one {
            StepDecision::Accept
        } else {
            StepDecision::Reject
        };
        let scale = if normalized_error == <T as NumericElement>::ZERO {
            maximum_scale
        } else {
            let raw_scale = safety_factor / normalized_error.powf(T::from_f64(exponent_reciprocal));
            raw_scale
                .max_scalar(minimum_scale)
                .min_scalar(maximum_scale)
        };
        let suggested_step = step.scaled(scale).map_err(AdaptiveError::SuggestedStep)?;
        // Either powf or the final typed multiplication can round away shrinkage.
        if decision == StepDecision::Reject && suggested_step >= step {
            return Err(AdaptiveError::NoRetryProgress);
        }
        Ok(AdaptiveReport::new(
            decision,
            normalized_error,
            scale,
            suggested_step,
        ))
    }
}

fn require(condition: bool, parameter: AdaptiveParameter) -> Result<(), AdaptiveError> {
    if condition {
        Ok(())
    } else {
        Err(AdaptiveError::InvalidParameter(parameter))
    }
}
