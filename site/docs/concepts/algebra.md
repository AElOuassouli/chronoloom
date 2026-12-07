# Algebra

## Operations

A sequence of intervals stands for the set of instants its intervals cover, and two of them combine with the set
operations, each giving a new sequence of intervals:

- the union $A \cup B$ holds the instants in either;
- the intersection $A \cap B$ holds the instants in both;
- the difference $A \setminus B$ holds the instants in $A$ and not in $B$;
- the symmetric difference $A \mathbin{\triangle} B$ holds the instants in exactly one of them.

The details are given in the guide: the [set algebra](../guide/sequences.md#set-algebra) of sequences, and
[what was observed](../guide/what-was-observed.md), for what the operations give where a sequence was not
observed.

## On time points

Read instant by instant, the operations act on sets of time points. With $A = \{2, 3, 7\}$ and $B = \{3, 5\}$,
held as the sequences of intervals $[2, 4), [7, 8)$ and $[3, 4), [5, 6)$:

- $A \cup B = \{2, 3, 5, 7\}$;
- $A \cap B = \{3\}$;
- $A \setminus B = \{2, 7\}$;
- $A \mathbin{\triangle} B = \{2, 5, 7\}$.

## On intervals

With $A = [0, 6)$ and $B = [4, 10)$:

- $A \cup B = [0, 10)$;
- $A \cap B = [4, 6)$;
- $A \setminus B = [0, 4)$;
- $A \mathbin{\triangle} B = [0, 4), [6, 10)$.
