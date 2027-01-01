//! Instrumented proof that stepping reuses all allocated storage.
//!
//! The measurement window counts allocations made by the calling thread only.
//! A process-wide counter is invalid here: libtest runs the test body on a
//! spawned thread while its main thread keeps inserting the running test into
//! its bookkeeping collections, so a process-wide window occasionally absorbs
//! those allocations and fails for reasons unrelated to the stepping path.

use core::convert::Infallible;

use aequitas::systems::si::quantities::Time;
use eunomia::FloatElement;
use horae::{
    integration::{
        EmbeddedOutputs, StepWorkspace, step_embedded_into, step_into,
        tableau::{DormandPrince, Rk4},
    },
    system::ExplicitSystem,
    time::{Instant, StepSize},
};
use mnemosyne::counting::{AllocationDelta, CountingAllocator};

#[global_allocator]
static ALLOCATOR: CountingAllocator<std::alloc::System> =
    CountingAllocator::new(std::alloc::System);

struct Decay;

impl ExplicitSystem<f64> for Decay {
    type Error = Infallible;

    fn evaluate(
        &self,
        _time: Instant<f64>,
        state: &[f64],
        derivative: &mut [f64],
    ) -> Result<(), Self::Error> {
        for (slope, value) in derivative.iter_mut().zip(state) {
            *slope = -*value;
        }
        Ok(())
    }
}

#[test]
fn repeated_steps_allocate_nothing_after_workspace_construction() {
    let mut workspace = StepWorkspace::<f64, 4>::new(4).expect("invariant: valid workspace");
    let mut state = [1.0, 2.0, 3.0, 4.0];
    let mut output = [0.0; 4];
    let step = StepSize::new(Time::from_base(0.01)).expect("invariant: positive fixture");
    let mut time = Instant::new(Time::from_base(0.0)).expect("invariant: finite fixture");

    let ((), change) = observe::quiet(|| {
        for _ in 0..16 {
            let report = step_into(&Decay, Rk4, time, step, &state, &mut output, &mut workspace)
                .expect("invariant: infallible system");
            state.copy_from_slice(&output);
            time = report.end();
        }
    });

    assert_eq!(change, AllocationDelta::default());
}

struct UnitRate;

impl<T: FloatElement> ExplicitSystem<T> for UnitRate {
    type Error = Infallible;

    fn evaluate(
        &self,
        _time: Instant<T>,
        _state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Self::Error> {
        derivative.fill(T::ONE);
        Ok(())
    }
}

fn assert_embedded_does_not_allocate<T: FloatElement>(h: T) {
    let mut workspace = StepWorkspace::<T, 7>::new(4).expect("nonempty workspace");
    let input = [T::ZERO; 4];
    let mut output = [T::ZERO; 4];
    let mut defect = [T::ZERO; 4];
    let step = StepSize::new(Time::from_base(h)).expect("positive step");
    let start = Instant::new(Time::from_base(T::ZERO)).expect("finite start");
    let ((), change) = observe::quiet(|| {
        for _ in 0..16 {
            let report = step_embedded_into(
                &UnitRate,
                DormandPrince,
                start,
                step,
                &input,
                EmbeddedOutputs::new(&mut output, &mut defect),
                &mut workspace,
            )
            .expect("invariant: infallible system");
            assert_eq!(report.evaluations(), 7);
        }
    });
    assert_eq!(change, AllocationDelta::default());
}

#[test]
fn embedded_normal_scaled_and_narrow_steps_do_not_allocate() {
    assert_embedded_does_not_allocate(0.01_f64);
    assert_embedded_does_not_allocate(f64::from_bits(258));
    assert_embedded_does_not_allocate(2.0_f64.powi(1020));
    assert_embedded_does_not_allocate(eunomia::F16::from_f64(0.01));
}

mod observe;
use horae::integration::ImplicitWorkspace;
#[test]
fn stage_and_state_storage() {
    observe::verify([7 * 13 * 8, 13 * 8], || {
        StepWorkspace::<f64, 7>::new(13).expect("valid stages")
    });
}
#[test]
fn residual_and_jacobian_storage() {
    observe::verify([11 * 4, 11 * 11 * 4], || {
        ImplicitWorkspace::<f32>::new(11).expect("valid system")
    });
}

#[test]
fn unrepresentable_byte_extents_do_not_acquire_storage() {
    use horae::integration::WorkspaceError;
    let too_many = isize::MAX.unsigned_abs() / size_of::<f64>() + 1;
    let ((), host) = observe::quiet(|| {
        assert!(matches!(
            StepWorkspace::<f64, 1>::new(too_many),
            Err(WorkspaceError::CapacityOverflow)
        ));
        assert!(matches!(
            ImplicitWorkspace::<f64>::new(too_many.isqrt() + 1),
            Err(WorkspaceError::CapacityOverflow)
        ));
    });
    assert_eq!(host, AllocationDelta::default());
}
