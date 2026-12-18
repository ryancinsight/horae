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
    evaluate_stages::<T, System, STAGES>(system, start, step, state, workspace)?;
    output.copy_from_slice(state);
    combine::<T, 1, STAGES>(
        &mut [output],
        dimension,
        *step.as_time().as_base(),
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
/// before stage evaluation or writes to either output.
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
    workspace.prepare_error_weights::<Method>();
    evaluate_stages::<T, System, STAGES>(system, start, step, state, workspace)?;
    output.copy_from_slice(state);
    error_estimate.fill(<T as NumericElement>::ZERO);
    combine::<T, 2, STAGES>(
        &mut [output, error_estimate],
        dimension,
        *step.as_time().as_base(),
        &workspace.derivatives,
        &[&workspace.coefficients.b, &workspace.error_weights],
    );

    Ok(StepReport::new(start, end, step, STAGES))
}

fn evaluate_stages<T, System, const STAGES: usize>(
    system: &System,
    start: Instant<T>,
    step: StepSize<T>,
    state: &[T],
    workspace: &mut StepWorkspace<T, STAGES>,
) -> Result<(), StepError<System::Error>>
where
    T: FloatElement,
    System: ExplicitSystem<T>,
{
    let dimension = state.len();

    let step_value = *step.as_time().as_base();
    let start_value = *start.as_time().as_base();
    let coefficients = &workspace.coefficients;

    for stage in 0..STAGES {
        workspace.stage_state.copy_from_slice(state);

        for previous_stage in 0..stage {
            let factor = step_value * coefficients.a[stage][previous_stage];
            let derivative = stage_derivative(&workspace.derivatives, previous_stage, dimension);
            for (trial, slope) in workspace.stage_state.iter_mut().zip(derivative) {
                *trial = factor.scalar_fmadd(*slope, *trial);
            }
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
    step_value: T,
    derivatives: &[T],
    weights: &[&[T; STAGES]; N],
) where
    T: FloatElement,
{
    for stage in 0..STAGES {
        let derivative = stage_derivative(derivatives, stage, dimension);
        for (output, stage_weights) in outputs.iter_mut().zip(weights) {
            let factor = step_value * stage_weights[stage];
            for (result, slope) in output.iter_mut().zip(derivative) {
                *result = factor.scalar_fmadd(*slope, *result);
            }
        }
    }
}
