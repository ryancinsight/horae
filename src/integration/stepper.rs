use aequitas::systems::si::quantities::Time;
use eunomia::{FloatElement, NumericElement};

use crate::{
    system::ExplicitSystem,
    time::{Instant, StepSize},
};

use super::{
    SliceRole, StepError, StepReport, StepWorkspace,
    combination::{
        DefectRow, LastPrimaryWeight, Prefactor, PrimaryRow, StageRow, dimension_or,
        with_fixed_dimension,
    },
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
/// slices and workspace disagree, [`StepError::Time`] when the end instant
/// overflows to a non-finite value or does not advance, or
/// [`StepError::System`] when the system rejects a stage evaluation. An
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
    let clock = StepClock { start, end };
    let prefactor = Prefactor::new::<Method, STAGES>(*step.as_time().as_base());
    with_fixed_dimension!(dimension, FIXED => {
        advance::<T, System, Method, STAGES, FIXED>(
            system, clock, prefactor, state, output, workspace,
        )
    })?;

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
/// [`StepError::Time`] when the end instant overflows to a non-finite value or
/// does not advance, or [`StepError::System`] when the system rejects a stage
/// evaluation. Every stage instant lies between the two end points. An invalid
/// end instant is rejected before stage evaluation or writes to either output.
/// Components outside the scalar's range are non-finite values, as for
/// [`step_into`].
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
    let clock = StepClock { start, end };
    let prefactor = Prefactor::new::<Method, STAGES>(*step.as_time().as_base());
    with_fixed_dimension!(dimension, FIXED => {
        advance::<T, System, Method, STAGES, FIXED>(
            system, clock, prefactor, state, output, workspace,
        )
    })?;
    if T::BYTE_WIDTH < 4 {
        narrow_defect::<T, Method, STAGES>(
            error_estimate,
            prefactor.step(),
            &workspace.derivatives,
        );
    } else {
        workspace.prepare_error_weights::<Method>();
        with_fixed_dimension!(dimension, FIXED => {
            prefactor.defect::<DefectRow<Method>, STAGES, FIXED>(
                error_estimate,
                &workspace.derivatives,
                &workspace.error_weights,
            );
        });
    }

    Ok(StepReport::new(start, end, step, STAGES))
}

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

/// The validated end points of a step.
#[derive(Clone, Copy)]
struct StepClock<T> {
    start: Instant<T>,
    end: Instant<T>,
}

impl<T: FloatElement> StepClock<T> {
    /// `start + fraction · step`, rounded once.
    ///
    /// `exact` is the tableau's own fraction, in `[0, 1]`. At zero and one the
    /// sum is `start + 0` and the validated `end`, and needs no fused
    /// operation. In between, the exact sum lies between `start` and
    /// `start + step`, so its rounded value lies between the finite `start` and
    /// `end` and needs no check of its own.
    #[inline]
    fn stage(self, step: T, exact: f64, fraction: T) -> Instant<T> {
        let start = *self.start.as_time().as_base();
        let value = if exact.to_bits() == 1.0_f64.to_bits() {
            return self.end;
        } else if exact == 0.0 {
            start + <T as NumericElement>::ZERO
        } else {
            step.scalar_fmadd(fraction, start)
        };
        Instant::from_finite(Time::from_base(value))
    }
}

/// Whether every stage of `Method` is evaluated within the step.
const fn stages_lie_within_the_step<Method, const STAGES: usize>() -> bool
where
    Method: ExplicitTableau<STAGES>,
{
    let mut stage = 0;
    while stage < STAGES {
        if !(Method::C[stage] >= 0.0 && Method::C[stage] <= 1.0) {
            return false;
        }
        stage += 1;
    }
    true
}

/// Evaluate every stage slope and write the primary result to `output`.
fn advance<T, System, Method, const STAGES: usize, const FIXED: usize>(
    system: &System,
    clock: StepClock<T>,
    prefactor: Prefactor<T>,
    state: &[T],
    output: &mut [T],
    workspace: &mut StepWorkspace<T, STAGES>,
) -> Result<(), StepError<System::Error>>
where
    T: FloatElement,
    System: ExplicitSystem<T>,
    Method: ExplicitTableau<STAGES>,
{
    evaluate_stages::<T, System, Method, STAGES, FIXED>(
        system, clock, prefactor, state, workspace,
    )?;
    write_primary::<T, Method, STAGES, FIXED>(output, state, prefactor, workspace);
    Ok(())
}

