use aequitas::systems::si::quantities::Time;
use eunomia::{FloatElement, NumericElement};

use crate::{
    system::ExplicitSystem,
    time::{Instant, StepSize},
};

use super::{
    SliceRole, StepError, StepReport, StepWorkspace,
    error::ensure_dimension,
    tableau::{EmbeddedExplicitTableau, ExplicitTableau},
};

/// Caller-owned output slices for one embedded explicit step.
#[must_use]
pub struct EmbeddedOutputs<'output, T> {
    primary: &'output mut [T],
    error_estimate: &'output mut [T],
}

impl<'output, T> EmbeddedOutputs<'output, T> {
    /// Pair a primary output slice with its local-error estimate slice.
    pub const fn new(primary: &'output mut [T], error_estimate: &'output mut [T]) -> Self {
        Self {
            primary,
            error_estimate,
        }
    }
}

/// Advance `state` by one explicit Runge--Kutta step into `output`.
///
/// `method` is a zero-sized marker used only for type inference. All stage
/// storage comes from `workspace`; the function performs no allocation and
/// dispatches neither the system nor the tableau dynamically.
///
/// # Errors
///
/// Returns [`StepError::DimensionMismatch`] before evaluation when caller
/// slices and workspace disagree, [`StepError::Time`] when a stage or end
/// instant overflows to a non-finite value or the end instant does not advance,
/// or [`StepError::System`] when the system rejects a stage evaluation. An
/// invalid end instant is rejected before stage evaluation or output writes.
///
/// A stage state or output component that leaves the scalar's range, in its
/// value or in a partial sum over the stages, is not an error here: it reaches
/// the system and `output` as a non-finite value. The range of the weighted
/// duration `step * weight` alone never causes that.
pub fn step_into<T, System, Method, const STAGES: usize>(
    system: &System,
    _method: Method,
    start: Instant<T>,
    step: StepSize<T>,
    state: &[T],
    output: &mut [T],
    workspace: &mut StepWorkspace<T, STAGES>,
) -> Result<StepReport<T>, StepError<System::Error>>
where
    T: FloatElement,
    System: ExplicitSystem<T>,
    Method: ExplicitTableau<STAGES>,
{
    let dimension = state.len();
    ensure_dimension(SliceRole::Output, dimension, output.len())?;
    ensure_dimension(SliceRole::Workspace, dimension, workspace.dimension())?;

    let end = start.advance(step).map_err(StepError::Time)?;
    workspace.prepare::<Method>();
    let step_value = *step.as_time().as_base();
    let shift = prefactor_shift(step_value);
    evaluate_stages::<T, System, STAGES>(system, start, step_value, shift, state, workspace)?;
    output.copy_from_slice(state);
    combine::<T, 1, STAGES>(
        &mut [output],
        dimension,
        [step_value],
        [shift],
        &workspace.derivatives,
        &[&workspace.coefficients.b],
    );

    Ok(StepReport::new(start, end, step, STAGES))
}

