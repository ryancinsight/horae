# Changelog

## 0.10.4 — Unreleased

### Fixed

- [patch] Use Mnemosyne Core with the application allocator on bare metal
  and Mnemosyne Memory on hosted targets, including minimal feature builds.
- [patch] #198 StepWorkspace and ImplicitWorkspace own Mnemosyne regions for stages, state, residuals and Jacobians. Invalid byte extents return CapacityOverflow before allocation.

All notable changes to Horae are documented in this file.

## [0.9.0] - Unreleased

### Breaking

- [major] Select Aequitas 0.12 for public time and dimensionless quantities,
  with Eunomia 0.13.6 for scalar traits. Consumers must select the matching
  nominal quantity identity; no numeric conversion bridge is introduced.
  The civil-time test-only dependency follows the same Aequitas line.

### Fixed

- Preserve representable stage and output increments for binary32 and
  binary64 explicit Runge–Kutta steps whose weighted durations underflow.
  Stage clocks and reduced-precision formats are unchanged.
- Preserve representable stage states of explicit Runge–Kutta steps so long
  that a tableau weight carries `step * weight` out of the scalar's range.
  Dormand–Prince stage five turned such a step into NaN. Every step whose
  weighted durations are finite keeps its result bit for bit
  ([#185](https://github.com/ryancinsight/horae/issues/185)).
- `EventSchedule::clip_step` returns the proposed step unchanged when the
  proposed endpoint rounds onto the event. It returned the difference of the
  two instants, a different duration, with `was_shortened() == false`
  ([#186](https://github.com/ryancinsight/horae/issues/186)).

### Changed

- `step_into` and `step_embedded_into` have less overhead, with every result
  unchanged bit for bit. An embedded Dormand–Prince step takes about half its
  former time for one to three variables and about two thirds for longer
  states on a target without a hardware fused multiply-add. RK4 gains with and
  without one. The step code for one, two and three variables is compiled
  separately, so binaries grow. The benchmark `embedded_step` compares the
  steps with hand-written loops.

## [0.8.0] - 2026-12-17

### Breaking

- [major] `AdaptiveController::assess` takes an `AdaptiveObservation`
  (`absolute_error`, `reference_scale`) instead of two positional scalars.
  Build a controller with `from_tolerances(AdaptiveTolerances, StepScaleLimits)`.
  The relative tolerance, safety factor, and scale limits are
  `aequitas::systems::si::quantities::Dimensionless<T>`. The absolute
  tolerance and both observation fields stay in the caller-owned state's
  units: the state slice mixes component units, so they are not a single
  `Quantity<T, D>`. Positional `AdaptiveController::new` still compiles and
  is deprecated.
- [major] `step_implicit_into` takes `ResidualTolerance<T>`, the absolute
  Newton residual in state units. Pass `ResidualTolerance::absolute(value)`.

### Changed

- [patch] horae-civil-time clock decomposition uses named integer counts
  (seconds per minute, hour, and day; nanoseconds per second, millisecond,
  and microsecond). Parsing, formatting, and the represented timestamps are
  unchanged. `UtcTimestamp` still stores a raw Unix second and a raw
  nanosecond count until aequitas has an epoch-relative instant and a
  `Nanosecond` unit
  ([aequitas#248](https://github.com/ryancinsight/aequitas/issues/248)).
  The package version stays 0.1.0.

## [0.7.0] - 2026-12-16

### Breaking

- [major] Adaptive controllers now reject a minimum scale of one. Choose a
  representable value strictly between zero and one. A rejected step that
  rounds back to its input now returns `AdaptiveError::NoRetryProgress`.
- [major] `Instant::advance` returns `TimeError::NoProgress` when a positive
  step cannot advance the represented clock. Explicit, embedded and implicit
  steppers return the error before evaluating the system or writing outputs.
  Event clipping propagates the same error. Use a closer time origin or a
  wider scalar before retrying at that instant.

## [0.6.0] - 2026-12-14

### Breaking

- [major] Use Aequitas 0.11 for all public time quantities, and Eunomia 0.13
  for scalar traits. Callers must adopt the same Aequitas and Eunomia
  versions when passing typed time; keeping Aequitas 0.8 or Eunomia 0.12
  alongside them does not make the Rust types interchangeable. Horae's own
  source, numerics and tests are unchanged by the move. The test-only
  Mnemosyne dependency moves to 0.11.

## [0.5.0] - 2026-12-11

### Breaking

- [major] Use Aequitas 0.8 for all public time quantities, and Eunomia 0.12.2
  for scalar traits. Callers must adopt the same Aequitas version when passing
  typed time; keeping Aequitas 0.5 alongside it does not make the two Rust
  types interchangeable.

## [0.4.0] - 2026-11-20

### Breaking

- [major] Upgrade the public Aequitas provider from 0.4 to 0.5.
  Pass the Aequitas 0.5 time quantities to StepSize and Instant.
  See [ADR 0005](docs/adr/0005-registry-provider-release.md).

## [0.3.0] - 2026-11-20

### Breaking

- [major] Release the previous public quantity boundary against Aequitas 0.4.

## Unreleased

### Added

- [minor] Add a checked, fixed-step source clock for prescribed staggered
  updates. Each kick and drift receives its collocated midpoint and the
  same original typed step width; forcing remains outside reversible
  Verlet and Yoshida composition.

- [minor] Add horae-civil-time 0.1.0 for Gregorian date validation, UTC
  timestamps, and RFC 3339 records. The new package offers independent clock
  and serialization features.


### Changed

- [patch] The Eunomia requirement widens to `>=0.10.0, <0.13.0`, admitting the published Eunomia 0.12 provider line while retaining the 0.10 and 0.11 lines. No numeric, dimensional or API behavior changes.


### Fixed

- [patch] Reject nonfinite implicit residuals with the existing
  `SolveError::NonConvergence` instead of allowing NaN components to disappear
  from the infinity-norm reduction and falsely certify convergence. Finite
  residual arithmetic, dense solving, tolerance policy and the Newton bound
  remain unchanged.
- [patch] Test the iterate left by the sixteenth Newton correction of
  `step_implicit_into` against the tolerance and the rounding floor. A step
  that meets both only there returns `Ok` where it returned
  `NonConvergence`. A step that spends the whole correction budget makes one
  more `evaluate` call, and a system that fails there yields
  `ImplicitStepError::System` where the step ended in `NonConvergence`.

## [0.2.2] - Unreleased

### Changed

- [patch] Admit Aequitas>=0.3,<0.5 and Eunomia>=0.10,<0.12,preserving current-provider support and all Rust
  implementation/test/feature bytes. Current canonical lock and real typed
  current/future consumer probes verify the bridge; final provider ordering,
  exact-head review and hosted/publication gates remain required.

## [0.2.1] - Unreleased

### Fixed

- Return `AdaptiveError::InvalidOrder` for unsupported const orders including
  `usize::MAX`, avoiding associated-constant overflow during compilation.
  Preserve the existing `1..u32::MAX` supported range, valid-order results,
  and nonfinite-observation precedence; correct the error text's upper bound.

### Acceptance hold

The reviewed 0.2.0 provider tree integrates through PR #101 at
[accepted main](https://github.com/ryancinsight/horae/commit/ab42e5707a3b9a3cc080cfbbb8aa8e36bd4fc56f); first publication is still pending.
This separate next-patch draft must not merge or publish until the exact reviewed
0.2.0 source is accepted on the registry and this changed head receives renewed
checks and independent review. No registry upload, tag or credentials change
forms part of this rebase.

## [0.2.0] - Unreleased

### Breaking

- Version the public provider boundary as Horae 0.2.0: `Time<T>` uses
  Aequitas 0.3 and generic scalar bounds use Eunomia 0.10. Existing consumers
  must align their provider identities. ADR 0003 records the externally
  reproduced quantity-type and generic-bound failures; arithmetic is unchanged.

### Fixed

- Admit current Mnemosyne 0.10 in the versioned dev dependency so fresh
  repository resolution no longer depends on an obsolete provider lock.
  Retain the runtime provider updates from #99 and advance required transitive
  provider pins to their current defaults without changing registry records.


### Changed

- Refresh the Pages caller to the current Atlas reusable workflow revision;
  retain the existing package-staged executable book gate. Exact hosted CI,
  mdBook, and Pages deployment runs pass at merged default `c2e7766`; live
  Pages returns HTTP 200.

- Qualify event endpoint reconstruction with the Sterbenz exact-subtraction
  condition and document `EventClip::event()` as the authoritative boundary;
  add a large-magnitude regression case.
- Replace the unconditional subcycle parent/child bit-identity claim with the
  derived `gamma_4` rounding bound for the ratio-three `f64` contract.
- Document and pin the `EventSchedule` boundary semantics: `next_after`
  skips events equal to the start instant (duplicate notifications cannot
  cause a zero-length step or re-trigger), and `clip_step` reports an event at
  or before the proposed endpoint — otherwise the original step is returned
  unchanged with no event. A value-semantic test
  covers the duplicate-skips, no-clip-without-crossing, and empty-schedule
  cases.
- Align the direct Eunomia scalar dependency with Aequitas on the canonical
  `0.8.0` Git source, eliminating duplicate scalar type identities.
- Force scalar `Mul<T>` dispatch in `StepSize::scaled` to disambiguate the
  `Quantity × Quantity` and `Quantity × T` impl paths; the multiplicative impl
  captured inference when both eunomia surfaces were in scope, producing a
  `Quantity<T, _>` mismatch at `Self::new` (`step_size.rs:54`).

### Added

- Dormand--Prince fifth/fourth-order embedded stepping with a caller-owned
  local-error estimate and seven-stage workspace reuse.
- A generic adaptive-policy contract test for `f32`, covering mixed-tolerance
  acceptance/rejection and non-finite observations alongside the existing
  `f64` boundary suite; this pins both supported real scalar monomorphizations.
- Typed finite instants and positive step sizes over Aequitas time.
- Slice-based explicit-system evaluation with associated errors.
- Const-generic Euler, midpoint, and RK4 tableaus with reusable workspaces.
- Allocation-free fixed-step and adaptive reports.
- Borrowed event scheduling with authoritative event-boundary clipping.
- Zero-sized const-generic subcycle-ratio plans.
