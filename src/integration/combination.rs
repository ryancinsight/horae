//! Weighted sums of stage slopes: the arithmetic of every explicit stage,
//! output and error estimate.
//!
//! Each component of a sum takes one fused multiply-add per term, in stage
//! order, so its value does not depend on how components are grouped. A target
//! without a fused instruction calls a library routine for each of them, which
//! makes their number and everything around them the cost of a step.

use core::marker::PhantomData;

use eunomia::{FloatElement, NumericElement};

use super::tableau::{EmbeddedExplicitTableau, ExplicitTableau};

/// Components that are summed side by side. Their partial sums stay in
/// registers over all terms, and the compiler can map them to vector lanes.
const BLOCK: usize = 8;

/// The run-time `dimension`, or the constant `FIXED` where it is not zero.
///
/// [`with_fixed_dimension`] selects a nonzero `FIXED` only when both agree.
#[inline]
pub(super) const fn dimension_or<const FIXED: usize>(dimension: usize) -> usize {
    if FIXED == 0 { dimension } else { FIXED }
}

/// Evaluate `$body` with `$fixed` a constant: the dimension itself for the
/// smallest systems, whose loops then unroll completely, and zero otherwise.
macro_rules! with_fixed_dimension {
    ($dimension:expr, $fixed:ident => $body:expr) => {
        match $dimension {
            1 => {
                const $fixed: usize = 1;
                $body
            }
            2 => {
                const $fixed: usize = 2;
                $body
            }
            3 => {
                const $fixed: usize = 3;
                $body
            }
            _ => {
                const $fixed: usize = 0;
                $body
            }
        }
    };
}
pub(super) use with_fixed_dimension;

/// The weights of one sum as the tableau states them.
///
/// Sums run on the weights converted to the scalar. This constant tells the
/// compiler which of them are zero.
pub(super) trait WeightRow<const TERMS: usize> {
    const WEIGHTS: [f64; TERMS];
}

/// Row `TERMS` of the stage matrix, which weights the `TERMS` earlier slopes.
pub(super) struct StageRow<Method, const STAGES: usize>(PhantomData<Method>);

impl<Method, const STAGES: usize, const TERMS: usize> WeightRow<TERMS> for StageRow<Method, STAGES>
where
    Method: ExplicitTableau<STAGES>,
{
    const WEIGHTS: [f64; TERMS] = {
        let mut weights = [0.0; TERMS];
        let mut term = 0;
        // Rows past the last stage are instantiated but never summed.
        while term < TERMS && TERMS < STAGES {
            weights[term] = Method::A[TERMS][term];
            term += 1;
        }
        weights
    };
}

/// The primary output weights.
pub(super) struct PrimaryRow<Method>(PhantomData<Method>);

impl<Method, const STAGES: usize> WeightRow<STAGES> for PrimaryRow<Method>
where
    Method: ExplicitTableau<STAGES>,
{
    const WEIGHTS: [f64; STAGES] = Method::B;
}

/// The primary weight of the last slope alone.
pub(super) struct LastPrimaryWeight<Method, const STAGES: usize>(PhantomData<Method>);

impl<Method, const STAGES: usize> WeightRow<1> for LastPrimaryWeight<Method, STAGES>
where
    Method: ExplicitTableau<STAGES>,
{
    const WEIGHTS: [f64; 1] = [Method::B[STAGES - 1]];
}

/// The primary weights minus the embedded ones.
pub(super) struct DefectRow<Method>(PhantomData<Method>);

impl<Method, const STAGES: usize> WeightRow<STAGES> for DefectRow<Method>
where
    Method: EmbeddedExplicitTableau<STAGES>,
{
    const WEIGHTS: [f64; STAGES] = {
        let mut weights = [0.0; STAGES];
        let mut stage = 0;
        while stage < STAGES {
            weights[stage] = Method::B[stage] - Method::B_EMBEDDED[stage];
            stage += 1;
        }
        weights
    };
}

/// The step duration as the common factor of every weighted slope.
#[derive(Clone, Copy)]
pub(super) struct Prefactor<T> {
    step: T,
    shift: i32,
}

impl<T: FloatElement> Prefactor<T> {
    #[inline]
    pub(super) fn new<Method, const STAGES: usize>(step: T) -> Self
    where
        Method: ExplicitTableau<STAGES>,
    {
        Self {
            step,
            shift: prefactor_shift(step, const { has_weight_above_one::<Method, STAGES>() }),
        }
    }

