# Partitioned and staggered systems

Horae does not store field arrays or compute spatial operators. A field owner
implements the two subflows and controls its own storage and stability
criteria. The generic step functions dispatch statically and allocate nothing.

| Entry point | Input state | Output state | Source contract |
|---|---|---|---|
| `staggered_step` | Primal at t; dual at t − h/2 | Primal at t + h; dual at t + h/2 | Autonomous kick then drift; caller owns the clock. |
| `StaggeredTimes::advance_prescribed` | Same staggered state at this window's input times | Same staggered state at this window's output times | Kick receives t; drift receives t + h/2. The owner integrates its prescribed source. |
| `verlet_step` | Both fields at t | Both fields at t + h | Reversible autonomous kick–drift–kick. |
| `yoshida4_step` (`Yoshida4Step` for reuse) | Both fields at t | Both fields at t + h | Reversible autonomous composition only; some stages run backward. |

## Prescribed inputs

Initialize the clock with the starting primal `Instant` and a validated positive
`StepSize`. Prepare caller-owned fields at the two input times; a field supplied
at integer time is not automatically shifted to a half-step. To schedule the
next pair, use `next_window` on the existing clock. Re-anchoring from a rounded
endpoint may shift the reported time of a field you already stored. Both
subflows receive the original step width, not the subtraction of rounded
absolute timestamps. If the clock reports an unrepresentable time, do not step
using fabricated times.

A stage error is not transactional: state may already have changed. Restore
the fields and any mutable solver state before retrying. Changing the step
requires an explicit consumer-owned way to recenter or restart the two fields.

## Reversible compositions

Do not call a time-dependent source or an irreversible damping update inside
signed Yoshida stages. The marker trait asserts exact reversible autonomous
subflows, not merely the ability to multiply an update by a negative number.
If a domain needs a driven or dissipative scheme, it must define and verify
its own coupling rule and order; Horae does not add an injection outside the
composition or promise that such a split retains fourth-order accuracy.
