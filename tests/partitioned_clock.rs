//! Public clock-law tests for the partitioned integration seam.
use aequitas::systems::si::quantities::Time;
use horae::integration::partitioned::{
    CompositionError, PartitionedSystem, ReversiblePartitionedSystem, verlet_step, yoshida4_step,
};
use horae::time::StepSize;

fn test_trace() -> tracing::subscriber::DefaultGuard {
    tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_test_writer()
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::FULL)
            .finish(),
    )
}

struct IndependentClocks;
impl PartitionedSystem<f64> for IndependentClocks {
    type Primal = f64;
    type Dual = f64;
    type Error = core::convert::Infallible;

    fn kick(&mut self, _primal: &f64, dual: &mut f64, h: Time) -> Result<(), Self::Error> {
        *dual += *h.as_base();
        Ok(())
    }
    fn drift(&mut self, primal: &mut f64, _dual: &f64, h: Time) -> Result<(), Self::Error> {
        *primal += *h.as_base();
        Ok(())
    }
}

impl ReversiblePartitionedSystem<f64> for IndependentClocks {}

#[test]
fn composition_does_not_let_rounded_subnormal_clocks_disagree() {
    let _trace = test_trace();
    let arrange = tracing::info_span!("arrange").entered();
    let step = StepSize::new(Time::from_base(f64::from_bits(3))).expect("positive finite interval");
    drop(arrange);
    let _act = tracing::info_span!("act").entered();
    for (name, result, clocks) in [
        {
            let (mut primal, mut dual) = (0.0, 0.0);
            let result = verlet_step(&mut IndependentClocks, &mut primal, &mut dual, step);
            ("Verlet", result, [primal.to_bits(), dual.to_bits()])
        },
        {
            let (mut primal, mut dual) = (0.0, 0.0);
            let result = yoshida4_step(&mut IndependentClocks, &mut primal, &mut dual, step);
            ("Yoshida", result, [primal.to_bits(), dual.to_bits()])
        },
    ] {
        let _assert = tracing::info_span!("assert").entered();
        assert_eq!(
            result,
            Err(CompositionError::InvalidSubstep),
            "{name} emitted clock ticks {clocks:?}"
        );
        assert_eq!(
            clocks,
            [0, 0],
            "{name} must reject before invoking any stage"
        );
    }
}

struct PrescribedMidpointSource {
    kick_time: Time,
    drift_time: Time,
}
impl PartitionedSystem<f64> for PrescribedMidpointSource {
    type Primal = f64;
    type Dual = f64;
    type Error = core::convert::Infallible;
    fn kick(&mut self, _: &f64, dual: &mut f64, h: Time) -> Result<(), Self::Error> {
        *dual += *h.as_base() * *self.kick_time.as_base();
        Ok(())
    }
    fn drift(&mut self, primal: &mut f64, _: &f64, h: Time) -> Result<(), Self::Error> {
        *primal += *h.as_base() * 2.0 * *self.drift_time.as_base();
        Ok(())
    }
}

#[test]
fn fixed_staggered_clock_centers_prescribed_forcing_on_its_own_interval() {
    use horae::integration::partitioned::{StaggeredTimes, staggered_step};
    use horae::time::Instant;
    let _trace = test_trace();
    let (time, too_large, step) = tracing::info_span!("arrange").in_scope(|| {
        (
            Instant::new(Time::from_base(2.0_f64)).expect("finite initial instant"),
            Instant::new(Time::from_base(2.0_f64.powi(54))).expect("finite instant"),
            StepSize::new(Time::from_base(0.25)).expect("positive step"),
        )
    });
    let (times, primal, dual, collapsed) = tracing::info_span!("act").in_scope(|| {
        let times = StaggeredTimes::new(time, step).expect("representable stage instants");
        let mut source = PrescribedMidpointSource {
            kick_time: times.primal_before().into_time(),
            drift_time: times.dual_after().into_time(),
        };
        let mut primal = 4.0; // integral of 2t up to t=2
        let mut dual = 225.0 / 128.0; // integral of t up to t=15/8
        staggered_step(&mut source, &mut primal, &mut dual, step).expect("linear forcing");
        (times, primal, dual, StaggeredTimes::new(too_large, step))
    });
    let _assert = tracing::info_span!("assert").entered();
    assert_eq!(
        [
            times.dual_before(),
            times.primal_before(),
            times.dual_after(),
            times.primal_after()
        ]
        .map(|instant| instant.into_time().into_base().to_bits()),
        [1.875, 2.0, 2.125, 2.25].map(f64::to_bits),
    );
    assert_eq!(primal.to_bits(), (81.0_f64 / 16.0).to_bits());
    assert_eq!(dual.to_bits(), (289.0_f64 / 128.0).to_bits());
    assert_eq!(collapsed, Err(CompositionError::InvalidSubstep));
}

