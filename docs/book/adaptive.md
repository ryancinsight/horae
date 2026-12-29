# Adaptive Control

Horae provides a mixed absolute-relative adaptive step-size controller for
error-based acceptance/rejection and step scaling. The controller is
domain-agnostic and allocation-free.

## The Adaptive Controller

An `AdaptiveController<T>` is built from named tolerances and scale limits.
The absolute tolerance is in the state units. The relative tolerance, safety
factor, and scale limits are dimensionless ratios, so they cannot be placed
in the absolute field.

```rust
# extern crate aequitas;
# extern crate horae;
# use aequitas::systems::si::quantities::Dimensionless;
# use horae::adaptive::{AdaptiveController, AdaptiveTolerances, StepScaleLimits};
# fn main() -> Result<(), Box<dyn core::error::Error>> {

let controller = AdaptiveController::from_tolerances(
    AdaptiveTolerances {
        absolute: 1.0e-8,
        relative: Dimensionless::from_base(1.0e-5),
    },
    StepScaleLimits {
        safety: Dimensionless::from_base(0.9),
        min: Dimensionless::from_base(0.2),
        max: Dimensionless::from_base(5.0),
    },
)?;
# let _ = controller;
# Ok(())
# }
```

### Parameters

**absolute_tolerance** and **relative_tolerance**:
The normalized error is computed as:
```text
normalized_error = absolute_error / (absolute_tolerance + relative_tolerance * reference_scale)
```

This mixed scale combines:
- An absolute floor for tiny solution values
- A relative (proportional) component for large values

**safety_factor**:
A multiplicative guard (∈ (0, 1]), typically 0.9. The suggested scale is:
```text
// ORDER describes the estimate: O(h^(ORDER+1)), not the accepted state.
suggested_scale = safety * normalized_error^(-1/(ORDER+1))
```

A smaller safety factor produces more conservative steps (more rejections).

**minimum_scale** and **maximum_scale**:
Both limits must be finite with `0 < minimum_scale < 1 <= maximum_scale`.
The minimum may exceed safety. For example, a minimum of 0.95 limits
shrinkage to 5% per attempt in exact arithmetic even with safety 0.9.
Even if error suggests a huge step, it is clamped to `maximum_scale * current_step`.

## Step Assessment

To assess a proposed step:

```rust
# extern crate aequitas;
# extern crate horae;
# use aequitas::systems::si::quantities::Time;
# use aequitas::systems::si::quantities::Dimensionless;
# use horae::adaptive::{
#     AdaptiveController, AdaptiveObservation, AdaptiveTolerances, StepScaleLimits,
# };
# use horae::time::StepSize;
# fn main() -> Result<(), Box<dyn core::error::Error>> {
# let controller = AdaptiveController::from_tolerances(
#     AdaptiveTolerances {
#         absolute: 1.0e-8,
#         relative: Dimensionless::from_base(1.0e-5),
#     },
#     StepScaleLimits {
#         safety: Dimensionless::from_base(0.9),
#         min: Dimensionless::from_base(0.2),
#         max: Dimensionless::from_base(5.0),
#     },
# )?;
# let step_size = StepSize::new(Time::from_base(0.1))?;

let error = 0.005;
let scale = 1.0;  // reference state scale (e.g., max(|y|))

let assessment = controller.assess::<4>(
    step_size,
    AdaptiveObservation {
        absolute_error: error,
        reference_scale: scale,
    },
)?;
# let _ = assessment;
# Ok(())
# }
```

The assessment returns an allocation-free report with:

- **decision**: `StepDecision::Accept` or `Reject`
- **normalized_error**: the computed error metric
- **scale**: the suggested step multiplier
- **suggested_step**: a pre-scaled new step size

A step is accepted if `normalized_error ≤ 1.0`. Otherwise, it is rejected.

## Accept/Reject Workflow

A successful `Reject` always supplies a finite, positive, strictly smaller
`StepSize<T>`. Discard the trial and retry from the same state and time.
If the factor or product rounds back to the input, assessment returns
`AdaptiveError::NoRetryProgress`. Invalid products such as zero from
underflow return `AdaptiveError::SuggestedStep`. Propagate errors immediately.
A smaller step does not guarantee acceptance or a representable clock
advance. Callers should bound attempts and verify that time advances.

This Dormand–Prince 5(4) example uses the embedded defect to estimate
the local error. The accepted solution has order 5; the estimate scales as
`O(h^5)`, so the controller uses exponent `1/5`. The attempt limit is a caller policy.