/// Advance `state` with an embedded explicit Runge--Kutta pair.
///
/// The primary higher-order result is written to `outputs.primary`. The
/// caller-owned `outputs.error_estimate` receives the signed difference
/// directly as `h · Σ (bᵢ − b̂ᵢ) · kᵢ`, without subtracting two rounded
/// states. Its componentwise absolute value is the local error observation for
/// an adaptive controller. Both outputs reuse the same stage derivatives and
/// perform no allocation.
///
/// # Errors
///
/// Returns [`StepError::DimensionMismatch`] before evaluation when the state,
/// output, error-estimate slice, or workspace dimensions disagree,
/// [`StepError::Time`] when a stage or end instant overflows to a non-finite
/// value or the end instant does not advance, or [`StepError::System`] when the
/// system rejects a stage evaluation. An invalid end instant is rejected
/// before stage evaluation or writes to either output. Components outside the
/// scalar's range are non-finite values, as for [`step_into`].
pub fn step_embedded_into<T, System, Method, const STAGES: usize>(
    system: &System,
    _method: Method,
    start: Instant<T>,
    step: StepSize<T>,
    state: &[T],
    outputs: EmbeddedOutputs<'_, T>,
    workspace: &mut StepWorkspace<T, STAGES>,
) -> Result<StepReport<T>, StepError<System::Error>>
where
    T: FloatElement,
    System: ExplicitSystem<T>,
    Method: EmbeddedExplicitTableau<STAGES>,
{
    let EmbeddedOutputs {
        primary: output,
        error_estimate,
    } = outputs;
    let dimension = state.len();
    ensure_dimension(SliceRole::Output, dimension, output.len())?;
    ensure_dimension(SliceRole::ErrorEstimate, dimension, error_estimate.len())?;
    ensure_dimension(SliceRole::Workspace, dimension, workspace.dimension())?;

    let end = start.advance(step).map_err(StepError::Time)?;
    workspace.prepare::<Method>();
    let step_value = *step.as_time().as_base();
    let shift = prefactor_shift(step_value);
    evaluate_stages::<T, System, STAGES>(system, start, step_value, shift, state, workspace)?;
    output.copy_from_slice(state);
    if T::BYTE_WIDTH < 4 {
        combine::<T, 1, STAGES>(
            &mut [output],
            dimension,
            [step_value],
            [0],
            &workspace.derivatives,
            &[&workspace.coefficients.b],
        );
        narrow_defect::<T, Method, STAGES>(error_estimate, step_value, &workspace.derivatives);
    } else {
        workspace.prepare_error_weights::<Method>();
        // The defect weights are below one, so only a tiny step needs scaling.
        let defect_shift = shift.max(0);
        let defect_step = if defect_shift == 0 {
            step_value
        } else {
            step_value.scale_binary(defect_shift)
        };
        error_estimate.fill(<T as NumericElement>::ZERO);
        combine::<T, 2, STAGES>(
            &mut [output, error_estimate],
            dimension,
            [step_value, defect_step],
            [shift, 0],
            &workspace.derivatives,
            &[&workspace.coefficients.b, &workspace.error_weights],
        );
        if defect_shift != 0 {
            for estimate in error_estimate {
                *estimate = estimate.scale_binary(-defect_shift);
            }
        }
    }

    Ok(StepReport::new(start, end, step, STAGES))
}

/// Power of two to move from the slopes to the step before weighting it, so
/// that `step * weight` keeps its precision. Zero for every ordinary step.
///
/// Each nonzero coefficient in the sealed tableaus (including defect weights)
/// has a magnitude between `2^-10` and `2^4`:
///
/// - A tiny binary32 or binary64 step gets a positive shift that keeps even
///   the smallest step's nonzero prefactors normal. The shifted defect step
///   and the sum of absolute defect weights are both less than one, so that
///   lane cannot overflow for finite slopes.
/// - A step within `2^4` of the format's overflow gets [`LARGE_STEP_SHIFT`],
///   under which no prefactor overflows.
fn prefactor_shift<T: FloatElement>(step: T) -> i32 {
    const TINY_BINARY32_STEP: f64 = f64::from_bits((1023 - 112) << 52);
    const TINY_BINARY64_STEP: f64 = f64::from_bits((1023 - 1008) << 52);
    const WEIGHT_BOUND: f64 = 16.0;
    if !(step * T::from_f64(WEIGHT_BOUND)).is_finite() {
        LARGE_STEP_SHIFT
    } else if T::BYTE_WIDTH == 4 {
        if step < T::from_f64(TINY_BINARY32_STEP) {
            36
        } else {
            0
        }
    } else if T::BYTE_WIDTH == 8 && step < T::from_f64(TINY_BINARY64_STEP) {
        64
    } else {
        0
    }
}

/// Exponent of the bound `2^4` on every tableau weight, moved from a large
/// step to its slopes.
const LARGE_STEP_SHIFT: i32 = -4;

/// Use the tableau's binary64 precision for narrow formats. In particular,
/// neither the coefficient nor the partially weighted stage needs to fit in
/// the state format. All narrow Eunomia formats have exponent ranges no
/// wider than binary32; the weighted dot and duration fit in binary64.
fn narrow_defect<T, Method, const STAGES: usize>(output: &mut [T], step: T, derivatives: &[T])
where
    T: FloatElement,
    Method: EmbeddedExplicitTableau<STAGES>,
{
    let weights = core::array::from_fn::<_, STAGES, _>(|i| Method::B[i] - Method::B_EMBEDDED[i]);
    let dimension = output.len();
    let slopes = core::array::from_fn::<_, STAGES, _>(|stage| {
        stage_derivative(derivatives, stage, dimension)
    });
    let h = step.to_f64();
    for (component, result) in output.iter_mut().enumerate() {
        let mut defect = 0.0_f64;
        for (weight, stage) in weights.into_iter().zip(slopes) {
            defect = weight.scalar_fmadd(stage[component].to_f64(), defect);
        }
        *result = T::from_f64(h * defect);
    }
}

