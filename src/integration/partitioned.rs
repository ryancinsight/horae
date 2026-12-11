//! Allocation-free autonomous partitioned time integration.

use aequitas::systems::si::quantities::Time;
use eunomia::FloatElement;

use crate::time::StepSize;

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
pub trait ReversiblePartitionedSystem<T: FloatElement>: PartitionedSystem<T> {}

/// Advance integer-time primal and preceding half-time dual by one step.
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
    /// A signed substep is nonfinite or underflows to zero.
    InvalidSubstep,
    /// The consumer rejected a stage.
    System(E),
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
    let substep = *step.as_time().as_base() * T::from_f64(0.5);
    if !substep.is_finite() || substep == T::from_f64(0.0) {
        return Err(CompositionError::InvalidSubstep);
    }
    let half = Time::from_base(substep);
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
    let w1 = T::from_f64(1.351_207_191_959_657_8);
    let w0 = T::from_f64(1.0) - w1 - w1;
    let half = T::from_f64(0.5);
    let duration = *step.as_time().as_base();
    let [k1, k2, d1, d2] = [
        duration * (w1 * half),
        duration * ((w1 + w0) * half),
        duration * w1,
        duration * w0,
    ];
    if [k1, k2, d1, d2]
        .iter()
        .any(|substep| !substep.is_finite() || *substep == T::from_f64(0.0))
    {
        return Err(CompositionError::InvalidSubstep);
    }
    system
        .kick(primal, dual, Time::from_base(k1))
        .map_err(CompositionError::System)?;
    system
        .drift(primal, dual, Time::from_base(d1))
        .map_err(CompositionError::System)?;
    system
        .kick(primal, dual, Time::from_base(k2))
        .map_err(CompositionError::System)?;
    system
        .drift(primal, dual, Time::from_base(d2))
        .map_err(CompositionError::System)?;
    system
        .kick(primal, dual, Time::from_base(k2))
        .map_err(CompositionError::System)?;
    system
        .drift(primal, dual, Time::from_base(d1))
        .map_err(CompositionError::System)?;
    system
        .kick(primal, dual, Time::from_base(k1))
        .map_err(CompositionError::System)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{convert::Infallible, f64::consts::TAU};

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
        let second = one_period(100, false) / one_period(200, false);
        let fourth = one_period(100, true) / one_period(200, true);
        assert!((3.9..4.1).contains(&second), "{second}");
        assert!((15.8..16.2).contains(&fourth), "{fourth}");
    }

    #[test]
    fn long_duration_energy_and_reversal() {
        let h = StepSize::new(Time::from_base(0.03)).expect("positive step");
        let (mut q, mut p) = (1.0, 0.0);
        for _ in 0..1_000_000 {
            yoshida4_step(&mut Oscillator, &mut q, &mut p, h).expect("valid composition");
            assert!((q * q + p * p - 1.0).abs() < 1.0e-7);
        }
        let (q0, p0) = (q, p);
        yoshida4_step(&mut Oscillator, &mut q, &mut p, h).expect("valid composition");
        p = -p;
        yoshida4_step(&mut Oscillator, &mut q, &mut p, h).expect("valid composition");
        assert!((q - q0).abs() < 1.0e-14);
        assert!((p + p0).abs() < 1.0e-14);
    }

    #[test]
    fn staggered_uses_one_full_kick_then_drift() {
        let h = StepSize::new(Time::from_base(0.5)).expect("positive step");
        let (mut q, mut p) = (2.0, 1.0);
        staggered_step(&mut Oscillator, &mut q, &mut p, h).expect("infallible");
        assert!(p.abs() < f64::EPSILON);
        assert!((q - 2.0).abs() < f64::EPSILON);
    }
}
