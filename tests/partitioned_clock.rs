//! Public clock-law tests for the partitioned integration seam.
use aequitas::systems::si::quantities::Time;
use horae::integration::partitioned::{
    CompositionError, PartitionedSystem, ReversiblePartitionedSystem, verlet_step, yoshida4_step,
};
use horae::time::StepSize;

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
    let step = StepSize::new(Time::from_base(f64::from_bits(3))).expect("positive finite interval");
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
    let time = Instant::new(Time::from_base(2.0_f64)).expect("finite initial instant");
    let step = StepSize::new(Time::from_base(0.25)).expect("positive step");
    let times = StaggeredTimes::new(time, step).expect("representable stage instants");
    assert_eq!(
        [
            times.dual_before,
            times.primal_before,
            times.dual_after,
            times.primal_after
        ]
        .map(|instant| instant.as_time().as_base().to_bits()),
        [1.875, 2.0, 2.125, 2.25].map(f64::to_bits),
    );
    let mut source = PrescribedMidpointSource {
        kick_time: times.primal_before.into_time(),
        drift_time: times.dual_after.into_time(),
    };
    let mut primal = 4.0; // integral of 2t up to t=2
    let mut dual = 225.0 / 128.0; // integral of t up to t=15/8
    staggered_step(&mut source, &mut primal, &mut dual, step).expect("linear forcing");
    assert_eq!(primal.to_bits(), (81.0_f64 / 16.0).to_bits());
    assert_eq!(dual.to_bits(), (289.0_f64 / 128.0).to_bits());

    let too_large = Instant::new(Time::from_base(2.0_f64.powi(54))).expect("finite instant");
    assert_eq!(
        StaggeredTimes::new(too_large, step),
        Err(CompositionError::InvalidSubstep)
    );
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
    let step = StepSize::new(Time::from_base(0.25)).expect("positive step");
    let (mut primal, mut dual) = ([2.0, 3.0], [5.0, 7.0]);
    staggered_step(&mut CoupledPair, &mut primal, &mut dual, step).expect("coupled kick-drift");
    assert_eq!(dual.map(f64::to_bits), [2.75, 6.0].map(f64::to_bits));
    assert_eq!(primal.map(f64::to_bits), [5.0, 5.0625].map(f64::to_bits));

    let (mut primal, mut dual) = ([2.0, 3.0], [5.0, 7.0]);
    verlet_step(&mut CoupledPair, &mut primal, &mut dual, step).expect("synchronized composition");
    assert_eq!(primal.map(f64::to_bits), [5.25, 5.90625].map(f64::to_bits));
    assert_eq!(
        dual.map(f64::to_bits),
        [1.660_156_25, 5.1875].map(f64::to_bits)
    );
}

#[test]
fn reusable_yoshida_plan_and_one_shot_api_agree() {
    use horae::integration::partitioned::Yoshida4Step;
    let step = StepSize::new(Time::from_base(0.03)).expect("positive step");
    let plan = Yoshida4Step::new(step).expect("regular-sized stage durations");
    let (mut cached_primal, mut cached_dual) = ([2.0, 3.0], [5.0, 7.0]);
    let (mut direct_primal, mut direct_dual) = (cached_primal, cached_dual);
    for _ in 0..16 {
        plan.advance(&mut CoupledPair, &mut cached_primal, &mut cached_dual)
            .expect("prepared step");
        yoshida4_step(&mut CoupledPair, &mut direct_primal, &mut direct_dual, step)
            .expect("one-shot step");
    }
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

    let h = 0.25;
    let step = StepSize::new(Time::from_base(h)).expect("positive step");
    let mut recorder = StageRecorder(Vec::new());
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
    for step in [
        0.03_f32,
        0.03_f32 * 2.0_f32.powi(-100),
        0.03_f32 * 2.0_f32.powi(100),
    ] {
        let duration = StepSize::new(Time::from_base(step)).expect("finite positive binary32 step");
        assert!(Yoshida4Step::new(duration).is_some());
    }
    let tiny = StepSize::new(Time::from_base(f32::from_bits(3))).expect("positive binary32 step");
    assert!(Yoshida4Step::new(tiny).is_none());
    let huge = StepSize::new(Time::from_base(f64::MAX)).expect("finite positive step");
    assert!(Yoshida4Step::new(huge).is_none());

    let even = StepSize::new(Time::from_base(f64::from_bits(4))).expect("finite even quantum");
    let (mut primal, mut dual) = (0.0, 0.0);
    verlet_step(&mut IndependentClocks, &mut primal, &mut dual, even).expect("halves are exact");
    assert_eq!([primal.to_bits(), dual.to_bits()], [4, 4]);
}

#[test]
fn carried_staggered_times_never_retag_the_dual_and_accept_decimal_steps() {
    use horae::integration::partitioned::StaggeredTimes;
    use horae::time::Instant;
    let origin = Instant::new(Time::from_base(2.0_f64.powi(52))).expect("finite origin");
    let step = StepSize::new(Time::from_base(2.75)).expect("valid step");
    let current = StaggeredTimes::new(origin, step).expect("first coarse-clock window");
    let next = current.next_window().expect("second coarse-clock window");
    assert_eq!(next.primal_before, current.primal_after);
    assert_eq!(next.dual_before, current.dual_after);
    assert_eq!(
        [
            next.dual_before,
            next.primal_before,
            next.dual_after,
            next.primal_after
        ]
        .map(|instant| (*instant.as_time().as_base() - *origin.as_time().as_base()).to_bits()),
        [1.0, 3.0, 4.0, 6.0].map(f64::to_bits),
    );

    let origin = Instant::new(Time::from_base(0.3_f64)).expect("ordinary decimal origin");
    let step = StepSize::new(Time::from_base(0.1)).expect("ordinary decimal step");
    let mut window = StaggeredTimes::new(origin, step).expect("ordinary decimal window");
    for index in 1..=128 {
        let next = window
            .next_window()
            .expect("decimal clock remains representable");
        assert_eq!(next.primal_before, window.primal_after);
        assert_eq!(next.dual_before, window.dual_after);
        let reference = f64::from(3 + (index + 1)) / 10.0;
        assert!((*next.primal_after.as_time().as_base() - reference).abs() < 4.0e-15);
        window = next;
    }
}
