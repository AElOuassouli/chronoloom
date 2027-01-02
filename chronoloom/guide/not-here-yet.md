# Not here yet

What is open:

- Two intervals intersect and unite, and nothing more: there are no Allen
  relations (before, meets, overlaps and so on) between them.
- An expression has nine operators, `=`, `<`, `>`, `¬`, `∧`, `∨`, `shift`,
  `transform` and `state_active_between`, and no operator is derived: the
  comparisons beyond `=`, `<` and `>` (`less_or_equal`, `greater_or_equal`,
  `not_equals`, `within`, `is_in`) are builders that expand into the value and
  set operators. Nothing reads the written notation back into an expression.
- Points become intervals only from a start to the next end, with
  `state_active_between`, which drops a span never closed. Nothing gives the
  instants where points occur as intervals, holds a value until the next
  point, or turns intervals into points.
- `¬` takes intervals only. `∧` and `∨` over points refuse an instant holding
  two or more values (`EvaluationError::SeveralValues`): points holding a set
  of values are not implemented. So the builders refuse a point sequence
  holding two different values at one instant, even when both satisfy the
  comparison (`6.0` and `8.0` for `within(5.0, 10.0)`), where `>` alone keeps
  both. A value operator compares only with a constant of the dtype of its
  points (an integer is not compared with a float).
- A point sequence is a multiset of samples for the value operators (every
  sample is kept, equal duplicates at one instant included) and a set for `∧`
  and `∨` (one point per instant): so the builders other than `is_in` of one
  value deduplicate, and `X ∨ X` can differ from `X`.
- The operators of an expression are two-valued: they ignore the observation
  time, so nothing in their result is unknown (it is observed over the whole
  range), and they refuse an interval sequence with an open span. So a derived
  stream is labelled observed over the system's observation time, even where
  its expression read instants outside it or a `state_active_between` span is
  still open; there it reads as inactive, not unknown: propagating what is
  unknown through the operators is not implemented. A subexpression
  written twice in a graph is evaluated twice.
- A `Unit` is one of `Seconds` and `Milliseconds`, and only names the unit:
  nothing converts values between units or prints a value with its unit.
- `StreamSystem::derive` evaluates expressions once over the data a
  `StreamSystem` holds and inserts their results: nothing is re-evaluated as
  data arrives, in either mode, so there is no live processing and no
  incremental evaluation.
- Data is stored outside memory only as Parquet files, one per stream, with the
  `parquet` feature. An existing file, or a folder that is not empty, is never
  added to, and a Parquet file without the description `chronoloom` writes in
  its metadata is not read. Every file of a folder is open at once, so the
  operating system's limit on open files bounds the streams a folder holds.
- A point sequence of a system carries `bool`, `i64`, `f64` or `String`
  values only: no values of a type of your own, and no records of named fields.
- Sequences have `range`, `nearest`, `slice` and `contains`, and no further
  queries such as the gaps or the coverage of an interval sequence. The
  three-valued set methods (`union`, `intersection`, `complement` and the
  others) are defined for `TimeIntervalSequence` only: points combine only
  through the two-valued `∧` and `∨` of an expression.
- The complement of an open span, inactive until an end that is not known yet,
  is closed, known up to the end of the observation time: nested negations of an open
  interval sequence lose that it is ongoing.
- An observation time is one span: a sensor silent between two observed stretches
  cannot be stated, and the instants between them read as known inactive.
- The logic is weak Kleene (Bochvar's), not strong Kleene: an operation is
  unknown wherever an operand is, so laws that need one side only fail.
  `a ∨ ¬a` is not `⊤`, `a ∨ (a ∧ b)` is not `a` (it is observed over where
  both `a` and `b` are), and `⊤ ∨ x` is not `⊤`. What weak Kleene calls known,
  strong Kleene knows too, with the same value, so every known instant is
  right and only some are left unknown. One span cannot hold what strong
  Kleene knows: it knows `a ∨ b` wherever either operand is known active,
  which can be several stretches with gaps between them.
- Openness of a derived interval sequence is decided operation by operation, so two
  interval sequences derived differently, with the same spans and observation time, may
  differ in it.

## Modes

A `StreamSystem` is in a mode, a `DatasetMode`: `Batch` (a dataset held whole)
or `Live` (data still arriving). `StreamSystem::batch()` and
`StreamSystem::live()` make an empty system in either, and `set_mode` switches
it. Live mode is a placeholder for now: it behaves exactly as batch mode.