struct CoupledPair;
impl PartitionedSystem<f64> for CoupledPair {
    type Primal = [f64; 2];
    type Dual = [f64; 2];
    type Error = core::convert::Infallible;
    fn kick(&mut self, primal: &[f64; 2], dual: &mut [f64; 2], h: Time) -> Result<(), Self::Error> {
        // -A^T q with A = [[0,2],[3,0]].
        dual[0] -= 3.0 * primal[1] * *h.as_base();
        dual[1] -= 2.0 * primal[0] * *h.as_base();
        Ok(())
    }
    fn drift(
        &mut self,
        primal: &mut [f64; 2],
        dual: &[f64; 2],
        h: Time,
    ) -> Result<(), Self::Error> {
        primal[0] += 2.0 * dual[1] * *h.as_base();
        primal[1] += 3.0 * dual[0] * *h.as_base();
        Ok(())
    }
}
impl ReversiblePartitionedSystem<f64> for CoupledPair {}

#[test]
fn coupled_contract_uses_updated_dual_and_keeps_synchronized_verlet_separate() {
    use horae::integration::partitioned::staggered_step;
    let _trace = test_trace();
    let (primal, dual, step) = tracing::info_span!("arrange").in_scope(|| {
        (
            [2.0, 3.0],
            [5.0, 7.0],
            StepSize::new(Time::from_base(0.25)).expect("positive step"),
        )
    });
    let [(sp, sd), (vp, vd)] = tracing::info_span!("act").in_scope(|| {
        let ((mut sp, mut sd), (mut vp, mut vd)) = ((primal, dual), (primal, dual));
        staggered_step(&mut CoupledPair, &mut sp, &mut sd, step).expect("coupled kick-drift");
        verlet_step(&mut CoupledPair, &mut vp, &mut vd, step).expect("synchronized composition");
        [(sp, sd), (vp, vd)]
    });
    let _assert = tracing::info_span!("assert").entered();
    assert_eq!(sd.map(f64::to_bits), [2.75, 6.0].map(f64::to_bits));
    assert_eq!(sp.map(f64::to_bits), [5.0, 5.0625].map(f64::to_bits));
    assert_eq!(vp.map(f64::to_bits), [5.25, 5.90625].map(f64::to_bits));
    assert_eq!(
        vd.map(f64::to_bits),
        [1.660_156_25, 5.1875].map(f64::to_bits)
    );
}

#[test]
fn reusable_yoshida_plan_and_one_shot_api_agree() {
    use horae::integration::partitioned::Yoshida4Step;
    let _trace = test_trace();
    let arrange = tracing::info_span!("arrange").entered();
    let step = StepSize::new(Time::from_base(0.03)).expect("positive step");
    let plan = Yoshida4Step::new(step).expect("regular-sized stage durations");
    let (mut cached_primal, mut cached_dual) = ([2.0, 3.0], [5.0, 7.0]);
    let (mut direct_primal, mut direct_dual) = (cached_primal, cached_dual);
    drop(arrange);
    let act = tracing::info_span!("act").entered();
    for _ in 0..16 {
        plan.advance(&mut CoupledPair, &mut cached_primal, &mut cached_dual)
            .expect("prepared step");
        yoshida4_step(&mut CoupledPair, &mut direct_primal, &mut direct_dual, step)
            .expect("one-shot step");
    }
    drop(act);
    let _assert = tracing::info_span!("assert").entered();
    assert_eq!(
        [cached_primal, cached_dual].map(|field| field.map(f64::to_bits)),
        [direct_primal, direct_dual].map(|field| field.map(f64::to_bits)),
    );
}