    /// The step duration.
    #[inline]
    pub(super) const fn step(self) -> T {
        self.step
    }

    /// Write `base + step · Σ weights[term] · slopes[term]` to `output`.
    ///
    /// `slopes` holds one vector of the output's length after the other.
    #[inline]
    pub(super) fn combine<Row, const TERMS: usize, const FIXED: usize>(
        self,
        output: &mut [T],
        base: &[T],
        slopes: &[T],
        weights: &[T; TERMS],
    ) where
        Row: WeightRow<TERMS>,
    {
        if self.shift == 0 {
            let factors = weights.map(|weight| self.step * weight);
            sum_terms::<T, Row, TERMS, FIXED>(output, Some(base), slopes, &factors);
        } else {
            self.combine_rebalanced(output, base, slopes, weights);
        }
    }

    /// Write `step · Σ weights[term] · slopes[term]` to `output` for weights
    /// whose absolute values sum to less than one.
    #[inline]
    pub(super) fn defect<Row, const TERMS: usize, const FIXED: usize>(
        self,
        output: &mut [T],
        slopes: &[T],
        weights: &[T; TERMS],
    ) where
        Row: WeightRow<TERMS>,
    {
        // The weights cannot carry the prefactor out of range, so only a tiny
        // step needs scaling.
        if self.shift <= 0 {
            let factors = weights.map(|weight| self.step * weight);
            sum_terms::<T, Row, TERMS, FIXED>(output, None, slopes, &factors);
        } else {
            self.defect_rebalanced::<Row, TERMS>(output, slopes, weights);
        }
    }

    /// [`Self::combine`] for a step near either end of the scalar's range.
    ///
    /// Moving the scale between the factors changes both by exact powers of
    /// two, so the product is the same real number; only the prefactor is
    /// formed inside the normal range. The move comes before the fused
    /// addition: scaling the state could overflow, and multiplying the
    /// unscaled slope by the weight could too.
    #[cold]
    #[inline(never)]
    fn combine_rebalanced(self, output: &mut [T], base: &[T], slopes: &[T], weights: &[T]) {
        output.copy_from_slice(base);
        for (weight, slope) in weights.iter().zip(slopes.chunks_exact(base.len())) {
            let direct = self.step * *weight;
            let (factor, slope_shift) = if self.shift < 0 && direct.is_finite() {
                // Most weights of a large step leave the ordinary product in
                // range.
                (direct, 0)
            } else {
                // A slope that overflows here belongs to a product far outside
                // the format, which no finite state can cancel.
                (self.step.scale_binary(self.shift) * *weight, -self.shift)
            };
            for (result, slope) in output.iter_mut().zip(slope) {
                *result = factor.scalar_fmadd(slope.scale_binary(slope_shift), *result);
            }
        }
    }

