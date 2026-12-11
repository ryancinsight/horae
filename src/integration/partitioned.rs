//! Allocation-free autonomous partitioned time integration.

use core::cmp::Ordering;

use aequitas::systems::si::quantities::Time;
use eunomia::{FloatElement, NumericElement};

use crate::time::{Instant, StepSize};

/// An autonomous partitioned system; each subflow holds the other field fixed.
/// A failed stage may leave partially advanced state: restore before retrying.
pub trait PartitionedSystem<T: FloatElement> {
    /// Integer-time state for the staggered scheme.
    type Primal: ?Sized;
    /// Half-time state for the staggered scheme.
    type Dual: ?Sized;
    /// Consumer error.
    type Error;

    /// Advance the dual field with the primal held fixed.
    /// # Errors
    /// Propagates the consumer's subflow failure.
    fn kick(
        &mut self,
        primal: &Self::Primal,
        dual: &mut Self::Dual,
        h: Time<T>,
    ) -> Result<(), Self::Error>;

    /// Advance the primal field with the dual held fixed.
    /// # Errors
    /// Propagates the consumer's subflow failure.
    fn drift(
        &mut self,
        primal: &mut Self::Primal,
        dual: &Self::Dual,
        h: Time<T>,
    ) -> Result<(), Self::Error>;
}

/// Opt-in contract: the subflows are exact, reversible, autonomous, separable
/// and composable within each partition. Not for driven or dissipative flows.
///
/// ```compile_fail,E0277
/// use horae::integration::partitioned::{PartitionedSystem, yoshida4_step};
/// use horae::time::StepSize;
///
/// fn without_reversibility<S: PartitionedSystem<f64>>(
///     system: &mut S, primal: &mut S::Primal, dual: &mut S::Dual, step: StepSize,
/// ) {
///     let _ = yoshida4_step(system, primal, dual, step);
/// }
/// ```
pub trait ReversiblePartitionedSystem<T: FloatElement>: PartitionedSystem<T> {}

/// One window of a fixed-step kick-drift clock.
///
/// Prescribed dual forcing is sampled at `primal_before`; prescribed primal
/// forcing is sampled at `dual_after`. The field owner decides how to
/// integrate those terms. Horae does not sample sources or split their action.
/// Advance with [`Self::next_window`] to carry the output timestamps into the next
/// window. Re-anchoring from a rounded output would change the stored dual time.
/// A fused affine projection in the scalar's accumulator keeps cancellation
/// before rounding; each timestamp is then converted to the clock's scalar.
/// For reduced formats the discarded residual is checked at clock midpoints
/// between finite values and at the overflow threshold. Unclear residual
/// direction is refused instead of guessing.
///
/// Timestamps cannot be modified independently of the clock.
///
/// ```compile_fail,E0616
/// use aequitas::systems::si::quantities::Time;
/// use horae::{integration::partitioned::StaggeredTimes, time::{Instant, StepSize}};
/// let epoch = Instant::new(Time::from_base(0.0_f64)).unwrap();
/// let step = StepSize::new(Time::from_base(1.0_f64)).unwrap();
/// let mut clock = StaggeredTimes::new(epoch, step).unwrap();
/// clock.dual_after = Instant::new(Time::from_base(0.25_f64)).unwrap();
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaggeredTimes<T = f64> {
    primal_before: Instant<T>,
    dual_before: Instant<T>,
    dual_after: Instant<T>,
    primal_after: Instant<T>,
    epoch: Instant<T>,
    step: StepSize<T>,
    index: usize,
}

impl<T: FloatElement> StaggeredTimes<T> {
    /// Time of the input primal and the center of the kick.
    #[must_use]
    pub const fn primal_before(&self) -> Instant<T> {
        self.primal_before
    }

    /// Time of the input dual.
    #[must_use]
    pub const fn dual_before(&self) -> Instant<T> {
        self.dual_before
    }

    /// Time of the output dual and the center of the drift.
    #[must_use]
    pub const fn dual_after(&self) -> Instant<T> {
        self.dual_after
    }

    /// Time of the output primal.
    #[must_use]
    pub const fn primal_after(&self) -> Instant<T> {
        self.primal_after
    }

