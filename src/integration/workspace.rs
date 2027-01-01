use mnemosyne::RegionSlice;

use eunomia::{FloatElement, NumericElement};

use super::{
    WorkspaceError,
    tableau::{EmbeddedExplicitTableau, ExplicitTableau},
};

/// Tableau coefficients converted once to the working scalar `T`.
///
/// The stepper's inner loops read already-converted scalars instead of
/// re-running `T::from_f64` on the same compile-time `f64` metadata for every
/// step. `a` and `c` drive stage evaluation; `b` is the primary output weight.
pub(crate) struct TableauCoefficients<T, const STAGES: usize> {
    pub(crate) a: [[T; STAGES]; STAGES],
    pub(crate) b: [T; STAGES],
    pub(crate) c: [T; STAGES],
}

impl<T, const STAGES: usize> TableauCoefficients<T, STAGES>
where
    T: FloatElement,
{
    /// Convert every coefficient of `Method` to `T`.
    pub(crate) fn convert<Method>() -> Self
    where
        Method: ExplicitTableau<STAGES>,
    {
        let mut a = [[<T as NumericElement>::ZERO; STAGES]; STAGES];
        for (row, coefficients) in a.iter_mut().enumerate() {
            for (entry, coefficient) in coefficients.iter_mut().zip(Method::A[row]) {
                *entry = T::from_f64(coefficient);
            }
        }
        Self {
            a,
            b: Method::B.map(T::from_f64),
            c: Method::C.map(T::from_f64),
        }
    }
}

/// Reusable storage for a const-generic explicit tableau.
///
/// Construction allocates two contiguous buffers. Repeated
/// [`step_into`](super::step_into) calls neither allocate nor resize them, and
/// the tableau coefficients are converted once into the workspace rather than
/// on every step.
pub struct StepWorkspace<T, const STAGES: usize> {
    pub(crate) derivatives: RegionSlice<T>,
    pub(crate) stage_state: RegionSlice<T>,
    pub(crate) coefficients: TableauCoefficients<T, STAGES>,
    pub(crate) error_weights: [T; STAGES],
    coefficients_ready: bool,
    error_weights_ready: bool,
    dimension: usize,
}

impl<T, const STAGES: usize> StepWorkspace<T, STAGES>
where
    T: FloatElement,
{
    /// Allocate storage for `dimension` state variables.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::ZeroDimension`] or
    /// [`WorkspaceError::ZeroStages`] for empty structural dimensions, and
    /// [`WorkspaceError::CapacityOverflow`] when the flattened stage capacity
    /// or its byte layout is unrepresentable.
    pub fn new(dimension: usize) -> Result<Self, WorkspaceError> {
        if dimension == 0 {
            return Err(WorkspaceError::ZeroDimension);
        }
        if STAGES == 0 {
            return Err(WorkspaceError::ZeroStages);
        }
        let stage_capacity = dimension
            .checked_mul(STAGES)
            .ok_or(WorkspaceError::CapacityOverflow)?;
        core::alloc::Layout::array::<T>(stage_capacity)
            .map_err(|_| WorkspaceError::CapacityOverflow)?;
        Ok(Self {
            derivatives: RegionSlice::from_fn(stage_capacity, |_| <T as NumericElement>::ZERO),
            stage_state: RegionSlice::from_fn(dimension, |_| <T as NumericElement>::ZERO),
            coefficients: TableauCoefficients {
                a: [[<T as NumericElement>::ZERO; STAGES]; STAGES],
                b: [<T as NumericElement>::ZERO; STAGES],
                c: [<T as NumericElement>::ZERO; STAGES],
            },
            error_weights: [<T as NumericElement>::ZERO; STAGES],
            coefficients_ready: false,
            error_weights_ready: false,
            dimension,
        })
    }

    /// State dimension accepted by this workspace.
    #[inline]
    #[must_use]
    pub const fn dimension(&self) -> usize {
        self.dimension
    }

    /// Compile-time number of stage derivative vectors.
    #[inline]
    #[must_use]
    pub const fn stages(&self) -> usize {
        STAGES
    }

    /// Convert `Method`'s tableau coefficients into this workspace once.
    ///
    /// `ExplicitTableau` is sealed and Horae ships exactly one tableau per
    /// stage count, so the converted coefficients are valid for every call a
    /// workspace of this `STAGES` serves; conversion happens on first use and
    /// never again.
    pub(crate) fn prepare<Method>(&mut self)
    where
        Method: ExplicitTableau<STAGES>,
    {
        if !self.coefficients_ready {
            self.coefficients = TableauCoefficients::convert::<Method>();
            self.coefficients_ready = true;
        }
    }

    /// Convert `Method`'s signed primary-minus-embedded weights once.
    ///
    /// See [`Self::prepare`] for why one conversion per workspace is sound.
    pub(crate) fn prepare_error_weights<Method>(&mut self)
    where
        Method: EmbeddedExplicitTableau<STAGES>,
    {
        if !self.error_weights_ready {
            // Subtract in the tableau's precision, before converting to T.
            self.error_weights =
                core::array::from_fn(|i| T::from_f64(Method::B[i] - Method::B_EMBEDDED[i]));
            self.error_weights_ready = true;
        }
    }
}
