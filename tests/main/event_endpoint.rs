//! Step identity when a proposed endpoint rounds onto a scheduled event.
//!
//! Above `2^52` for binary64 and `2^23` for binary32 neighbouring instants are
//! at least one apart, so a fractional step lands on an integer event only by
//! rounding. The expected durations are the proposals themselves.

use core::convert::Infallible;

use aequitas::systems::si::quantities::Time;
use eunomia::RealField;
use horae::{
    events::{EventClip, EventSchedule},
    integration::{StepWorkspace, step_into, tableau::Euler},
    system::ExplicitSystem,
    time::{Instant, StepSize, TimeError},
};

fn instant<T: RealField>(value: f64) -> Instant<T> {
    Instant::new(Time::from_base(T::from_f64(value))).expect("invariant: finite instant")
}

fn duration<T: RealField>(value: f64) -> StepSize<T> {
    StepSize::new(Time::from_base(T::from_f64(value))).expect("invariant: positive step")
}

fn step_bits<T: RealField>(clip: &EventClip<T>) -> u64 {
    clip.step().as_time().as_base().to_f64().to_bits()
}

/// `big` is `2^p` for a `p`-bit significand: instants above it are two apart
/// and those below it one apart.
fn assert_rounded_endpoint_keeps_the_proposal<T: RealField>(big: f64) {
    let cases = [
        // 2^p + 1.5 rounds up to 2^p + 2; 2^p + 2.5 rounds down to it.
        (big, big + 2.0, 1.5),
        (big, big + 2.0, 2.5),
        // The same two roundings at a negative epoch.
        (-big - 4.0, -big - 2.0, 1.5),
        (-big - 4.0, -big - 2.0, 2.5),
        // Crossing zero without rounding: proposal and difference agree.
        (-1.0, 1.0, 2.0),
    ];
    for (start, event, proposed) in cases {
        let (start, event) = (instant::<T>(start), instant::<T>(event));
        let proposed = duration::<T>(proposed);
        assert_eq!(start.advance(proposed), Ok(event), "fixture endpoint");
        // Duplicates of the event and of the start do not change the result.
        for events in [
            &[event][..],
            &[start, start, event, event, instant(big * 2.0)],
        ] {
            let clip = EventSchedule::new(events)
                .expect("invariant: sorted fixture")
                .clip_step(start, proposed)
                .expect("the endpoint is finite and later than the start");
            assert_eq!(
                step_bits(&clip),
                proposed.as_time().as_base().to_f64().to_bits()
            );
            assert_eq!(clip.event(), Some(event));
            assert!(!clip.was_shortened());
            // The unchanged proposal reaches the represented event.
            assert_eq!(start.advance(clip.step()), Ok(event));
        }
    }
}

#[test]
fn an_endpoint_rounded_onto_an_event_keeps_the_proposed_step() {
    assert_rounded_endpoint_keeps_the_proposal::<f32>(2.0_f64.powi(24));
    assert_rounded_endpoint_keeps_the_proposal::<f64>(2.0_f64.powi(53));
}

fn assert_earlier_and_later_events<T: RealField>(big: f64) {
    let start = instant::<T>(big);
    let events = [instant::<T>(big + 2.0), instant::<T>(big + 4.0)];
    let schedule = EventSchedule::new(&events).expect("invariant: sorted fixture");

    // 2^p + 3 ties to 2^p + 4, past the first event: a genuine shortening to
    // the exact difference 2.
    let clip = schedule
        .clip_step(start, duration(3.0))
        .expect("finite endpoint");
    assert_eq!(step_bits(&clip), 2.0_f64.to_bits());
    assert_eq!(clip.event(), Some(events[0]));
    assert!(clip.was_shortened());

    // Signed start: from -2^p the event at zero is 2^p away.
    let zero = [instant::<T>(0.0)];
    let clip = EventSchedule::new(&zero)
        .expect("invariant: singleton is sorted")
        .clip_step(instant::<T>(-big), duration(big + 2.0))
        .expect("finite endpoint");
    assert_eq!(step_bits(&clip), big.to_bits());
    assert_eq!(clip.event(), Some(zero[0]));
    assert!(clip.was_shortened());

    // A later event, a passed one and an empty schedule leave the proposal.
    let passed = [start];
    let later = [instant::<T>(big + 8.0)];
    for events in [&later[..], &passed[..], &[]] {
        let clip = EventSchedule::new(events)
            .expect("invariant: sorted fixture")
            .clip_step(start, duration(2.5))
            .expect("finite endpoint");
        assert_eq!(step_bits(&clip), 2.5_f64.to_bits());
        assert_eq!(clip.event(), None);
        assert!(!clip.was_shortened());
    }

    // Half a unit is absorbed at 2^p, whatever the schedule holds.
    assert_eq!(
        schedule.clip_step(start, duration(0.5)),
        Err(TimeError::NoProgress)
    );
}

#[test]
fn earlier_later_and_absorbed_endpoints_keep_their_meaning() {
    assert_earlier_and_later_events::<f32>(2.0_f64.powi(24));
    assert_earlier_and_later_events::<f64>(2.0_f64.powi(53));

    let schedule = EventSchedule::new(&[]).expect("invariant: empty schedule is sorted");
    assert_eq!(
        schedule.clip_step(instant::<f64>(f64::MAX), duration(f64::MAX)),
        Err(TimeError::NonFinite)
    );
}

struct UnitRate;

impl ExplicitSystem<f64> for UnitRate {
    type Error = Infallible;

    fn evaluate(&self, _: Instant<f64>, _: &[f64], slopes: &mut [f64]) -> Result<(), Infallible> {
        slopes.fill(1.0);
        Ok(())
    }
}

#[test]
fn the_state_advances_by_the_proposed_duration_at_a_rounded_endpoint() {
    // y' = 1 from y = 0 gives y = h, so the state records the duration that
    // was integrated: 1.5, not the difference 2 between the rounded clocks.
    let start = instant::<f64>(2.0_f64.powi(53));
    let events = [instant::<f64>(2.0_f64.powi(53) + 2.0)];
    let clip = EventSchedule::new(&events)
        .expect("invariant: singleton is sorted")
        .clip_step(start, duration(1.5))
        .expect("finite endpoint");
    let mut workspace = StepWorkspace::<f64, 1>::new(1).expect("invariant: one component");
    let mut state = [0.0];
    let report = step_into(
        &UnitRate,
        Euler,
        start,
        clip.step(),
        &[0.0],
        &mut state,
        &mut workspace,
    )
    .expect("the clock advances");
    assert_eq!(state[0].to_bits(), 1.5_f64.to_bits());
    assert_eq!(Some(report.end()), clip.event());
}
