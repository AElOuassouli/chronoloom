# Sequences

## Sequence

A sequence is a series of events ordered by time, all with the same primitive: all time points, or all intervals.
It has a label, a name that says what it records, such as `temperature` or `door_open`.

## Time points

The time points of a sequence carry values of one type, and the sequence keeps them in time order however they
arrive: $(t_1, v_1), (t_2, v_2), \dots$ with $t_1 \le t_2 \le \dots$. Several time points may share an
instant; they keep the order they were added in.

## Intervals

The intervals of a sequence carry no value: they say when what the label names holds, such as when the door was
open. The sequence keeps them in time order, and intervals that overlap or touch merge into one, so $[0, 5)$ and
$[5, 9)$ become $[0, 9)$.
