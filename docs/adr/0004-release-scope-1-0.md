# ADR 0004: Horae release scope for 1.0

- Status: Accepted
- Date: 2026-11-09
- Revised: 2026-12-04, planned versions M-coherence 0.2.3 to 0.5.0 and
  M-stability 0.3.0 to 0.6.0: successive minors above the latest tag `v0.4.0`
  and the manifest `0.4.0`, so a 0.x break (a new minor) fits M-coherence.
- Revised: 2026-12-04, exit checks (horae#160): each exit is now one feature
  and one named example or test that fails without it. Removed from the exits:
  four backlog item references and five whole-package cargo gates
  (M-coherence); "full provider gates" and the provider-pin and
  contract-currency clauses (M-stability). Moved to standing lines: no open
  correctness item, the SemVer gate and README and book currency. Added:
  per-block conformance counts, installed-state rows, the publish dry run and
  the example and book builds. Planned versions now bind `horae-time`.
  Evidence: the Atlas conformance report for horae counted one unscoped exit
  and three unbound versions before the change and none after it.
- Class: `[arch]` `[minor]`

## Context

The repository ships two crates. `horae-time` holds typed simulation time and
integration policy (latest release tag `v0.4.0`, manifest 0.4.0).
`horae-civil-time` holds civil dates and UTC timestamps (manifest 0.1.0, no
release tag). Stack policy asks for a ladder whose milestones are capabilities
a user exercises end to end. Each exit must be a named runnable check that
fails without its feature. The first ladder's exits named backlog items and
whole-package gates. Any outcome of an item satisfies "resolved", and a whole
gate fails for unrelated reasons, so neither showed a feature.

## Decision

Horae 1.0 is `horae-time` 1.0.0. With it a consumer can:

- march an ordinary differential equation through scheduled events with
  adaptive, subcycled and implicit steps;
- recover from failed steps without a corrupted output slice;
- reproduce each explicit method's declared order of accuracy.

`backlog/milestones.md` orders the work, and its planned versions bind
`horae-time`:

- **M-coherence** (horae-time 0.5.0): one checked march crosses every seam:
  typed time, adaptive embedded steps clipped to scheduled events, a
  subcycled macro step and an implicit stiff step.
- **M-stability** (horae-time 0.6.0): a failed step leaves the caller's output
  untouched, and the march recovers and finishes.
- **M-1.0** (horae-time 1.0.0): step refinement reproduces each explicit
  method's declared order from the 1.0 crate. Release stays authority-gated.

### Capability areas

| Area | Crate | State | Check |
| --- | --- | --- | --- |
| Typed instants and step sizes with overflow-checked advance | horae-time | delivered | `scheduled_march`, `failed_step_recovery` |
| Explicit system seam (`ExplicitSystem`) | horae-time | delivered | all three examples |
| Fixed-step Euler, midpoint and RK4 with caller-owned workspaces | horae-time | delivered | `scheduled_march`, `declared_order` |
| Embedded Dormand–Prince 5(4) error estimate | horae-time | delivered | `scheduled_march` |
| Adaptive step control | horae-time | delivered | `scheduled_march` |
| Event schedules and no-overstep clipping | horae-time | delivered | `scheduled_march` |
| Subcycle-ratio plans | horae-time | delivered | `scheduled_march` |
| Implicit backward Euler and `ImplicitSystem` (ADR 0002, Proposed) | horae-time | delivered | `scheduled_march` |
| Scalar and quantity provider boundary (ADR 0003, Proposed) | horae-time | delivered | `provider_boundary` |
| Output contract of a failed step | horae-time | in scope | M-stability exits |
| Order of accuracy reproducible by a user | horae-time | in scope | `declared_order` |
| Gregorian dates, UTC timestamps, RFC 3339, clock and Serde (ADR 0006, Proposed) | horae-civil-time | delivered | `contracts` tests |

`horae-civil-time` is outside this ladder's versions until a recorded decision
versions it independently.

### Non-goals for 1.0

- Equations, spatial discretization, stability or CFL criteria, coupling
  invocation, arrays, task scheduling and device execution (README; ADR 0001).
- Dense output and device-resident stage storage (ADR 0001, Consequences).
- A Jacobian-free (Krylov) implicit solver (ADR 0002, Alternatives).
- Carrying the first-same-as-last derivative between steps. The book records
  the property, and the step API takes no carried stage.
- A march driver owned by Horae: the stepping loop stays with the consumer.
- DICOM value formats, which RITK keeps (ADR 0006).

## Alternatives

- Keep item references and whole-package gates as exits. Rejected: neither
  fails exactly when a feature is missing.
- Reuse the two existing examples as exits. Rejected: both exit 0 at the
  ladder's commit without any open milestone's feature, and one asserts
  nothing.
- Close milestones while correctness items stay open. Rejected: every block's
  standing line requires none open.
- Leave planning implicit in backlog prose. Rejected: stack policy requires
  runnable milestone exit checks.

## Consequences

- Open backlog items carry `milestone:` assignments aligned to the ladder.
  Feature items name the exit check they serve.
- A milestone closes only when its exits and standing conditions pass on a
  fetched default commit. Publication and release remain authority-gated.
- This ADR is rewritten in place as scope evidence changes.
