//! Explicit steps against the textbook recurrence, bit for bit.
//!
//! The reference below evaluates the definition one component at a time from
//! the public tableau: `s_i = y + sum_j (h a_ij) k_j`, `t_i = t + c_i h`,
//! `y' = y + sum_j (h b_j) k_j` and the defect `sum_j (h (b_j - b^_j)) k_j`,
//! every term one `scalar_fmadd` in stage order. The stepper groups components
//! into blocks, reuses the last stage and skips operations that cannot round;
//! none of that may show in a single bit.

use core::{cell::RefCell, convert::Infallible};

use aequitas::systems::si::quantities::Time;
use eunomia::{F16, FloatElement};
use horae::{
    integration::{
        EmbeddedOutputs, StepWorkspace, step_embedded_into, step_into,
        tableau::{DormandPrince, EmbeddedExplicitTableau, Euler, ExplicitTableau, Midpoint, Rk4},
    },
    system::ExplicitSystem,
    time::{Instant, StepSize},
};

/// Sizes around every block boundary of the stepper, and a long system.
const DIMENSIONS: [usize; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 23, 100];

fn value<T: FloatElement>(value: f64) -> T {
    T::from_f64(value)
}

/// Bits of `values`, with every NaN alike: its payload is not specified.
fn bits<T: FloatElement>(values: &[T]) -> Vec<u64> {
    values
        .iter()
        .map(|value| value.to_f64())
        .map(|value| if value.is_nan() { f64::NAN } else { value })
        .map(f64::to_bits)
        .collect()
}

/// The slope of every component at one stage.
type Slopes<'a, T> = &'a dyn Fn(usize, T, &[T]) -> Vec<T>;

/// Forwards to a closure that also sees the stage number, and records the
/// clock and state of each stage.
struct Recorder<'a, T> {
    slopes: Slopes<'a, T>,
    stages: RefCell<Vec<(u64, Vec<u64>)>>,
}

impl<T: FloatElement> ExplicitSystem<T> for Recorder<'_, T> {
    type Error = Infallible;

    fn evaluate(
        &self,
        time: Instant<T>,
        state: &[T],
        derivative: &mut [T],
    ) -> Result<(), Infallible> {
        let mut stages = self.stages.borrow_mut();
        let time = *time.as_time().as_base();
        derivative.copy_from_slice(&(self.slopes)(stages.len(), time, state));
        stages.push((time.to_f64().to_bits(), bits(state)));
        Ok(())
    }
}

/// Everything a step computes, as bits.
#[derive(Debug, PartialEq)]
struct Trace {
    stages: Vec<(u64, Vec<u64>)>,
    primary: Vec<u64>,
}

fn weighted<T: FloatElement>(start: T, h: T, weights: &[f64], slopes: &[Vec<T>], i: usize) -> T {
    weights
        .iter()
        .zip(slopes)
        .fold(start, |sum, (weight, slope)| {
            (h * value(*weight)).scalar_fmadd(slope[i], sum)
        })
}

fn reference<T: FloatElement, M: ExplicitTableau<S>, const S: usize>(
    slopes: Slopes<'_, T>,
    [start, h]: [T; 2],
    state: &[T],
) -> (Trace, Vec<Vec<T>>) {
    let mut evaluated: Vec<Vec<T>> = Vec::new();
    let mut stages = Vec::new();
    for stage in 0..S {
        let time = h.scalar_fmadd(value(M::C[stage]), start);
        let stage_state: Vec<T> = (0..state.len())
            .map(|i| weighted(state[i], h, &M::A[stage][..stage], &evaluated, i))
            .collect();
        evaluated.push(slopes(stage, time, &stage_state));
        stages.push((time.to_f64().to_bits(), bits(&stage_state)));
    }
    let primary: Vec<T> = (0..state.len())
        .map(|i| weighted(state[i], h, &M::B, &evaluated, i))
        .collect();
    let primary = bits(&primary);
    (Trace { stages, primary }, evaluated)
}

fn assert_plain<T: FloatElement, M: ExplicitTableau<S> + Copy, const S: usize>(
    method: M,
    slopes: Slopes<'_, T>,
    clock: [T; 2],
    state: &[T],
) {
    let system = Recorder {
        slopes,
        stages: RefCell::new(Vec::new()),
    };
    let mut output = vec![T::ONE; state.len()];
    let mut workspace = StepWorkspace::<T, S>::new(state.len()).expect("nonempty state");
    let _ = step_into(
        &system,
        method,
        Instant::new(Time::from_base(clock[0])).expect("finite start"),
        StepSize::new(Time::from_base(clock[1])).expect("positive step"),
        state,
        &mut output,
        &mut workspace,
    )
    .expect("infallible system");
    let trace = Trace {
        stages: system.stages.into_inner(),
        primary: bits(&output),
    };
    assert_eq!(trace, reference::<T, M, S>(slopes, clock, state).0);
}