fn evaluate_stages<T, System, const STAGES: usize>(
    system: &System,
    start: Instant<T>,
    step_value: T,
    shift: i32,
    state: &[T],
    workspace: &mut StepWorkspace<T, STAGES>,
) -> Result<(), StepError<System::Error>>
where
    T: FloatElement,
    System: ExplicitSystem<T>,
{
    let dimension = state.len();

    let start_value = *start.as_time().as_base();
    let coefficients = &workspace.coefficients;

    for stage in 0..STAGES {
        workspace.stage_state.copy_from_slice(state);

        for previous_stage in 0..stage {
            let derivative = stage_derivative(&workspace.derivatives, previous_stage, dimension);
            accumulate(
                &mut workspace.stage_state,
                derivative,
                step_value,
                coefficients.a[stage][previous_stage],
                shift,
            );
        }

        let stage_value = step_value.scalar_fmadd(coefficients.c[stage], start_value);
        let stage_time = Instant::new(Time::from_base(stage_value)).map_err(StepError::Time)?;
        let offset = stage * dimension;
        system
            .evaluate(
                stage_time,
                &workspace.stage_state,
                &mut workspace.derivatives[offset..offset + dimension],
            )
            .map_err(StepError::System)?;
    }

    Ok(())
}

/// Borrow the contiguous derivative vector for one stage.
///
/// The workspace lays its stage derivatives out as `STAGES` contiguous
/// `dimension`-length vectors, so one stage is a range of that buffer rather
/// than an allocation.
#[inline]
fn stage_derivative<T>(derivatives: &[T], stage: usize, dimension: usize) -> &[T] {
    let offset = stage * dimension;
    &derivatives[offset..offset + dimension]
}

/// Accumulate `N` weighted stage-derivative combinations over one workspace.
///
/// Each initialized output receives `step · Σ_stage weights[n][stage] · k_stage`.
/// The primary starts from the state; the error lane starts from zero.
/// The const-generic loops share stage loads with no dynamic dispatch or
/// per-stage scalar conversion.
fn combine<T, const N: usize, const STAGES: usize>(
    outputs: &mut [&mut [T]; N],
    dimension: usize,
    step_values: [T; N],
    shifts: [i32; N],
    derivatives: &[T],
    weights: &[&[T; STAGES]; N],
) where
    T: FloatElement,
{
    for stage in 0..STAGES {
        let derivative = stage_derivative(derivatives, stage, dimension);
        for (lane, (output, stage_weights)) in outputs.iter_mut().zip(weights).enumerate() {
            accumulate(
                output,
                derivative,
                step_values[lane],
                stage_weights[stage],
                shifts[lane],
            );
        }
    }
}

/// Add `step * weight * slope` to each component with one rounding of the sum.
///
/// `shift` is the step's [`prefactor_shift`]. Moving it between the factors
/// changes both by exact powers of two, so the product is the same real
/// number; only the prefactor is formed inside the normal range.
#[inline]
fn accumulate<T: FloatElement>(output: &mut [T], slopes: &[T], step: T, weight: T, shift: i32) {
    if shift == 0 {
        let factor = step * weight;
        for (result, slope) in output.iter_mut().zip(slopes) {
            *result = factor.scalar_fmadd(*slope, *result);
        }
    } else {
        let direct = step * weight;
        let (factor, slope_shift) = if shift < 0 && direct.is_finite() {
            // Most weights of a large step leave the ordinary product in range.
            (direct, 0)
        } else {
            (step.scale_binary(shift) * weight, -shift)
        };
        // Move the scale between factors before the FMA; scaling the state
        // could overflow, and multiplying the unscaled slope by the weight could
        // too. A slope that overflows here belongs to a product far outside the
        // format, which no finite state can cancel.
        for (result, slope) in output.iter_mut().zip(slopes) {
            *result = factor.scalar_fmadd(slope.scale_binary(slope_shift), *result);
        }
    }
}
