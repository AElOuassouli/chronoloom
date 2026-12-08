//! A window of the domain moved to one end of the timestamp range, so that
//! properties can draw bounds next to `i64::MIN` and `i64::MAX` and still be
//! checked against the instant-set oracle.
//!
//! The oracle works on offsets inside the domain, where its sets stay small;
//! the window places offset `0` at its base. At the start of the range the
//! base is `i64::MIN`, and at the end it is `i64::MAX - DOMAIN_END`, so the
//! domain's last bound is `i64::MAX` itself. Expected bounds are computed in
//! `i128`, where nothing overflows, and only then compared with the range.

use chronoloom::TimeIntervalEvent;

use super::{span, spans, InstantSet, Random, DOMAIN_END, DOMAIN_START};

/// How far the oracle's "without end" reaches past a window that touches a
/// limit of the range: far beyond any small shift a property draws.
pub const WITHOUT_END: i64 = 32;

/// The domain, moved to one end of the timestamp range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// Offset `0` is `i64::MIN`.
    AtStart,
    /// Offset `DOMAIN_END` is `i64::MAX`.
    AtEnd,
}

impl Window {
    /// Either end of the range, at random.
    pub fn draw(random: &mut Random) -> Self {
        if random.chance(1, 2) {
            Self::AtStart
        } else {
            Self::AtEnd
        }
    }

    /// The instant at offset `0`.
    pub fn base(self) -> i64 {
        match self {
            Self::AtStart => i64::MIN,
            Self::AtEnd => i64::MAX - DOMAIN_END,
        }
    }

    /// The instant at `offset`, moved by `shift` more, or `None` when it lies
    /// outside the timestamp range.
    pub fn place(self, offset: i64, shift: i64) -> Option<i64> {
        let instant = i128::from(self.base()) + i128::from(shift) + i128::from(offset);
        i64::try_from(instant).ok()
    }

    /// The instant at `offset`, moved by `shift` more, clamped to the range.
    pub fn place_saturating(self, offset: i64, shift: i64) -> i64 {
        let instant = i128::from(self.base()) + i128::from(shift) + i128::from(offset);
        i64::try_from(instant).unwrap_or(if instant < 0 { i64::MIN } else { i64::MAX })
    }

    /// Up to `count` random spans in offsets, half the time with one more that
    /// reaches the window's limit of the range, so that spans starting at
    /// `i64::MIN` or ending at `i64::MAX` are frequent.
    pub fn offset_spans(self, random: &mut Random, count: u64) -> Vec<TimeIntervalEvent<()>> {
        let mut drawn = spans(random, count);
        if random.chance(1, 2) {
            let length = random.between(1, 9);
            drawn.push(match self {
                Self::AtStart => span(DOMAIN_START, DOMAIN_START + length),
                Self::AtEnd => span(DOMAIN_END - length, DOMAIN_END),
            });
        }
        drawn
    }

    /// The spans at `offsets`, placed in the window.
    pub fn placed(self, offsets: &[TimeIntervalEvent<()>]) -> Vec<TimeIntervalEvent<()>> {
        offsets
            .iter()
            .map(|offset| {
                let start = self.place(offset.start(), 0).expect("inside the window");
                let end = self.place(offset.end(), 0).expect("inside the window");
                span(start, end)
            })
            .collect()
    }

    /// Bounds in offsets, as instants of the window.
    pub fn bounds(self, offsets: &[(i64, i64)]) -> Vec<(i64, i64)> {
        offsets
            .iter()
            .map(|&(start, end)| {
                let start = self.place(start, 0).expect("inside the window");
                let end = self.place(end, 0).expect("inside the window");
                (start, end)
            })
            .collect()
    }

    /// The instants of `offsets`, with a span that reaches the window's limit
    /// of the range read as going on without end: carried [`WITHOUT_END`]
    /// past it, as the oracle cannot hold an unbounded set.
    pub fn without_end(self, offsets: &[TimeIntervalEvent<()>]) -> InstantSet {
        let carried: Vec<TimeIntervalEvent<()>> = InstantSet::from_spans(offsets)
            .to_spans()
            .into_iter()
            .map(|(start, end)| match self {
                Self::AtStart if start == DOMAIN_START => span(start - WITHOUT_END, end),
                Self::AtEnd if end == DOMAIN_END => span(start, end + WITHOUT_END),
                _ => span(start, end),
            })
            .collect();
        InstantSet::from_spans(&carried)
    }

    /// Bounds in offsets, as the oracle of [`Window::without_end`] gives them
    /// after a shift by at most `WITHOUT_END / 2` past `shift`, placed in the
    /// range: a bound still past the limit is the limit, and every other one is
    /// moved by `shift` and clamped. Spans clamped to nothing are dropped, and
    /// spans clamped onto each other merged.
    pub fn saturated(self, offsets: &[(i64, i64)], shift: i64) -> Vec<(i64, i64)> {
        let reach = WITHOUT_END / 2;
        let place = |offset: i64| match self {
            Self::AtStart if offset < DOMAIN_START - reach => i64::MIN,
            Self::AtEnd if offset > DOMAIN_END + reach => i64::MAX,
            _ => self.place_saturating(offset, shift),
        };
        let mut placed: Vec<(i64, i64)> = Vec::new();
        for &(start, end) in offsets {
            let (start, end) = (place(start), place(end));
            if start >= end {
                continue;
            }
            match placed.last_mut() {
                Some((_, last_end)) if *last_end >= start => *last_end = (*last_end).max(end),
                _ => placed.push((start, end)),
            }
        }
        placed
    }
}