    /// Form the times for a fixed step at an integer-time primal instant.
    ///
    /// # Errors
    /// Rejects nonfinite or collapsed stage times, finite-only saturation,
    /// and a half-step that is not exactly representable in the chosen scalar.
    pub fn new(
        primal_before: Instant<T>,
        step: StepSize<T>,
    ) -> Result<Self, CompositionError<core::convert::Infallible>> {
        exact_half(step).ok_or(CompositionError::InvalidSubstep)?;
        let dual_before = project_affine(
            primal_before,
            *step.as_time().as_base(),
            T::Accumulator::from_f64(-0.5),
        )?;
        Self::from_carried(primal_before, step, 0, primal_before, dual_before)
    }

    /// Advance the source clock by one fixed step. The same stored sample
    /// keeps the same timestamp, even when projection onto the absolute clock
    /// rounded its previous timestamp.
    ///
    /// # Errors
    /// Rejects exhausted step indices, nonfinite or collapsed times,
    /// finite-only saturation, and a half-index no longer distinguishable in
    /// the scalar accumulator. An ambiguous reduced-precision residual is
    /// also rejected when it could determine the rounded result.
    pub fn next_window(self) -> Result<Self, CompositionError<core::convert::Infallible>> {
        let index = self
            .index
            .checked_add(1)
            .ok_or(CompositionError::InvalidSubstep)?;
        Self::from_carried(
            self.epoch,
            self.step,
            index,
            self.primal_after,
            self.dual_after,
        )
    }

    fn from_carried(
        epoch: Instant<T>,
        step: StepSize<T>,
        index: usize,
        primal_before: Instant<T>,
        dual_before: Instant<T>,
    ) -> Result<Self, CompositionError<core::convert::Infallible>> {
        let after = index
            .checked_add(1)
            .ok_or(CompositionError::InvalidSubstep)?;
        let duration = *step.as_time().as_base();
        // Project future times from the original epoch, never from a previously
        // rounded timestamp. Observations of one stored sample are carried.
        let dual_after = project_time(epoch, duration, index, true)?;
        let primal_after = project_time(epoch, duration, after, false)?;
        if !(dual_before < primal_before && primal_before < dual_after && dual_after < primal_after)
        {
            return Err(CompositionError::InvalidSubstep);
        }
        Ok(Self {
            primal_before,
            dual_before,
            dual_after,
            primal_after,
            epoch,
            step,
            index,
        })
    }
}

/// Project an integer or half-index on the absolute clock.
fn project_time<T: FloatElement>(
    epoch: Instant<T>,
    duration: T,
    index: usize,
    staggered: bool,
) -> Result<Instant<T>, CompositionError<core::convert::Infallible>> {
    // Reduced-precision field storage need not limit the clock's index
    // arithmetic; Eunomia supplies its associated accumulator. Its fused
    // affine operation combines the negative epoch before rounding elapsed
    // time or testing range. The result is then converted to the clock type.
    let count = T::Accumulator::from_count(index);
    let coefficient = if staggered {
        let half = T::Accumulator::from_f64(0.5);
        let midpoint = count + half;
        // At this precision we cannot form the nominal half-index. Refuse
        // before using an aliased forcing timestamp. In every accepted
        // window the adjacent integer index also fits this accumulator.
        if midpoint - count != half {
            return Err(CompositionError::InvalidSubstep);
        }
        midpoint
    } else {
        count
    };
    project_affine(epoch, duration, coefficient)
}

fn project_affine<T: FloatElement>(
    epoch: Instant<T>,
    duration: T,
    coefficient: T::Accumulator,
) -> Result<Instant<T>, CompositionError<core::convert::Infallible>> {
    let duration = duration.to_accumulator();
    let epoch = epoch.into_time().into_base().to_accumulator();
    let absolute = duration.scalar_fmadd(coefficient, epoch);
    if !absolute.is_finite() {
        return Err(CompositionError::InvalidSubstep);
    }
    let narrowed = narrow_clock_time::<T>(absolute, duration, coefficient, epoch)
        .ok_or(CompositionError::InvalidSubstep)?;
    Instant::new(Time::from_base(narrowed)).map_err(|_| CompositionError::InvalidSubstep)
}

