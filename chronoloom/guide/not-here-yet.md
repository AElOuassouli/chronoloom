# Not here yet

What is open:

- Two intervals intersect and unite, and nothing more: there are no Allen
  relations (before, meets, overlaps and so on) between them.
- A `Unit` is one of `Seconds` and `Milliseconds`, and only names the unit:
  nothing converts values between units or prints a value with its unit.
- A `StreamSystem` runs no processors: each is evaluated once over the data
  the system holds, with `Processor::evaluate`, and its output inserted by
  hand. Nothing is re-evaluated as data arrives, in either mode: there is no
  live processing and no incremental evaluation.
- A point sequence of a system carries `bool`, `i64`, `f64` or `String`
  values only: no values of a type of your own, and no records of named fields.
- No formula reads a sampled value as holding until the next sample: a
  threshold or a range over a temperature is read at the samples' instants
  (`Occurs`, `Between`), not as a state between them.
- Sequences have `range`, `nearest`, `slice` and `contains`, and no further
  queries such as the gaps or the coverage of a timeline, and the set algebra
  is defined for `TimeIntervalSequence` only, not for `TimePointSequence`.
- The complement of an open span, inactive until an end that is not known yet,
  is closed, known up to the end of the observation time: nested negations of an open
  timeline lose that it is ongoing.
- An observation time is one span: a sensor silent between two observed stretches
  cannot be stated, and the instants between them read as known inactive. A
  set operation is observed only where both operands are, so what one side
  alone saw is lost.
- The logic is weak Kleene (Bochvar's), not strong Kleene: an operation is
  unknown wherever an operand is, so laws that need one side only fail.
  `a ∨ ¬a` is not `⊤`, `a ∨ (a ∧ b)` is not `a` (it is observed over where
  both `a` and `b` are), and `⊤ ∨ x` is not `⊤`. What weak Kleene calls known,
  strong Kleene knows too, with the same value, so every known instant is
  right and only some are left unknown. Strong Kleene would need an
  observation time made of several spans.
- Openness of a derived timeline is decided operation by operation, so two
  formulas with the same spans and observation time may differ in it, and
  `conjunctive_normal_form` may change it.

## Modes

A `StreamSystem` is in a mode, a `DatasetMode`: `Batch` (a dataset held whole)
or `Live` (data still arriving). `StreamSystem::batch()` and
`StreamSystem::live()` make an empty system in either, and `set_mode` switches
it. Live mode is a placeholder for now: it behaves exactly as batch mode.
