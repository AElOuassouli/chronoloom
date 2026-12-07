# Sequences and timelines

## 4. Point sequence

A label $\ell$, an optional unit for its values, a dtype $\tau$, and
point events of dtype $\tau$ ordered by $t$; events at one instant keep their arrival order.

## 5. Timeline

One state over time: the set $A \subseteq T$ of instants where it is active,
stored as disjoint, non-touching intervals — touching or overlapping intervals merge.
