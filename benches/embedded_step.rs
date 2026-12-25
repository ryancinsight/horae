//! Cost of one Dormand--Prince and one RK4 step of `y' = A y` with a trivial
//! right-hand side, against hand-written loops with the same fused arithmetic.
//!
//! `cargo bench --bench embedded_step` prints the fastest of many short runs
//! in nanoseconds per step. The loops take every slice length at run time; the
//! two-variable one is the best case, a fixed `[f64; 2]` without any check.

#![expect(clippy::print_stdout, reason = "the timings are the deliverable")]

use core::{convert::Infallible, hint::black_box};
use std::time::Instant as Clock;

use aequitas::systems::si::quantities::Time;
use horae::{
    integration::{
        EmbeddedOutputs, StepWorkspace, step_embedded_into, step_into,
        tableau::{DormandPrince, EmbeddedExplicitTableau, ExplicitTableau, Rk4},
    },
    system::ExplicitSystem,
    time::{Instant, StepSize},
};

const A: [[f64; 7]; 7] = DormandPrince::A;
const B: [f64; 7] = DormandPrince::B;
const B_EMBEDDED: [f64; 7] = DormandPrince::B_EMBEDDED;
const C: [f64; 7] = DormandPrince::C;

/// Rotates neighbouring pairs of components; an unpaired one decays.
struct Rotation;

impl Rotation {
    #[inline]
    fn slopes(state: &[f64], slopes: &mut [f64]) {
        let (pairs, last) = state.as_chunks::<2>();
        let (slope_pairs, last_slope) = slopes.as_chunks_mut::<2>();
        for (slope, state) in slope_pairs.iter_mut().zip(pairs) {
            *slope = [state[1], -state[0]];
        }
        for (slope, state) in last_slope.iter_mut().zip(last) {
            *slope = -state;
        }
    }
}

impl ExplicitSystem<f64> for Rotation {
    type Error = Infallible;

    #[inline]
    fn evaluate(
        &self,
        _time: Instant<f64>,
        state: &[f64],
        derivative: &mut [f64],
    ) -> Result<(), Infallible> {
        Self::slopes(state, derivative);
        Ok(())
    }
}

fn horae_march(h: f64, steps: usize, state: &mut [f64], error: &mut [f64]) {
    let mut workspace = StepWorkspace::<f64, 7>::new(state.len()).expect("nonempty state");
    let mut next = vec![0.0; state.len()];
    let mut time = Instant::new(Time::from_base(0.0)).expect("finite start");
    let step = StepSize::new(Time::from_base(h)).expect("positive step");
    for _ in 0..steps {
        let report = step_embedded_into(
            &Rotation,
            DormandPrince,
            time,
            step,
            state,
            EmbeddedOutputs::new(&mut next, error),
            &mut workspace,
        )
        .expect("infallible system");
        state.copy_from_slice(&next);
        black_box(&*error);
        time = report.end();
    }
}

fn horae_rk4_march(h: f64, steps: usize, state: &mut [f64], _error: &mut [f64]) {
    let mut workspace = StepWorkspace::<f64, 4>::new(state.len()).expect("nonempty state");
    let mut next = vec![0.0; state.len()];
    let mut time = Instant::new(Time::from_base(0.0)).expect("finite start");
    let step = StepSize::new(Time::from_base(h)).expect("positive step");
    for _ in 0..steps {
        let report = step_into(&Rotation, Rk4, time, step, state, &mut next, &mut workspace)
            .expect("infallible system");
        state.copy_from_slice(&next);
        time = report.end();
    }
}

fn slice_rk4_march(h: f64, steps: usize, state: &mut [f64], _error: &mut [f64]) {
    let mut slopes = vec![vec![0.0; state.len()]; 4];
    let mut stage_state = vec![0.0; state.len()];
    let mut time = 0.0;
    for _ in 0..steps {
        for stage in 0..4 {
            stage_state.copy_from_slice(state);
            for (weight, slope) in Rk4::A[stage].iter().zip(&slopes[..stage]) {
                axpy(&mut stage_state, h * weight, slope);
            }
            black_box(Rk4::C[stage].mul_add(h, time));
            Rotation::slopes(&stage_state, &mut slopes[stage]);
        }
        for (b, slope) in Rk4::B.iter().zip(&slopes) {
            axpy(state, h * b, slope);
        }
        time += h;
    }
}