fn assert_embedded<T: FloatElement>(slopes: Slopes<'_, T>, clock: [T; 2], state: &[T]) {
    let system = Recorder {
        slopes,
        stages: RefCell::new(Vec::new()),
    };
    let mut output = vec![T::ONE; state.len()];
    let mut defect = vec![T::ONE; state.len()];
    let mut workspace = StepWorkspace::<T, 7>::new(state.len()).expect("nonempty state");
    let _ = step_embedded_into(
        &system,
        DormandPrince,
        Instant::new(Time::from_base(clock[0])).expect("finite start"),
        StepSize::new(Time::from_base(clock[1])).expect("positive step"),
        state,
        EmbeddedOutputs::new(&mut output, &mut defect),
        &mut workspace,
    )
    .expect("infallible system");
    let trace = Trace {
        stages: system.stages.into_inner(),
        primary: bits(&output),
    };
    let (expected, evaluated) = reference::<T, DormandPrince, 7>(slopes, clock, state);
    assert_eq!(trace, expected);
    // Formats below binary32 sum their defect in binary64; its accuracy has
    // tests of its own.
    if T::BYTE_WIDTH >= 4 {
        let weights: Vec<f64> = DormandPrince::B
            .iter()
            .zip(DormandPrince::B_EMBEDDED)
            .map(|(b, b_embedded)| b - b_embedded)
            .collect();
        let expected: Vec<T> = (0..state.len())
            .map(|i| weighted(T::ZERO, clock[1], &weights, &evaluated, i))
            .collect();
        assert_eq!(bits(&defect), bits(&expected));
    }
}

fn assert_every_method<T: FloatElement>(slopes: Slopes<'_, T>, clock: [T; 2], state: &[T]) {
    assert_plain::<T, _, 1>(Euler, slopes, clock, state);
    assert_plain::<T, _, 2>(Midpoint, slopes, clock, state);
    assert_plain::<T, _, 4>(Rk4, slopes, clock, state);
    assert_plain::<T, _, 7>(DormandPrince, slopes, clock, state);
    assert_embedded::<T>(slopes, clock, state);
}

/// A coupled, time-dependent, nonlinear system: every slope, stage and sum
/// rounds, and an exchanged component or stage changes the bits.
fn coupled<T: FloatElement>(_: usize, time: T, state: &[T]) -> Vec<T> {
    (0..state.len())
        .map(|i| {
            let next = state[(i + 1) % state.len()];
            (time + value(0.7)) * next - state[i] * next
        })
        .collect()
}

fn check_coupled<T: FloatElement>() {
    for dimension in DIMENSIONS {
        let state: Vec<T> = (0..dimension)
            .map(|i| {
                let i = f64::from(u32::try_from(i).expect("small index"));
                value((i * 0.37 + 0.2).sin())
            })
            .collect();
        for clock in [[0.0, 0.1], [-0.0, 0.3], [-2.3, 0.7], [5.1, 0.013]] {
            assert_every_method::<T>(&coupled, clock.map(value), &state);
        }
    }
}

#[test]
fn every_step_matches_the_textbook_recurrence_bit_for_bit() {
    check_coupled::<f64>();
    check_coupled::<f32>();
    check_coupled::<F16>();
}

/// One stage returns `special`, the others zeros of alternating sign, over a
/// state that holds both zeros.
fn check_special<T: FloatElement>(special: f64) {
    let state: Vec<T> = [-0.0, 0.0, 1.5, -0.0, 0.0, -2.0, 0.25, 3.0, -0.0]
        .map(value)
        .to_vec();
    for dimension in [1, 2, 9] {
        for at in 0..7 {
            let slopes = |stage: usize, _: T, state: &[T]| {
                let zero = if stage.is_multiple_of(2) { -0.0 } else { 0.0 };
                vec![value(if stage == at { special } else { zero }); state.len()]
            };
            assert_every_method::<T>(&slopes, [0.0, 0.5].map(value), &state[..dimension]);
        }
    }
}

#[test]
fn zero_weights_still_pass_on_non_finite_slopes_and_the_sign_of_zero() {
    // Dormand--Prince weights its second slope with zero in the last stage, the
    // result and the defect, and its last one in the result. The definition
    // turns `0 * inf` into NaN, so a broken slope stays visible.
    for special in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -0.0, 0.0] {
        check_special::<f64>(special);
        check_special::<f32>(special);
    }
}
