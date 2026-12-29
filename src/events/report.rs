use eunomia::FloatElement;

use crate::time::{Instant, StepSize};

/// Result of clipping a proposed step to the next scheduled event.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct EventClip<T = f64> {
    step: StepSize<T>,
    event: Option<Instant<T>>,
    shortened: bool,
}

impl<T> EventClip<T>
where
    T: FloatElement,
{
    pub(crate) const fn new(step: StepSize<T>, event: Option<Instant<T>>, shortened: bool) -> Self {
        Self {
            step,
            event,
            shortened,
        }
    }

    /// The proposed step, or the rounded duration to an earlier event.
    ///
    /// Unless [`Self::was_shortened`], this is the proposed step bit for bit,
    /// and `start.advance(self.step())` is the event when one is reported. A
    /// shortened step is the rounded positive duration from the clipping
    /// start to [`Self::event`]. The event instant is then the authoritative
    /// boundary: reconstructing it with `start.advance(self.step())` is exact
    /// only when the subtraction that produced the duration satisfies the
    /// Sterbenz condition for the scalar (finite same-sign operands whose
    /// magnitudes differ by at most a factor of two).
    #[must_use]
    pub const fn step(&self) -> StepSize<T> {
        self.step
    }

    /// Scheduled event reached by the clipped step, when present.
    ///
    /// This value is the authoritative event endpoint. A shortened
    /// [`Self::step`] stores the scalar difference from the start; recomputing
    /// `start + step` is then bit-exact only when the subtraction and addition
    /// meet the Sterbenz-style cancellation precondition for the selected
    /// scalar. Consumers that require the scheduled value must use this event
    /// directly.
    #[must_use]
    pub const fn event(&self) -> Option<Instant<T>> {
        self.event
    }

    /// Whether the event lies before the proposed endpoint, so that
    /// [`Self::step`] is the difference to it instead of the proposed step.
    #[must_use]
    pub const fn was_shortened(&self) -> bool {
        self.shortened
    }
}
