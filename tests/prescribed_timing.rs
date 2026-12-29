//! Public prescribed-time source contract independently of application code.
use aequitas::systems::si::quantities::Time;
use horae::integration::partitioned::{PrescribedStaggeredSystem, StaggeredTimes};
use horae::time::{Instant, StepSize};

#[derive(Default)]
struct Recorder {
    kick: Option<[f64; 2]>,
    drift: Option<[f64; 2]>,
    fail_kick: bool,
}

impl PrescribedStaggeredSystem<f64> for Recorder {
    type Primal = f64;
    type Dual = f64;
    type Error = &'static str;

    fn kick_at(
        &mut self,
        primal: &f64,
        dual: &mut f64,
        at: Instant,
        step: Time,
    ) -> Result<(), Self::Error> {
        self.kick = Some([at.into_time().into_base(), step.into_base()]);
        if self.fail_kick {
            return Err("kick");
        }
        *dual += *primal;
        Ok(())
    }

    fn drift_at(
        &mut self,
        primal: &mut f64,
        dual: &f64,
        at: Instant,
        step: Time,
    ) -> Result<(), Self::Error> {
        self.drift = Some([at.into_time().into_base(), step.into_base()]);
        *primal += *dual;
        Ok(())
    }
}

#[test]
fn stage_duration_is_the_original_step_not_a_rounded_clock_difference() {
    let arrange = tracing::info_span!("arrange").entered();
    let epoch = 2.0_f64.powi(52);
    let window = StaggeredTimes::new(
        Instant::new(Time::from_base(epoch)).expect("finite epoch"),
        StepSize::new(Time::from_base(2.75)).expect("positive step"),
    )
    .expect("distinct clock samples");
    let mut recorder = Recorder::default();
    let (mut primal, mut dual) = (2.0, 3.0);
    drop(arrange);
    let act = tracing::info_span!("act").entered();
    window
        .advance_prescribed(&mut recorder, &mut primal, &mut dual)
        .expect("valid stage");
    drop(act);
    let _assert = tracing::info_span!("assert").entered();
    // At 2^52, adjacent floats above epoch are one second apart. The exact
    // upper half-time is epoch+1.375 and therefore rounds to epoch+1.
    assert_eq!(
        recorder.kick.map(|x| x.map(f64::to_bits)),
        Some([epoch, 2.75].map(f64::to_bits))
    );
    assert_eq!(
        recorder.drift.map(|x| x.map(f64::to_bits)),
        Some([epoch + 1.0, 2.75].map(f64::to_bits))
    );
    let rounded_kick_interval =
        window.dual_after().into_time().into_base() - window.dual_before().into_time().into_base();
    assert_eq!(rounded_kick_interval.to_bits(), 2.5_f64.to_bits());
    assert_eq!(
        [primal, dual].map(f64::to_bits),
        [7.0, 5.0].map(f64::to_bits)
    );
}

#[test]
fn failed_kick_stops_before_drift_and_leaves_the_clock_reusable() {
    let arrange = tracing::info_span!("arrange").entered();
    let window = StaggeredTimes::new(
        Instant::new(Time::from_base(0.0)).expect("finite epoch"),
        StepSize::new(Time::from_base(1.0)).expect("positive step"),
    )
    .expect("distinct clock samples");
    let mut recorder = Recorder {
        fail_kick: true,
        ..Recorder::default()
    };
    let (mut primal, mut dual) = (2.0, 3.0);
    drop(arrange);
    let act = tracing::info_span!("act").entered();
    let result = window.advance_prescribed(&mut recorder, &mut primal, &mut dual);
    drop(act);
    {
        let _assert = tracing::info_span!("assert").entered();
        assert_eq!(result, Err("kick"));
        assert_eq!(
            recorder.kick.map(|x| x.map(f64::to_bits)),
            Some([0.0, 1.0].map(f64::to_bits)),
        );
        assert_eq!(recorder.drift.map(|x| x.map(f64::to_bits)), None);
        assert_eq!(
            [primal, dual].map(f64::to_bits),
            [2.0, 3.0].map(f64::to_bits)
        );
    }
    recorder.fail_kick = false;
    tracing::info_span!("act").in_scope(|| {
        window
            .advance_prescribed(&mut recorder, &mut primal, &mut dual)
            .expect("retry from unchanged state");
    });
    let _assert = tracing::info_span!("assert").entered();
    assert_eq!(
        recorder.drift.map(|x| x.map(f64::to_bits)),
        Some([0.5, 1.0].map(f64::to_bits))
    );
}
