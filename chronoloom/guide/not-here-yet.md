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
- Sequences have `range`, `nearest`, `slice` and `contains`, and no further
  queries such as the gaps or the coverage of a timeline, and the set algebra
  is defined for `TimeIntervalSequence` only, not for `TimePointSequence`.
- The complement of an open span, inactive until an end that is not known yet,
  is closed, known up to the end of the extent: nested negations of an open
  timeline lose that it is ongoing.
- A start forgets the runs of the extent after its own, so a timeline fed a
  start and an end across a gap of an extent set beforehand (`with_observed`,
  `observe`), is not `Between` over the same points: over
  `[0, 20) ∪ [30, 60)`, a start at 10 and an end at 40 give `[10, 40)`
  observed over `[0, 40)`, the gap active and `[40, 60)` unknown, where
  `Between` gives `[10, 20) ∪ [30, 40)` with the gap unknown and `[40, 60)`
  inactive.
- Openness of a derived timeline is decided operation by operation, so two
  formulas with the same spans and extent may differ in it, and
  `conjunctive_normal_form` may change it.

## Modes

A `StreamSystem` is in a mode, a `DatasetMode`: `Batch` (a dataset held whole)
or `Live` (data still arriving). `StreamSystem::batch()` and
`StreamSystem::live()` make an empty system in either, and `set_mode` switches
it. Live mode is a placeholder for now: it behaves exactly as batch mode.
