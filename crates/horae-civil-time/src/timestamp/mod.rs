use crate::{CivilTimeError, calendar};

mod accessors;
#[cfg(feature = "std")]
mod clock;
mod factors;
mod format;
mod parsing;
#[cfg(feature = "serde")]
mod serde_impl;

pub(crate) use factors::{
    HOURS_PER_DAY, MINUTES_PER_HOUR, NANOS_PER_MICROSECOND, NANOS_PER_MILLISECOND,
    NANOS_PER_SECOND, NANOSECOND_FRACTION_DIGITS, SECONDS_PER_DAY, SECONDS_PER_HOUR,
    SECONDS_PER_MINUTE,
};
const MIN_SECOND: i64 = calendar::MIN_UNIX_DAY * SECONDS_PER_DAY;
const MAX_SECOND: i64 = (calendar::MAX_UNIX_DAY + 1) * SECONDS_PER_DAY - 1;

/// A UTC instant with nanosecond precision and a four-digit Gregorian year.
///
/// The display and string conversion use RFC 3339 syntax. A seconds field of
/// 60 must fall at 23:59 UTC on the last day of a Gregorian month after
/// applying the offset. This checks its position, not whether a leap second
/// was announced for that date. Alternate display uses the human-readable
/// UTC report label with second precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcTimestamp {
    // TODO(aequitas#248): epoch-relative instant. aequitas 0.11.0 has no
    // integer scalar and no Unix epoch. horae::time::Instant is a simulation
    // clock and is not a substitute.
    unix_seconds: i64,
    // A value in [NANOS_PER_SECOND, 2*NANOS_PER_SECOND) is the fraction within
    // a leap second directly after unix_seconds. Derived ordering then places
    // it between that ordinary second and the next Unix second.
    // TODO(aequitas#248): nanosecond fraction. aequitas 0.11.0 has no
    // Nanosecond unit, so this stays an exact integer count.
    nanos: u32,
}

impl UtcTimestamp {
    /// Build a timestamp from Unix seconds and a nonnegative nanosecond fraction.
    ///
    /// # Errors
    ///
    /// Returns an error if the seconds lack a four-digit UTC year or the
    /// fraction is at least one full second.
    pub const fn from_unix_parts(unix_seconds: i64, nanos: u32) -> Result<Self, CivilTimeError> {
        if unix_seconds < MIN_SECOND || unix_seconds > MAX_SECOND {
            return Err(CivilTimeError::OutOfRange);
        }
        if nanos >= NANOS_PER_SECOND {
            return Err(CivilTimeError::InvalidFraction);
        }
        Ok(Self {
            unix_seconds,
            nanos,
        })
    }
}
