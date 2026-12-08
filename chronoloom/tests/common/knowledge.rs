//! The three-valued oracle: what is known of each instant of a timeline that
//! may not have been observed everywhere.

use chronoloom::{ObservationTime, TimeIntervalEvent, TimeIntervalSequence};

use super::{bounds, span, InstantSet, DOMAIN_END, DOMAIN_START};

/// First instant the three-valued oracle knows anything about.
pub const CHECK_START: i64 = DOMAIN_START - 20;

/// First instant past the range the three-valued oracle knows about.
pub const CHECK_END: i64 = DOMAIN_END + 20;

/// What is known of one instant: active, inactive, or not observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Truth {
    /// Observed, and active.
    Active,
    /// Observed, and not active.
    Inactive,
    /// Not observed, so nothing is known.
    Unknown,
}

impl Truth {
    /// Whether the state is known: active or inactive.
    pub fn is_known(self) -> bool {
        self != Self::Unknown
    }

    /// The state for `active`, known.
    pub fn known(active: bool) -> Self {
        if active {
            Self::Active
        } else {
            Self::Inactive
        }
    }

    /// `rule` over both states where both are known, and unknown where either
    /// is not: an operation is observed where both operands are.
    pub fn where_both_known(self, other: Self, rule: impl Fn(bool, bool) -> bool) -> Self {
        if self.is_known() && other.is_known() {
            Self::known(rule(self == Self::Active, other == Self::Active))
        } else {
            Self::Unknown
        }
    }

    /// Negation: unknown stays unknown.
    pub fn not(self) -> Self {
        match self {
            Self::Active => Self::Inactive,
            Self::Inactive => Self::Active,
            Self::Unknown => Self::Unknown,
        }
    }
}

/// The instants observed and the instants active, over the range
/// [`CHECK_START`] to [`CHECK_END`].
///
/// Every operation is defined by the truth value of each instant, so none of
/// them restates the observation time formulas the library uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Knowledge {
    /// The instants whose state is known.
    pub observed: InstantSet,
    /// The instants known active, all of them observed.
    pub active: InstantSet,
}

impl Knowledge {
    /// What is known of `active` observed over `observed`, the active instants
    /// cut to what was observed.
    pub fn new(observed: InstantSet, active: &InstantSet) -> Self {
        Self {
            active: active.intersection(&observed),
            observed,
        }
    }

    /// The state of `instant`.
    pub fn state(&self, instant: i64) -> Truth {
        if self.active.contains(instant) {
            Truth::Active
        } else if self.observed.contains(instant) {
            Truth::Inactive
        } else {
            Truth::Unknown
        }
    }

    /// The knowledge whose instants are given by `state`.
    pub fn from_states(state: impl Fn(i64) -> Truth) -> Self {
        let mut observed = Vec::new();
        let mut active = Vec::new();
        for instant in CHECK_START..CHECK_END {
            match state(instant) {
                Truth::Active => {
                    observed.push(span(instant, instant + 1));
                    active.push(span(instant, instant + 1));
                }
                Truth::Inactive => observed.push(span(instant, instant + 1)),
                Truth::Unknown => {}
            }
        }
        Self {
            observed: InstantSet::from_spans(&observed),
            active: InstantSet::from_spans(&active),
        }
    }

    /// `rule` over the two states of each instant observed by both, unknown
    /// elsewhere.
    fn combine(&self, other: &Self, rule: impl Fn(bool, bool) -> bool) -> Self {
        Self::from_states(|instant| {
            self.state(instant)
                .where_both_known(other.state(instant), &rule)
        })
    }

    /// Union: either side active, where both are observed.
    pub fn union(&self, other: &Self) -> Self {
        self.combine(other, |left, right| left || right)
    }

    /// Intersection: both sides active, where both are observed.
    pub fn intersection(&self, other: &Self) -> Self {
        self.combine(other, |left, right| left && right)
    }

    /// Difference: this side active and the other not, where both are
    /// observed.
    pub fn difference(&self, other: &Self) -> Self {
        self.combine(other, |left, right| left && !right)
    }

    /// Symmetric difference: exactly one side active, where both are observed.
    pub fn symmetric_difference(&self, other: &Self) -> Self {
        self.combine(other, |left, right| left != right)
    }

    /// Complement, as negation.
    pub fn complement(&self) -> Self {
        Self::from_states(|instant| self.state(instant).not())
    }

    /// The transform, decided from the window of instants each result instant
    /// reads, `[u - max(alpha, beta), u - min(alpha, beta)]`.
    ///
    /// An instant is observed when its whole window is. A widening transform
    /// (`alpha <= beta`) is active there when the window holds an active
    /// instant, and a narrowing one when all of the window is active. Instants
    /// past the range are unknown.
    pub fn transform(&self, alpha: i64, beta: i64) -> Self {
        let (low, high) = (alpha.min(beta), alpha.max(beta));
        let widening = alpha <= beta;
        Self::from_states(|instant| {
            let window: Vec<Truth> = ((instant - high)..=(instant - low))
                .map(|read| {
                    if (CHECK_START..CHECK_END).contains(&read) {
                        self.state(read)
                    } else {
                        Truth::Unknown
                    }
                })
                .collect();
            if !window.iter().all(|state| state.is_known()) {
                Truth::Unknown
            } else if widening {
                Truth::known(window.contains(&Truth::Active))
            } else {
                Truth::known(window.iter().all(|&state| state == Truth::Active))
            }
        })
    }
}

/// Check `timeline` against `expected`: the same active spans, and the same
/// instants observed, on every instant the oracle can decide.
pub fn assert_knows(timeline: &TimeIntervalSequence, expected: &Knowledge, context: &str) {
    // The observation time of everything reaches past the range the oracle knows about.
    let within_range: Vec<(i64, i64)> = bounds(timeline)
        .into_iter()
        .map(|(start, end)| (start.max(CHECK_START), end.min(CHECK_END)))
        .filter(|(start, end)| start < end)
        .collect();
    assert_eq!(
        within_range,
        expected.active.to_spans(),
        "active spans, {context}"
    );
    // Far enough inside the range that a window never reaches past it.
    for instant in (CHECK_START + 12)..(CHECK_END - 12) {
        assert_eq!(
            timeline.is_observed(instant),
            expected.state(instant) != Truth::Unknown,
            "is_observed({instant}), {context}"
        );
        if timeline.contains(instant) {
            assert!(
                timeline.is_observed(instant),
                "active but unobserved at {instant}, {context}"
            );
        }
    }
}

/// The oracle's observed set for `observation_time`, within the checked range.
pub fn observed_instants(observation_time: Option<ObservationTime>) -> InstantSet {
    let range = span(CHECK_START, CHECK_END);
    let inside: Vec<TimeIntervalEvent<()>> = observation_time
        .and_then(|observed| span(observed.start(), observed.end()).intersection(&range))
        .into_iter()
        .collect();
    InstantSet::from_spans(&inside)
}