fn narrow_clock_time<T: FloatElement>(
    absolute: T::Accumulator,
    duration: T::Accumulator,
    coefficient: T::Accumulator,
    epoch: T::Accumulator,
) -> Option<T> {
    // Eunomia's reduction identity is +infinity for IEEE types, but
    // the saturation cap for finite-only types. Do not let narrowing a
    // finite-only clock silently manufacture a timestamp at that cap.
    if T::MAX_VALUE.is_finite() {
        let cap = T::MAX_VALUE.to_accumulator();
        if absolute.abs() > cap {
            return None;
        }
        if absolute.abs() == cap {
            let direction = midpoint_direction(absolute, duration, coefficient, epoch)?;
            if (absolute > T::Accumulator::ZERO && direction == Ordering::Greater)
                || (absolute < T::Accumulator::ZERO && direction == Ordering::Less)
            {
                return None;
            }
        }
    }

    let nearest = T::from_accumulator(absolute);
    let chosen = nearest.to_accumulator();
    if absolute == chosen {
        return Some(nearest);
    }
    if !chosen.is_finite() {
        // Eunomia's reduced formats narrow from binary32. Their overflow
        // midpoint is exact there: it is the first accumulator value
        // narrowing to infinity, directly adjacent to a finite result.
        // Native-width accumulators are handled by the identity case above.
        let wide = absolute.to_f32();
        if !wide.is_finite() || T::Accumulator::from_f32(wide) != absolute {
            return Some(nearest);
        }
        let positive = absolute > T::Accumulator::ZERO;
        let (inward, toward_finite) = if positive {
            (wide.next_down(), Ordering::Less)
        } else {
            (wide.next_up(), Ordering::Greater)
        };
        let finite = T::from_accumulator(T::Accumulator::from_f32(inward));
        if !finite.is_finite() {
            return Some(nearest);
        }
        let direction = midpoint_direction(absolute, duration, coefficient, epoch)?;
        return Some(if direction == toward_finite {
            finite
        } else {
            nearest
        });
    }

    // A reflected, exactly representable neighbor means the accumulator
    // landed exactly on a clock midpoint. Only then can its rounding erase
    // the direction of a clock-relevant residual.
    let reflected = absolute + (absolute - chosen);
    let alternative = T::from_accumulator(reflected);
    if reflected == absolute || alternative.to_accumulator() != reflected || !reflected.is_finite()
    {
        return Some(nearest);
    }
    let direction = midpoint_direction(absolute, duration, coefficient, epoch)?;
    Some(
        if (direction == Ordering::Greater && reflected > chosen)
            || (direction == Ordering::Less && reflected < chosen)
        {
            alternative
        } else {
            nearest
        },
    )
}

fn midpoint_direction<A: FloatElement>(
    absolute: A,
    duration: A,
    coefficient: A,
    epoch: A,
) -> Option<Ordering> {
    // TwoSum represents epoch - absolute as (shift, tail) without rounding
    // away the small term. The fused remainder's ordering against -tail
    // determines the exact direction whenever the rounded values differ.
    let negative_midpoint = A::ZERO - absolute;
    let shift = epoch + negative_midpoint;
    if shift.is_finite() {
        let part = shift - epoch;
        let tail = (epoch - (shift - part)) + (negative_midpoint - part);
        let remainder = duration.scalar_fmadd(coefficient, shift);
        let direction = remainder.partial_cmp(&(A::ZERO - tail))?;
        // A zero remainder is exact when tail is zero: the integer or
        // half-step product and both addends are on the accumulator lattice
        // (the constructor already required an exactly representable half).
        if direction != Ordering::Equal || tail == A::ZERO {
            return Some(direction);
        }
    }

    // Try the other association if the comparison itself rounded to a tie
    // or the subtraction overflowed. Neither inconclusive comparison can
    // prove a true tie; refuse the ambiguous window rather than guess.
    let remainder = duration.scalar_fmadd(coefficient, negative_midpoint);
    let direction = remainder.partial_cmp(&(A::ZERO - epoch))?;
    (direction != Ordering::Equal).then_some(direction)
}

/// Advance integer-time primal and preceding half-time dual by one fixed step.
///
/// Both fields must already agree with this step’s staggering. Changing
/// `step` without recentering the dual field changes the physical interval the
/// kick should span; this kernel never silently retimes a staggered field.
/// See [`StaggeredTimes`] for forcing sample times.
/// # Errors
/// Propagates the consumer's stage error.
#[inline]
pub fn staggered_step<T: FloatElement, S: PartitionedSystem<T>>(
    system: &mut S,
    primal: &mut S::Primal,
    dual: &mut S::Dual,
    step: StepSize<T>,
) -> Result<(), S::Error> {
    system.kick(primal, dual, step.into_time())?;
    system.drift(primal, dual, step.into_time())
}