    /// [`Self::defect`] of a tiny step, summed at the shifted scale.
    #[cold]
    #[inline(never)]
    fn defect_rebalanced<Row, const TERMS: usize>(
        self,
        output: &mut [T],
        slopes: &[T],
        weights: &[T; TERMS],
    ) where
        Row: WeightRow<TERMS>,
    {
        let step = self.step.scale_binary(self.shift);
        let factors = weights.map(|weight| step * weight);
        sum_terms::<T, Row, TERMS, 0>(output, None, slopes, &factors);
        for estimate in output {
            *estimate = estimate.scale_binary(-self.shift);
        }
    }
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
///   under which no prefactor overflows. `can_overflow` is false for a tableau
///   without a weight above one, whose prefactors never exceed the step.
fn prefactor_shift<T: FloatElement>(step: T, can_overflow: bool) -> i32 {
    const TINY_BINARY32_STEP: f64 = f64::from_bits((1023 - 112) << 52);
    const TINY_BINARY64_STEP: f64 = f64::from_bits((1023 - 1008) << 52);
    const WEIGHT_BOUND: f64 = 16.0;
    if can_overflow && !(step * T::from_f64(WEIGHT_BOUND)).is_finite() {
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

/// Whether a weighted duration of `Method` can exceed the duration itself.
const fn has_weight_above_one<Method, const STAGES: usize>() -> bool
where
    Method: ExplicitTableau<STAGES>,
{
    let mut row = 0;
    while row < STAGES {
        let mut column = 0;
        while column < STAGES {
            if Method::A[row][column].abs() > 1.0 {
                return true;
            }
            column += 1;
        }
        if Method::B[row].abs() > 1.0 {
            return true;
        }
        row += 1;
    }
    false
}

/// Exponent of the bound `2^4` on every tableau weight, moved from a large
/// step to its slopes.
const LARGE_STEP_SHIFT: i32 = -4;

/// Write `base + Σ factors[term] · slopes[term]` to `output`; no base is zero.
#[inline]
fn sum_terms<T, Row, const TERMS: usize, const FIXED: usize>(
    output: &mut [T],
    base: Option<&[T]>,
    slopes: &[T],
    factors: &[T; TERMS],
) where
    T: FloatElement,
    Row: WeightRow<TERMS>,
{
    // Every length is checked here once, against the same `dimension`, which
    // lets the compiler drop the checks inside the blocks.
    let dimension = dimension_or::<FIXED>(output.len());
    let output = &mut output[..dimension];
    let base = base.map(|base| &base[..dimension]);
    let mut rest = slopes;
    let terms: [&[T]; TERMS] = core::array::from_fn(|_| {
        let (term, next) = rest.split_at(dimension);
        rest = next;
        term
    });

    if T::BYTE_WIDTH < 4 {
        // These formats widen every operand in software. Term by term, each
        // factor is widened once.
        match base {
            Some(base) => output.copy_from_slice(base),
            None => output.fill(<T as NumericElement>::ZERO),
        }
        for (factor, term) in factors.iter().zip(terms) {
            for (sum, slope) in output.iter_mut().zip(term) {
                *sum = factor.scalar_fmadd(*slope, *sum);
            }
        }
        return;
    }
    if TERMS == 1 {
        // A single term has no partial sums to hold.
        for start in 0..dimension {
            sum_block::<T, Row, TERMS, 1>(output, base, &terms, factors, start);
        }
        return;
    }
    let mut start = 0;
    while dimension - start >= BLOCK {
        sum_block::<T, Row, TERMS, BLOCK>(output, base, &terms, factors, start);
        start += BLOCK;
    }
    // Straight-line code spares short systems the set-up of a vectorized
    // remainder loop. A pair goes one component at a time: loading two slopes
    // at once right after the system stored them one by one stalls.
    if dimension & 4 != 0 {
        sum_block::<T, Row, TERMS, 4>(output, base, &terms, factors, start);
        start += 4;
    }
    if dimension & 2 != 0 {
        sum_block::<T, Row, TERMS, 1>(output, base, &terms, factors, start);
        sum_block::<T, Row, TERMS, 1>(output, base, &terms, factors, start + 1);
        start += 2;
    }
    if dimension & 1 != 0 {
        sum_block::<T, Row, TERMS, 1>(output, base, &terms, factors, start);
    }
}

/// [`sum_terms`] for the `WIDTH` components from `start`.
#[inline]
fn sum_block<T, Row, const TERMS: usize, const WIDTH: usize>(
    output: &mut [T],
    base: Option<&[T]>,
    terms: &[&[T]; TERMS],
    factors: &[T; TERMS],
    start: usize,
) where
    T: FloatElement,
    Row: WeightRow<TERMS>,
{
    let end = start + WIDTH;
    let mut sums = [<T as NumericElement>::ZERO; WIDTH];
    if let Some(base) = base {
        sums.copy_from_slice(&base[start..end]);
    }
    // Counted loops, since every iterator adapter is a call in an unoptimized
    // build.
    let weights = const { &Row::WEIGHTS };
    let mut term = 0;
    while term < TERMS {
        let factor = factors[term];
        let slopes = &terms[term][start..end];
        // Where the fused operation is one instruction, this would only add one.
        let zero =
            weights[term] == 0.0 && !cfg!(any(target_feature = "fma", target_arch = "aarch64"));
        let mut lane = 0;
        while lane < WIDTH {
            let (slope, sum) = (slopes[lane], sums[lane]);
            sums[lane] = if zero {
                // The product is a signed zero or NaN and never rounds, so
                // this equals the fused operation without calling it.
                sum + factor * slope
            } else {
                factor.scalar_fmadd(slope, sum)
            };
            lane += 1;
        }
        term += 1;
    }
    output[start..end].copy_from_slice(&sums);
}
