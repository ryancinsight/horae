//! Clock-bound staggered stages for caller-owned nonautonomous systems.

use aequitas::systems::si::quantities::Time;
use eunomia::FloatElement;

use super::StaggeredTimes;
use crate::time::Instant;

/// A fixed-step staggered system with prescribed-time inputs.
///
/// The consumer evaluates and integrates its own forcing. This interface
/// permits irreversible updates and is deliberately separate from the
/// autonomous subflows accepted by Verlet and Yoshida composition.
pub trait PrescribedStaggeredSystem<T: FloatElement> {
    /// Integer-time state.
    type Primal: ?Sized;
    /// Half-time state.
    type Dual: ?Sized;
    /// Consumer error.
    type Error;

    /// Advance dual with primal held fixed, sampling inputs at the kick center.
    ///
    /// # Errors
    /// Propagates the consumer's kick failure.
    fn kick_at(
        &mut self,
        primal: &Self::Primal,
        dual: &mut Self::Dual,
        center: Instant<T>,
        h: Time<T>,
    ) -> Result<(), Self::Error>;

    /// Advance primal with updated dual held fixed, sampling at the drift center.
    ///
    /// # Errors
    /// Propagates the consumer's drift failure.
    fn drift_at(
        &mut self,
        primal: &mut Self::Primal,
        dual: &Self::Dual,
        center: Instant<T>,
        h: Time<T>,
    ) -> Result<(), Self::Error>;
}

impl<T: FloatElement> StaggeredTimes<T> {
    /// Advance fields from this window's before timestamps to its after timestamps.
    ///
    /// The kick receives the integer-time primal instant and the drift receives the
    /// new half-time dual instant. Both receive this window's original fixed step,
    /// not a difference of rounded absolute timestamps. The caller owns the state
    /// and must provide fields staggered to the current window, then use
    /// [`Self::next_window`] for the following step.
    ///
    /// # Errors
    /// Propagates the first consumer error; a failed stage may have mutated its
    /// field. Restore caller-owned state before retrying.
    #[inline]
    pub fn advance_prescribed<S: PrescribedStaggeredSystem<T>>(
        &self,
        system: &mut S,
        primal: &mut S::Primal,
        dual: &mut S::Dual,
    ) -> Result<(), S::Error> {
        let duration = self.step.into_time();
        system.kick_at(primal, dual, self.primal_before, duration)?;
        system.drift_at(primal, dual, self.dual_after, duration)
    }
}
