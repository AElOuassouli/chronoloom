# Model

1. **Time.** $T = \mathbb{Z}$ (64-bit: a shift past that range is an error): instants are
   integer ticks, in a unit the caller chooses; the library compares, shifts and subtracts them.
2. **Point event.** $(t, v)$ with $t \in T$ and $v \in V_\tau$, for a dtype
   $\tau \in \{\text{bool}, \text{integer}, \text{float}, \text{text}\}$.
3. **Interval.** $[s, e) = \{t \in T : s \le t < e\}$ with $s < e$: half-open, so
   $[0, 5)$ and $[5, 9)$ share no instant. An interval opened at $s$ and not closed yet has no known end: it is
   active from $s$ over the maximal interval holding $s$ of the observed extent $O$ once opening has cut it
   (definition 6 describes the cut), and unknown after it.
4. **Point sequence.** A label $\ell$, an optional unit for its values, a dtype $\tau$, and
   point events of dtype $\tau$ ordered by $t$; events at one instant keep their arrival order.
5. **Timeline.** One state over time: the set $A \subseteq T$ of instants where it is active,
   stored as disjoint, non-touching intervals — touching or overlapping intervals merge.
6. **Observed extent.** $O \subseteq T$, the instants a sequence was observed over, with
   $A \subseteq O$; $O$ is all of $T$ unless set, and recorded events extend it. Opening an interval at $s$
   cuts $O$ after the maximal interval of $O$ that holds $s$, since the interval may have ended in a later
   gap; $O = T$ makes no claim about the future and is cut after $s$, so the open interval is known at $s$
   only. At $t$ a timeline is *active* if $t \in A$, *inactive* if $t \in O \setminus A$, and
   *unknown* if $t \notin O$: every instant is in exactly one of the three states.
7. **Algebra.** Union, intersection, difference, symmetric difference and complement
   $\neg A = O \setminus A$, evaluated in three-valued (Kleene) logic: a union is active wherever either operand
   is known active. The transform $A[\alpha, \beta]$ maps every maximal interval $[s, e)$ of $A$ to
   $[s + \alpha, e + \beta)$, then merges or drops what that makes touch or vanish. With the window
   $W_t = \{u \in T : t - \max(\alpha, \beta) \le u \le t - \min(\alpha, \beta)\}$, closed at both ends,
   widening ($\alpha \le \beta$) is active at $t$ where $A$ is active somewhere in $W_t$, and known
   where $W_t$ holds an active instant or lies wholly inside $O$; narrowing ($\alpha > \beta$) is active
   where $A$ is active throughout $W_t$, and known where $W_t$ is wholly active or holds a known-inactive
   instant. These are dilation and erosion and, for non-negative shifts, the bounded *once* and
   *historically* of metric temporal logic, in strong Kleene logic, which here agrees with every
   completion of the unknown instants.
8. **Stream system.** A finite map from labels to sequences, each label unique; its sequences
   may differ in shape (points or timeline), dtype and unit. A batch of events across sequences is recorded all
   or nothing.
