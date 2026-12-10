# Sequences

## Sequence

A sequence is a series of events ordered by time that share one time primitive (all time points, or all
intervals) and one value type, under one label. Its label says what it records, such as the temperature or "door
open", and is its identity.

## Time points

The time points of a sequence carry values of one type, and the sequence keeps them in time order however they
arrive: $(t_1, v_1), (t_2, v_2), \dots$ with $t_1 \le t_2 \le \dots$. Several time points may share an
instant; they keep the order they were added in.

## Intervals

In a sequence of intervals, each interval means that the state the sequence records, named by its label, is active
over it: its value is true, such as "door open" during the time the door was open. Since every interval carries
that same value, it is implicit and not stored. The sequence keeps its intervals in time order, and intervals that
overlap or touch merge into one, so $[0, 5)$ and $[5, 9)$ become $[0, 9)$.

A sequence of intervals, one state over time, is what the guide and the home page call a *timeline*.
