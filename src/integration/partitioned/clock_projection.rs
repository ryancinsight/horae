//! Precision-aware affine projections for the staggered forcing clock.

use core::cmp::Ordering;

use aequitas::systems::si::quantities::Time;
use eunomia::{FloatElement, NumericElement};

use crate::time::Instant;

use super::CompositionError;

/// Project an integer or half-index on the absolute clock.
pub(super) fn project_time<T: FloatElement>(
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

pub(super) fn project_affine<T: FloatElement>(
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
