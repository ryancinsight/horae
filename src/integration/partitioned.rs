//! Allocation-free compositions for partitioned systems.

use aequitas::systems::si::quantities::Time;
use eunomia::{FloatElement, RealField};

/// Split evolution acting on caller-owned primal and dual states.
///
/// The Yoshida composition requires autonomous, reversible subflows. Keep
/// forcing and irreversible terms outside that composition.
pub trait StaggeredSystem<T: FloatElement> {
    /// State advanced by a drift.
    type Primal;
    /// State advanced by a kick.
    type Dual;
    /// Failure reported by a subflow.
    type Error;

    /// Advance the dual state holding the primal state fixed.
    ///
    /// # Errors
    /// Returns the error reported by the implementation.
    fn kick(
        &self,
        primal: &Self::Primal,
        dual: &mut Self::Dual,
        dt: Time<T>,
    ) -> Result<(), Self::Error>;

    /// Advance the primal state holding the dual state fixed.
    ///
    /// # Errors
    /// Returns the error reported by the implementation.
    fn drift(
        &self,
        dual: &Self::Dual,
        primal: &mut Self::Primal,
        dt: Time<T>,
    ) -> Result<(), Self::Error>;
}

/// Advance a leapfrog step with dual state already staggered by half a step.
///
/// Input times are `(t, t − dt/2)`. Output times are `(t + dt, t + dt/2)`.
///
/// # Errors
/// Propagates the first subflow error. Earlier in-place updates remain applied.
#[inline]
pub fn staggered_step<T: FloatElement, S: StaggeredSystem<T>>(
    system: &S,
    primal: &mut S::Primal,
    dual: &mut S::Dual,
    dt: Time<T>,
) -> Result<(), S::Error> {
    system.kick(primal, dual, dt)?;
    system.drift(dual, primal, dt)
}

/// Advance synchronized state with a symmetric kick–drift–kick Verlet step.
///
/// # Errors
/// Propagates the first subflow error. Earlier in-place updates remain applied.
#[inline]
pub fn leapfrog_step<T: FloatElement, S: StaggeredSystem<T>>(
    system: &S,
    primal: &mut S::Primal,
    dual: &mut S::Dual,
    dt: Time<T>,
) -> Result<(), S::Error> {
    let half = Time::from_base(*dt.as_base() * T::from_f64(0.5));
    system.kick(primal, dual, half)?;
    system.drift(dual, primal, dt)?;
    system.kick(primal, dual, half)
}

/// Advance synchronized state with fourth-order Yoshida composition.
///
/// Only use with reversible steps that admit signed intervals.
///
/// # Errors
/// Propagates the first subflow error. Earlier in-place updates remain applied.
#[inline]
pub fn yoshida4_step<T: RealField, S: StaggeredSystem<T>>(
    system: &S,
    primal: &mut S::Primal,
    dual: &mut S::Dual,
    dt: Time<T>,
) -> Result<(), S::Error> {
    // 1 / (2 - cbrt(2)) and 1 - 2 / (2 - cbrt(2)).
    let outer = T::from_f64(1.351_207_191_959_657_8);
    let inner = T::ONE - (outer + outer);
    for weight in [outer, inner, outer] {
        leapfrog_step(
            system,
            primal,
            dual,
            Time::from_base(*dt.as_base() * weight),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{convert::Infallible, f64::consts::TAU};

    struct Oscillator;
    impl StaggeredSystem<f64> for Oscillator {
        type Primal = f64;
        type Dual = f64;
        type Error = Infallible;

        fn kick(&self, x: &f64, v: &mut f64, dt: Time) -> Result<(), Infallible> {
            *v -= *x * dt.as_base();
            Ok(())
        }

        fn drift(&self, v: &f64, x: &mut f64, dt: Time) -> Result<(), Infallible> {
            *x += *v * dt.as_base();
            Ok(())
        }
    }

    #[test]
    fn oscillator_order_and_reversal() -> Result<(), Infallible> {
        type Step = fn(&Oscillator, &mut f64, &mut f64, Time) -> Result<(), Infallible>;
        for (step, expected_order) in [
            (leapfrog_step::<f64, Oscillator> as Step, 2.0),
            (yoshida4_step::<f64, Oscillator>, 4.0),
        ] {
            let mut errors = [0.0; 2];
            for (steps, error) in [40, 80].into_iter().zip(&mut errors) {
                let dt = TAU / f64::from(steps);
                let (mut x, mut v) = (1.0, 0.0);
                for _ in 0..steps {
                    step(&Oscillator, &mut x, &mut v, Time::from_base(dt))?;
                }
                *error = (x - 1.0).hypot(v);
                for _ in 0..steps {
                    step(&Oscillator, &mut x, &mut v, Time::from_base(-dt))?;
                }
                assert!((x - 1.0).hypot(v) < 1e-12);
            }
            assert!(((errors[0] / errors[1]).log2() - expected_order).abs() < 0.025);
        }
        Ok(())
    }

    #[test]
    fn verlet_energy_remains_bounded() -> Result<(), Infallible> {
        let dt = Time::from_base(0.05);
        let (mut x, mut v) = (1.0, 0.0);
        for _ in 0..1_000_000 {
            leapfrog_step(&Oscillator, &mut x, &mut v, dt)?;
            assert!((x * x + v * v - 1.0).abs() < 0.000_626);
        }
        Ok(())
    }
}
