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