#[test]
fn yoshida_prepared_step_preserves_signed_seven_stage_contract() {
    use horae::integration::partitioned::Yoshida4Step;

    struct StageRecorder(Vec<(char, f64)>);
    impl PartitionedSystem<f64> for StageRecorder {
        type Primal = ();
        type Dual = ();
        type Error = core::convert::Infallible;
        fn kick(&mut self, (): &(), (): &mut (), h: Time) -> Result<(), Self::Error> {
            self.0.push(('K', *h.as_base()));
            Ok(())
        }
        fn drift(&mut self, (): &mut (), (): &(), h: Time) -> Result<(), Self::Error> {
            self.0.push(('D', *h.as_base()));
            Ok(())
        }
    }
    impl ReversiblePartitionedSystem<f64> for StageRecorder {}

    let _trace = test_trace();
    let arrange = tracing::info_span!("arrange").entered();
    let h = 0.25;
    let step = StepSize::new(Time::from_base(h)).expect("positive step");
    let mut recorder = StageRecorder(Vec::new());
    drop(arrange);
    let act = tracing::info_span!("act").entered();
    Yoshida4Step::new(step)
        .expect("valid plan")
        .advance(&mut recorder, &mut (), &mut ())
        .expect("record seven stages");
    let cube_root = 2.0_f64.cbrt();
    let outer = h / (2.0 - cube_root);
    let inner = -cube_root * outer;
    let expected: [(char, f64); 7] = [
        ('K', outer / 2.0),
        ('D', outer),
        ('K', outer.midpoint(inner)),
        ('D', inner),
        ('K', inner.midpoint(outer)),
        ('D', outer),
        ('K', outer / 2.0),
    ];
    drop(act);
    let _assert = tracing::info_span!("assert").entered();
    assert_eq!(recorder.0.len(), expected.len());
    for ((emitted_kind, emitted_h), (kind, reference_h)) in recorder.0.iter().zip(expected) {
        assert_eq!(*emitted_kind, kind);
        assert!((emitted_h - reference_h).abs() < 4.0 * f64::EPSILON);
    }
    for partition in ['K', 'D'] {
        let aggregate = recorder
            .0
            .iter()
            .filter(|(kind, _)| *kind == partition)
            .map(|(_, time)| time)
            .sum::<f64>();
        assert!((aggregate - h).abs() < f64::EPSILON);
    }
}

#[test]
fn stage_validation_classifies_regular_scaled_steps_and_precision_loss() {
    use horae::integration::partitioned::Yoshida4Step;
    let _trace = test_trace();
    let (ordinary, tiny, huge, even) = tracing::info_span!("arrange").in_scope(|| {
        (
            [
                0.03_f32,
                0.03_f32 * 2.0_f32.powi(-100),
                0.03_f32 * 2.0_f32.powi(100),
            ]
            .map(|step| StepSize::new(Time::from_base(step)).expect("finite positive step")),
            StepSize::new(Time::from_base(f32::from_bits(3))).expect("positive binary32 step"),
            StepSize::new(Time::from_base(f64::MAX)).expect("finite positive step"),
            StepSize::new(Time::from_base(f64::from_bits(4))).expect("finite even quantum"),
        )
    });
    let (ordinary, tiny, huge, clocks) = tracing::info_span!("act").in_scope(|| {
        let (mut primal, mut dual) = (0.0, 0.0);
        verlet_step(&mut IndependentClocks, &mut primal, &mut dual, even)
            .expect("halves are exact");
        (
            ordinary.map(|step| Yoshida4Step::new(step).is_some()),
            Yoshida4Step::new(tiny),
            Yoshida4Step::new(huge),
            [primal.to_bits(), dual.to_bits()],
        )
    });
    let _assert = tracing::info_span!("assert").entered();
    assert_eq!(ordinary, [true; 3]);
    assert!(tiny.is_none());
    assert!(huge.is_none());
    assert_eq!(clocks, [4, 4]);
}

