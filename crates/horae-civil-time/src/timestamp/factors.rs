//! Exact integer counts used to decompose a UTC clock.
//!
//! The products below are these counts, not scattered numeric literals.
//! Aequitas owns the matching elapsed-time units (`Minute`, `Hour`, `Day`,
//! `Millisecond`, `Microsecond`). It does not yet provide an integer scalar
//! or a `Nanosecond` unit, so the timestamp keeps exact integer arithmetic.
//!
//! TODO(aequitas#248): adopt the epoch-relative instant and `Nanosecond`
//! unit when they exist. `horae::time::Instant` is a simulation clock with
//! no Unix epoch and is not a substitute.

/// Seconds in one minute.
pub(crate) const SECONDS_PER_MINUTE: u32 = 60;
/// Minutes in one hour.
pub(crate) const MINUTES_PER_HOUR: u32 = 60;
/// Hours in one civil day.
pub(crate) const HOURS_PER_DAY: u32 = 24;
/// Seconds in one hour.
pub(crate) const SECONDS_PER_HOUR: u32 = SECONDS_PER_MINUTE * MINUTES_PER_HOUR;
/// Seconds in one civil day.
pub(crate) const SECONDS_PER_DAY: i64 =
    i64_from_u32(SECONDS_PER_HOUR) * i64_from_u32(HOURS_PER_DAY);

/// Widen a clock count. `u32::MAX` fits in `i64`, and `From` is not const yet.
const fn i64_from_u32(value: u32) -> i64 {
    let mut result = 0_i64;
    let mut scale = 1_i64;
    let mut remaining = value;
    while remaining > 0 {
        if remaining & 1 == 1 {
            result += scale;
        }
        remaining >>= 1;
        scale *= 2;
    }
    result
}

/// Nanoseconds in one second.
///
/// TODO(aequitas#248): no `Nanosecond` unit exists in aequitas 0.11.0.
pub(crate) const NANOS_PER_SECOND: u32 = 1_000_000_000;
/// Nanoseconds in one millisecond.
pub(crate) const NANOS_PER_MILLISECOND: u32 = 1_000_000;
/// Nanoseconds in one microsecond.
pub(crate) const NANOS_PER_MICROSECOND: u32 = 1_000;
/// Decimal digits in a nanosecond fraction of one second.
pub(crate) const NANOSECOND_FRACTION_DIGITS: u32 = 9;

#[cfg(test)]
mod tests {
    use aequitas::systems::si::dimensions::Time as TimeDimension;
    use aequitas::systems::si::units::{Day, Hour, Microsecond, Millisecond, Minute, Second};
    use aequitas::unit::LinearUnit;

    use super::{
        HOURS_PER_DAY, MINUTES_PER_HOUR, NANOS_PER_MICROSECOND, NANOS_PER_MILLISECOND,
        NANOS_PER_SECOND, NANOSECOND_FRACTION_DIGITS, SECONDS_PER_DAY, SECONDS_PER_HOUR,
        SECONDS_PER_MINUTE,
    };

    fn same_bits(actual: f64, expected: f64) {
        assert_eq!(actual.to_bits(), expected.to_bits());
    }

    #[test]
    fn clock_counts_match_aequitas_elapsed_time_units() {
        same_bits(<Second as LinearUnit<TimeDimension>>::SCALE, 1.0);
        same_bits(
            <Minute as LinearUnit<TimeDimension>>::SCALE,
            f64::from(SECONDS_PER_MINUTE),
        );
        same_bits(
            <Hour as LinearUnit<TimeDimension>>::SCALE,
            f64::from(SECONDS_PER_HOUR),
        );
        same_bits(
            <Day as LinearUnit<TimeDimension>>::SCALE,
            f64::from(SECONDS_PER_HOUR) * f64::from(HOURS_PER_DAY),
        );
        same_bits(
            <Millisecond as LinearUnit<TimeDimension>>::SCALE,
            f64::from(NANOS_PER_MILLISECOND) / f64::from(NANOS_PER_SECOND),
        );
        same_bits(
            <Microsecond as LinearUnit<TimeDimension>>::SCALE,
            f64::from(NANOS_PER_MICROSECOND) / f64::from(NANOS_PER_SECOND),
        );
    }

    #[test]
    fn named_counts_compose_without_a_second_factor() {
        assert_eq!(SECONDS_PER_HOUR, SECONDS_PER_MINUTE * MINUTES_PER_HOUR);
        assert_eq!(
            SECONDS_PER_DAY,
            i64::from(SECONDS_PER_HOUR) * i64::from(HOURS_PER_DAY)
        );
        assert_eq!(
            NANOS_PER_MILLISECOND / NANOS_PER_MICROSECOND,
            NANOS_PER_SECOND / NANOS_PER_MILLISECOND
        );
        assert_eq!(
            10_u32.pow(NANOSECOND_FRACTION_DIGITS - 3),
            NANOS_PER_MILLISECOND
        );
        assert_eq!(
            10_u32.pow(NANOSECOND_FRACTION_DIGITS - 6),
            NANOS_PER_MICROSECOND
        );
        assert_eq!(10_u32.pow(NANOSECOND_FRACTION_DIGITS), NANOS_PER_SECOND);
    }
}