/// `output += factor * slope`, one fused operation per component.
#[inline]
fn axpy(output: &mut [f64], factor: f64, slope: &[f64]) {
    for (result, slope) in output.iter_mut().zip(slope) {
        *result = factor.mul_add(*slope, *result);
    }
}

fn slice_march(h: f64, steps: usize, state: &mut [f64], error: &mut [f64]) {
    let mut slopes = vec![vec![0.0; state.len()]; 7];
    let mut stage_state = vec![0.0; state.len()];
    let mut time = 0.0;
    for _ in 0..steps {
        for stage in 0..7 {
            stage_state.copy_from_slice(state);
            for (weight, slope) in A[stage].iter().zip(&slopes[..stage]) {
                axpy(&mut stage_state, h * weight, slope);
            }
            black_box(C[stage].mul_add(h, time));
            Rotation::slopes(&stage_state, &mut slopes[stage]);
        }
        error.fill(0.0);
        for ((b, b_embedded), slope) in B.iter().zip(B_EMBEDDED).zip(&slopes) {
            axpy(state, h * b, slope);
            axpy(error, h * (b - b_embedded), slope);
        }
        black_box(&*error);
        time += h;
    }
}

fn pair_march(h: f64, steps: usize, state: &mut [f64], error: &mut [f64]) {
    let mut y: [f64; 2] = [state[0], state[1]];
    let mut slopes = [[0.0; 2]; 7];
    let mut time = 0.0;
    for _ in 0..steps {
        for stage in 0..7 {
            let mut stage_state = y;
            for (weight, slope) in A[stage].iter().zip(&slopes[..stage]) {
                axpy(&mut stage_state, h * weight, slope);
            }
            black_box(C[stage].mul_add(h, time));
            Rotation::slopes(&stage_state, &mut slopes[stage]);
        }
        let mut defect = [0.0; 2];
        for ((b, b_embedded), slope) in B.iter().zip(B_EMBEDDED).zip(&slopes) {
            axpy(&mut y, h * b, slope);
            axpy(&mut defect, h * (b - b_embedded), slope);
        }
        error.copy_from_slice(&defect);
        black_box(&*error);
        time += h;
    }
    state.copy_from_slice(&y);
}

/// Fastest nanoseconds per step over `runs` short runs.
fn fastest(
    march: fn(f64, usize, &mut [f64], &mut [f64]),
    dimension: usize,
    runs: usize,
) -> (f64, Vec<f64>) {
    // Short enough to fit between two interruptions of a busy machine.
    let steps = (1_000 / (dimension + 4)).max(1);
    let mut best = f64::INFINITY;
    let mut state = Vec::new();
    for _ in 0..runs {
        state = vec![1.0; dimension];
        let mut error = vec![0.0; dimension];
        let clock = Clock::now();
        march(black_box(1.0e-3), steps, &mut state, &mut error);
        let elapsed = clock.elapsed().as_secs_f64();
        let steps = f64::from(u32::try_from(steps).expect("few steps"));
        best = best.min(elapsed * 1.0e9 / steps);
    }
    (best, state)
}

fn main() {
    for (dimension, runs) in [
        (1, 4000),
        (2, 4000),
        (3, 4000),
        (8, 4000),
        (64, 2000),
        (512, 1000),
        (4096, 500),
    ] {
        let (horae, state) = fastest(horae_march, dimension, runs);
        let (slice, expected) = fastest(slice_march, dimension, runs);
        assert_eq!(state, expected, "both march the same arithmetic");
        print!("{dimension:>5} variables: horae {horae:>9.1} ns, slice loop {slice:>9.1} ns");
        if dimension == 2 {
            let (pair, expected) = fastest(pair_march, dimension, runs);
            assert_eq!(state, expected, "both march the same arithmetic");
            print!(", [f64; 2] loop {pair:.1} ns");
        }
        println!();
        let (horae, state) = fastest(horae_rk4_march, dimension, runs);
        let (slice, expected) = fastest(slice_rk4_march, dimension, runs);
        assert_eq!(state, expected, "both march the same arithmetic");
        println!("            RK4: horae {horae:>9.1} ns, slice loop {slice:>9.1} ns");
    }
}