#[test]
fn carried_staggered_times_never_retag_the_dual_and_accept_decimal_steps() {
    use horae::integration::partitioned::StaggeredTimes;
    use horae::time::Instant;
    let _trace = test_trace();
    let arrange = tracing::info_span!("arrange").entered();
    let origin = Instant::new(Time::from_base(2.0_f64.powi(52))).expect("finite origin");
    let step = StepSize::new(Time::from_base(2.75)).expect("valid step");
    drop(arrange);
    let act = tracing::info_span!("act").entered();
    let current = StaggeredTimes::new(origin, step).expect("first coarse-clock window");
    let next = current.next_window().expect("second coarse-clock window");
    drop(act);
    let assertion = tracing::info_span!("assert").entered();
    assert_eq!(next.primal_before(), current.primal_after());
    assert_eq!(next.dual_before(), current.dual_after());
    assert_eq!(
        [
            next.dual_before(),
            next.primal_before(),
            next.dual_after(),
            next.primal_after()
        ]
        .map(|instant| (*instant.as_time().as_base() - *origin.as_time().as_base()).to_bits()),
        [1.0, 3.0, 4.0, 6.0].map(f64::to_bits),
    );

    drop(assertion);
    let (origin, step) = tracing::info_span!("arrange").in_scope(|| {
        (
            Instant::new(Time::from_base(0.3_f64)).expect("ordinary decimal origin"),
            StepSize::new(Time::from_base(0.1)).expect("ordinary decimal step"),
        )
    });
    let _act = tracing::info_span!("act").entered();
    let mut window = StaggeredTimes::new(origin, step).expect("ordinary decimal window");
    for index in 1..=128 {
        let next = window
            .next_window()
            .expect("decimal clock remains representable");
        let _assert = tracing::info_span!("assert", index).entered();
        assert_eq!(next.primal_before(), window.primal_after());
        assert_eq!(next.dual_before(), window.dual_after());
        let reference = f64::from(3 + (index + 1)) / 10.0;
        assert!((*next.primal_after().as_time().as_base() - reference).abs() < 4.0e-15);
        window = next;
    }
}

#[test]
fn cancelling_epoch_preserves_a_finite_window_beyond_elapsed_range() {
    use horae::integration::partitioned::StaggeredTimes;
    use horae::time::Instant;
    let _trace = test_trace();
    let (large, epoch, step) = tracing::info_span!("arrange").in_scope(|| {
        let large = 2.0_f64.powi(1023);
        (
            large,
            Instant::new(Time::from_base(-large)).expect("finite negative epoch"),
            StepSize::new(Time::from_base(large)).expect("finite positive step"),
        )
    });
    let (first, next) = tracing::info_span!("act").in_scope(|| {
        let first = StaggeredTimes::new(epoch, step).expect("first window fits absolute time");
        (first, first.next_window())
    });
    let _assert = tracing::info_span!("assert").entered();
    let next = next.expect("the finite absolute endpoint is representable");
    assert_eq!(next.dual_before(), first.dual_after());
    assert_eq!(next.primal_before(), first.primal_after());
    assert_eq!(
        [
            next.dual_before(),
            next.primal_before(),
            next.dual_after(),
            next.primal_after()
        ]
        .map(|time| time.into_time().into_base().to_bits()),
        [-large / 2.0, 0.0, large / 2.0, large].map(f64::to_bits),
    );
    assert_eq!(next.next_window(), Err(CompositionError::InvalidSubstep));
}
