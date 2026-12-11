//! Independent long-duration acceptance of the public Störmer–Verlet entry point.
use aequitas::systems::si::quantities::Time;
use core::convert::Infallible;
use horae::{
    integration::partitioned::{PartitionedSystem, ReversiblePartitionedSystem, verlet_step},
    time::StepSize,
};

struct LinearOscillator;
impl PartitionedSystem<f64> for LinearOscillator {
    type Primal = f64;
    type Dual = f64;
    type Error = Infallible;

    fn kick(&mut self, q: &f64, p: &mut f64, dt: Time) -> Result<(), Infallible> {
        *p -= *q * dt.into_base();
        Ok(())
    }

    fn drift(&mut self, q: &mut f64, p: &f64, dt: Time) -> Result<(), Infallible> {
        *q += *p * dt.into_base();
        Ok(())
    }
}
impl ReversiblePartitionedSystem<f64> for LinearOscillator {}

#[test]
fn verlet_bounds_the_physical_energy_for_a_million_steps() {
    const STEPS: u32 = 1_000_000;
    let arrange = tracing::info_span!("arrange").entered();
    let h: f64 = 0.125;
    let dt = StepSize::new(Time::from_base(h)).expect("valid step");
    // Directly eliminating the intermediate momentum gives the linear map
    // q' = (1-h²/2)q + hp, p' = (1-h²/2)p - h(1-h²/4)q.
    // Substitution into c·q'² + p'² with c = 1-h²/4 leaves it invariant.
    // Initially I=1; because c∈(0,1), E=q²+p² therefore stays in [1,1/c].
    let c = 1.0 - h * h / 4.0;
    // Conservative budget: 16 binary64 epsilons per step, accounting for
    // the three rounded updates and quadratic evaluation. The stable map
    // is an isometry in the scaled coordinates sqrt(c)·q and p.
    let budget = 16.0 * f64::EPSILON * f64::from(STEPS);
    let (mut q, mut p) = (0.0_f64, 1.0_f64);
    let mut min_energy = 1.0_f64;
    let mut max_energy = 1.0_f64;
    let mut max_invariant_error = 0.0_f64;
    drop(arrange);

    let act = tracing::info_span!("act").entered();
    for _ in 0..STEPS {
        verlet_step(&mut LinearOscillator, &mut q, &mut p, dt).expect("valid composition");
        let physical = q * q + p * p;
        let invariant = c * q * q + p * p;
        assert!(physical.is_finite() && invariant.is_finite());
        min_energy = min_energy.min(physical);
        max_energy = max_energy.max(physical);
        max_invariant_error = max_invariant_error.max((invariant - 1.0).abs());
    }
    let (before_q, before_p) = (q, p);
    verlet_step(&mut LinearOscillator, &mut q, &mut p, dt).expect("forward");
    p = -p;
    verlet_step(&mut LinearOscillator, &mut q, &mut p, dt).expect("reverse");
    drop(act);

    let _assert = tracing::info_span!("assert").entered();
    assert!(min_energy >= 1.0 - budget, "{min_energy}");
    assert!(max_energy <= c.recip() + budget, "{max_energy}");
    assert!(
        max_energy >= c.recip() - 1.0e-6,
        "must exercise turning points"
    );
    assert!(max_invariant_error <= budget, "{max_invariant_error}");
    assert!((q - before_q).abs() <= 8.0 * f64::EPSILON);
    assert!((p + before_p).abs() <= 8.0 * f64::EPSILON);
}