/// Errors from a composition step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompositionError<E> {
    /// A signed substep or stage time is not representable at valid precision.
    InvalidSubstep,
    /// The consumer rejected a stage.
    System(E),
}

fn exact_half<T: FloatElement>(step: StepSize<T>) -> Option<Time<T>> {
    let duration = *step.as_time().as_base();
    let half = duration * T::from_f64(0.5);
    (half > T::ZERO && half + half == duration).then_some(Time::from_base(half))
}

/// Symmetric kick-drift-kick for synchronized fields.
/// # Errors
/// Rejects an unrepresentable half-step or propagates a consumer stage error.
#[inline]
pub fn verlet_step<T: FloatElement, S: ReversiblePartitionedSystem<T>>(
    system: &mut S,
    primal: &mut S::Primal,
    dual: &mut S::Dual,
    step: StepSize<T>,
) -> Result<(), CompositionError<S::Error>> {
    let half = exact_half(step).ok_or(CompositionError::InvalidSubstep)?;
    system
        .kick(primal, dual, half)
        .map_err(CompositionError::System)?;
    system
        .drift(primal, dual, step.into_time())
        .map_err(CompositionError::System)?;
    system
        .kick(primal, dual, half)
        .map_err(CompositionError::System)
}

/// Fourth-order symmetric composition of reversible subflows.
/// Adjacent kicks combine algebraically, avoiding two full-grid sweeps.
/// # Errors
/// Rejects invalid substeps before touching fields or propagates a stage error.
#[inline]
pub fn yoshida4_step<T: FloatElement, S: ReversiblePartitionedSystem<T>>(
    system: &mut S,
    primal: &mut S::Primal,
    dual: &mut S::Dual,
    step: StepSize<T>,
) -> Result<(), CompositionError<S::Error>> {
    Yoshida4Step::new(step)
        .ok_or(CompositionError::InvalidSubstep)?
        .advance(system, primal, dual)
}

/// Validated, reusable fourth-order composition for a fixed step.
///
/// The grid solver can prepare this once and reuse it until its timestep
/// changes, without repeating stage-range checks in the stepping loop.
#[derive(Debug, Clone, Copy)]
pub struct Yoshida4Step<T: FloatElement = f64> {
    stages: [Time<T>; 4],
}

impl<T: FloatElement> Yoshida4Step<T> {
    /// Validate the four distinct signed stage durations.
    ///
    /// Returns `None` if any duration is nonfinite, vanishes, or loses
    /// additional precision from subnormal rounding.
    #[must_use]
    pub fn new(step: StepSize<T>) -> Option<Self> {
        let outer = T::from_f64(1.351_207_191_959_657_8);
        let inner = T::ONE - outer - outer;
        let half = T::from_f64(0.5);
        let duration = *step.as_time().as_base();
        let weights = [outer * half, (outer + inner) * half, outer, inner];
        let stages = weights.map(|weight| duration * weight);
        let shift = -duration.binary_exponent()?;
        let normal_duration = duration.scale_binary(shift);
        // In the normal range, a common power-of-two scaling commutes with
        // rounding. At underflow, this is not guaranteed; refuse an extra
        // narrowing that would distort one partition's clock.
        if stages.into_iter().zip(weights).any(|(substep, weight)| {
            !substep.is_finite()
                || substep == T::ZERO
                || substep.scale_binary(shift) != normal_duration * weight
        }) {
            return None;
        }
        Some(Self {
            stages: stages.map(Time::from_base),
        })
    }

