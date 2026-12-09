//! The arithmetic the covered total is kept with. Putting spans into canonical
//! form is shared with the primitives, in `primitives::interval::spans`.

use crate::primitives::TimeIntervalEvent;

/// Both of these are unreachable rather than unlikely — see [`span_ticks`] for
/// why the sum always fits, and the field doc on `active_duration` for why it
/// always accounts for exactly the spans present. They exist so a bug in that
/// bookkeeping surfaces here instead of as a silently wrong total.
pub(super) const OVERFLOW: &str =
    "covered ticks always fit in u64: spans are disjoint and bounded by i64";
pub(super) const UNDERFLOW: &str = "active_duration always accounts for every span present";

/// The ticks a span covers, exactly.
///
/// [`TimeIntervalEvent::duration`] saturates at [`i64::MAX`] to stay in `i64`,
/// which a running total must not do. A half-open span inside `i64` is at most
/// `i64::MAX - i64::MIN` ticks wide — exactly [`u64::MAX`] — so `u64` holds
/// every one of them, and the widest span reports its true width rather than a
/// clamped one.
pub(super) fn span_ticks(span: &TimeIntervalEvent<()>) -> u64 {
    let (start, end) = span.bounds();

    // Via `i128` because the difference can exceed `i64`; the subtraction
    // cannot be negative, since an interval always ends after it starts.
    u64::try_from(i128::from(end) - i128::from(start)).expect("a span always ends after it starts")
}
