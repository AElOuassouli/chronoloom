# Time and events

## 1. Time

$T = \mathbb{Z}$ (64-bit: a shift past that range is an error): instants are
integer ticks, in a unit the caller chooses; the library compares, shifts and subtracts them.

## 2. Point event

$(t, v)$ with $t \in T$ and $v \in V_\tau$, for a dtype
$\tau \in \{\text{bool}, \text{integer}, \text{float}, \text{text}\}$.

## 3. Interval

$[s, e) = \{t \in T : s \le t < e\}$ with $s < e$: half-open, so
$[0, 5)$ and $[5, 9)$ share no instant. An interval opened at $s$ and not closed yet has no known end: it is
active from $s$ over the maximal interval holding $s$ of the observed extent $O$ once opening has cut it
([definition 6](observed-extent.md) describes the cut), and unknown after it.