    /// Advance synchronized fields with four kicks and three drifts.
    ///
    /// # Errors
    /// Propagates the first consumer stage error. Earlier stages may already
    /// have changed state, which the caller must restore before retrying.
    #[inline]
    pub fn advance<S: ReversiblePartitionedSystem<T>>(
        &self,
        system: &mut S,
        primal: &mut S::Primal,
        dual: &mut S::Dual,
    ) -> Result<(), CompositionError<S::Error>> {
        let [outer_kick, inner_kick, outer_drift, inner_drift] = self.stages;
        system
            .kick(primal, dual, outer_kick)
            .map_err(CompositionError::System)?;
        system
            .drift(primal, dual, outer_drift)
            .map_err(CompositionError::System)?;
        system
            .kick(primal, dual, inner_kick)
            .map_err(CompositionError::System)?;
        system
            .drift(primal, dual, inner_drift)
            .map_err(CompositionError::System)?;
        system
            .kick(primal, dual, inner_kick)
            .map_err(CompositionError::System)?;
        system
            .drift(primal, dual, outer_drift)
            .map_err(CompositionError::System)?;
        system
            .kick(primal, dual, outer_kick)
            .map_err(CompositionError::System)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{convert::Infallible, f64::consts::TAU};

    fn test_trace() -> tracing::subscriber::DefaultGuard {
        tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_test_writer()
                .with_span_events(tracing_subscriber::fmt::format::FmtSpan::FULL)
                .finish(),
        )
    }

    struct Oscillator;
    impl PartitionedSystem<f64> for Oscillator {
        type Primal = f64;
        type Dual = f64;
        type Error = Infallible;

        fn kick(&mut self, q: &f64, p: &mut f64, h: Time) -> Result<(), Infallible> {
            *p -= *q * *h.as_base();
            Ok(())
        }
        fn drift(&mut self, q: &mut f64, p: &f64, h: Time) -> Result<(), Infallible> {
            *q += *p * *h.as_base();
            Ok(())
        }
    }
    impl ReversiblePartitionedSystem<f64> for Oscillator {}

    fn one_period(n: u32, fourth: bool) -> f64 {
        let h = StepSize::new(Time::from_base(TAU / f64::from(n))).expect("positive step");
        let (mut q, mut p) = (1.0, 0.0);
        for _ in 0..n {
            if fourth {
                yoshida4_step(&mut Oscillator, &mut q, &mut p, h).expect("valid composition");
            } else {
                verlet_step(&mut Oscillator, &mut q, &mut p, h).expect("valid composition");
            }
        }
        (q - 1.0).hypot(p)
    }

    #[test]
    fn analytic_oscillator_convergence() {
        let _trace = test_trace();
        let [coarse, fine] = tracing::info_span!("arrange").in_scope(|| [100, 200]);
        let (second, fourth) = tracing::info_span!("act").in_scope(|| {
            (
                one_period(coarse, false) / one_period(fine, false),
                one_period(coarse, true) / one_period(fine, true),
            )
        });
        let _assert = tracing::info_span!("assert").entered();
        assert!((3.9..4.1).contains(&second), "{second}");
        assert!((15.8..16.2).contains(&fourth), "{fourth}");
    }

    #[test]
    fn long_duration_energy_and_reversal() {
        let _trace = test_trace();
        let arrange = tracing::info_span!("arrange").entered();
        let h = StepSize::new(Time::from_base(0.03)).expect("positive step");
        let (mut q, mut p) = (1.0, 0.0);
        drop(arrange);
        let act = tracing::info_span!("act").entered();
        for _ in 0..1_000_000 {
            yoshida4_step(&mut Oscillator, &mut q, &mut p, h).expect("valid composition");
            assert!((q * q + p * p - 1.0).abs() < 1.0e-7);
        }
        let (q0, p0) = (q, p);
        yoshida4_step(&mut Oscillator, &mut q, &mut p, h).expect("valid composition");
        p = -p;
        yoshida4_step(&mut Oscillator, &mut q, &mut p, h).expect("valid composition");
        drop(act);
        let _assert = tracing::info_span!("assert").entered();
        assert!((q - q0).abs() < 1.0e-14);
        assert!((p + p0).abs() < 1.0e-14);
    }

    #[test]
    fn staggered_uses_one_full_kick_then_drift() {
        let _trace = test_trace();
        let arrange = tracing::info_span!("arrange").entered();
        let h = StepSize::new(Time::from_base(0.5)).expect("positive step");
        let (mut q, mut p) = (2.0, 1.0);
        drop(arrange);
        let act = tracing::info_span!("act").entered();
        staggered_step(&mut Oscillator, &mut q, &mut p, h).expect("infallible");
        drop(act);
        let _assert = tracing::info_span!("assert").entered();
        assert!(p.abs() < f64::EPSILON);
        assert!((q - 2.0).abs() < f64::EPSILON);
    }
}