/// Evaluate every stage slope into `workspace.derivatives`.
///
/// On success `workspace.stage_state` still holds the state of the last stage.
fn evaluate_stages<T, System, Method, const STAGES: usize, const FIXED: usize>(
    system: &System,
    clock: StepClock<T>,
    prefactor: Prefactor<T>,
    state: &[T],
    workspace: &mut StepWorkspace<T, STAGES>,
) -> Result<(), StepError<System::Error>>
where
    T: FloatElement,
    System: ExplicitSystem<T>,
    Method: ExplicitTableau<STAGES>,
{
    let dimension = dimension_or::<FIXED>(state.len());
    let state = &state[..dimension];
    let stage_state = &mut workspace.stage_state[..dimension];
    let coefficients = &workspace.coefficients;
    const {
        assert!(stages_lie_within_the_step::<Method, STAGES>());
    }

    for stage in 0..STAGES {
        stage_state_into::<T, Method, STAGES, FIXED>(
            stage_state,
            state,
            &workspace.derivatives,
            prefactor,
            &coefficients.a[stage],
            stage,
        );
        let time = clock.stage(prefactor.step(), Method::C[stage], coefficients.c[stage]);
        let offset = stage * dimension;
        system
            .evaluate(
                time,
                stage_state,
                &mut workspace.derivatives[offset..offset + dimension],
            )
            .map_err(StepError::System)?;
    }

    Ok(())
}

/// Write the state of `stage`: a sum of `stage` terms, each count a function
/// of its own so that the terms unroll.
#[inline]
fn stage_state_into<T, Method, const STAGES: usize, const FIXED: usize>(
    output: &mut [T],
    base: &[T],
    derivatives: &[T],
    prefactor: Prefactor<T>,
    weights: &[T; STAGES],
    stage: usize,
) where
    T: FloatElement,
    Method: ExplicitTableau<STAGES>,
{
    macro_rules! by_term_count {
        ($($terms:literal)*) => {
            match stage {
                $($terms => prefactor.combine::<StageRow<Method, STAGES>, $terms, FIXED>(
                    output,
                    base,
                    derivatives,
                    weights.first_chunk().expect("invariant: a row has a weight per stage"),
                ),)*
                _ => unreachable!("invariant: no shipped tableau has more stages"),
            }
        };
    }
    const {
        assert!(STAGES <= 7, "add the term counts of a larger tableau below");
    }
    by_term_count!(0 1 2 3 4 5 6);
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

/// Write the primary result after [`evaluate_stages`].
///
/// When the last stage already sits on the primary weights, its state is the
/// primary sum without the last slope, term by term in the same order, and only
/// that slope is added.
#[inline]
fn write_primary<T, Method, const STAGES: usize, const FIXED: usize>(
    output: &mut [T],
    state: &[T],
    prefactor: Prefactor<T>,
    workspace: &StepWorkspace<T, STAGES>,
) where
    T: FloatElement,
    Method: ExplicitTableau<STAGES>,
{
    let weights = &workspace.coefficients.b;
    if const { last_stage_is_primary::<Method, STAGES>() } {
        let last = STAGES - 1;
        let dimension = dimension_or::<FIXED>(output.len());
        prefactor.combine::<LastPrimaryWeight<Method, STAGES>, 1, FIXED>(
            output,
            &workspace.stage_state,
            stage_derivative(&workspace.derivatives, last, dimension),
            &[weights[last]],
        );
    } else {
        prefactor.combine::<PrimaryRow<Method>, STAGES, FIXED>(
            output,
            state,
            &workspace.derivatives,
            weights,
        );
    }
}

/// Whether the last stage weights the earlier slopes as the primary result
/// does.
const fn last_stage_is_primary<Method, const STAGES: usize>() -> bool
where
    Method: ExplicitTableau<STAGES>,
{
    let mut stage = 0;
    while stage + 1 < STAGES {
        if Method::A[STAGES - 1][stage].to_bits() != Method::B[stage].to_bits() {
            return false;
        }
        stage += 1;
    }
    STAGES > 1
}