```rust
# extern crate aequitas;
# extern crate horae;
# use aequitas::systems::si::quantities::{Dimensionless, Time};
# use horae::{
#     adaptive::{
#         AdaptiveController, AdaptiveObservation, AdaptiveTolerances, StepDecision, StepScaleLimits,
#     },
#     integration::{step_embedded_into, tableau::DormandPrince, EmbeddedOutputs, StepWorkspace},
#     system::ExplicitSystem,
#     time::{Instant, StepSize},
# };
# struct Decay;
# #[derive(Debug)]
# struct UnsupportedDecision;
# impl core::fmt::Display for UnsupportedDecision {
#     fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#         formatter.write_str("unsupported adaptive decision")
#     }
# }
# impl core::error::Error for UnsupportedDecision {}
# impl ExplicitSystem<f64> for Decay {
#     type Error = core::convert::Infallible;
#     fn evaluate(
#         &self,
#         _time: Instant<f64>,
#         state: &[f64],
#         derivative: &mut [f64],
#     ) -> Result<(), Self::Error> {
#         for (slope, value) in derivative.iter_mut().zip(state) {
#             *slope = -*value;
#         }
#         Ok(())
#     }
# }
# fn main() -> Result<(), Box<dyn core::error::Error>> {
# let controller = AdaptiveController::from_tolerances(
#     AdaptiveTolerances {
#         absolute: 1.0e-8,
#         relative: Dimensionless::from_base(1.0e-5),
#     },
#     StepScaleLimits {
#         safety: Dimensionless::from_base(0.9),
#         min: Dimensionless::from_base(0.2),
#         max: Dimensionless::from_base(5.0),
#     },
# )?;
# let mut current_time = Instant::new(Time::from_base(0.0))?;
# let mut step_size = StepSize::new(Time::from_base(1.0))?;
# let mut state = [1.0];
# let mut trial_state = [0.0];
# let mut defect = [0.0];
# let mut workspace = StepWorkspace::<f64, 7>::new(1)?;
# let system = Decay;

let mut remaining = 64_u32;
loop {
    remaining = remaining.checked_sub(1).ok_or("attempt limit reached")?;
    if current_time.advance(step_size)? <= current_time {
        return Err("step cannot advance the clock".into());
    }
    // Attempt a trial step
    let report = step_embedded_into(
        &system,
        DormandPrince,
        current_time,
        step_size,
        &state,
        EmbeddedOutputs::new(&mut trial_state, &mut defect),
        &mut workspace,
    )?;

    let estimated_error = defect[0].abs();

    // Assess
    let reference_scale = state[0].abs().max(1.0e-12);
    let assessment = controller.assess_embedded(
        DormandPrince,
        step_size,
        AdaptiveObservation {
            absolute_error: estimated_error,
            reference_scale,
        },
    )?;

    match assessment.decision() {
        StepDecision::Accept => {
            current_time = report.end();
            state.copy_from_slice(&trial_state);
            step_size = assessment.suggested_step();
            break;
        }
        StepDecision::Reject => {
            // Shrink and retry
            step_size = assessment.suggested_step();
            continue;
        }
        _ => return Err(UnsupportedDecision.into()),
    }
}
# assert!(current_time > Instant::new(Time::from_base(0.0))?);
# assert!(*step_size.as_time().as_base() > 0.0);
# Ok(())
# }
```

## Scalar Coverage

The controller uses Eunomia `FloatElement` and Aequitas time. The progress
check compares the actual typed steps after scaling. Low precision can
round a multiplier to one or erase a decrease near the smallest step.

## Non-Finite Handling

The controller rejects non-finite observations:

```rust
# extern crate aequitas;
# extern crate horae;
# use aequitas::systems::si::quantities::{Dimensionless, Time};
# use horae::adaptive::{AdaptiveController, AdaptiveObservation, AdaptiveTolerances, StepScaleLimits};
# use horae::time::StepSize;
# fn main() -> Result<(), Box<dyn core::error::Error>> {
# let controller = AdaptiveController::from_tolerances(
#     AdaptiveTolerances {
#         absolute: 1.0e-8,
#         relative: Dimensionless::from_base(1.0e-5),
#     },
#     StepScaleLimits {
#         safety: Dimensionless::from_base(0.9),
#         min: Dimensionless::from_base(0.2),
#         max: Dimensionless::from_base(5.0),
#     },
# )?;
# let overflow_controller = AdaptiveController::from_tolerances(
#     AdaptiveTolerances {
#         absolute: 1.0e-8,
#         relative: Dimensionless::from_base(f64::MAX),
#     },
#     StepScaleLimits {
#         safety: Dimensionless::from_base(0.9),
#         min: Dimensionless::from_base(0.2),
#         max: Dimensionless::from_base(5.0),
#     },
# )?;
# let step = StepSize::new(Time::from_base(0.1))?;

// NaN or infinite error
controller
    .assess::<4>(
        step,
        AdaptiveObservation {
            absolute_error: f64::NAN,
            reference_scale: 1.0,
        },
    )
    .expect_err("NaN observation"); // AdaptiveError::NonFiniteObservation

// Overflow in tolerance calculation
overflow_controller
    .assess::<4>(
        step,
        AdaptiveObservation {
            absolute_error: 1.0,
            reference_scale: 2.0,
        },
    )
    .expect_err("overflow"); // AdaptiveError::NonFiniteTolerance
# Ok(())
# }
```

Invalid method orders (0 or u32::MAX) are also rejected.
