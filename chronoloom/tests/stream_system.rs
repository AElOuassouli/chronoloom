//! A stream system: its mode and its streams by id.

#[path = "common/random.rs"]
mod common;
#[path = "common/streams.rs"]
mod streams;
#[path = "common/time_order.rs"]
mod time_order;
#[path = "common/update.rs"]
mod update;

use chronoloom::stream_system::{DatasetMode, RecordError, StreamSystem, Update, UpdateError};
use chronoloom::{Extent, IntervalError, TimeIntervalSequence, TimePointEvent, TimePointSequence};

use common::{bounds, for_each_seed, property_cases, span, spans, Random, DOMAIN_START};
use streams::{empty_streams, stream, updates};
use time_order::spans_in_time_order;

fn motion(events: &[(i64, &'static str)]) -> Update {
    let mut update = Update::new();
    update.points(
        "motion",
        events
            .iter()
            .map(|&(timestamp, word)| TimePointEvent::new(timestamp, word.to_owned())),
    );
    update
}

// Starts and ends

/// A system holding one empty timeline, `up`.
/// What the `up` timeline of [`up_system`] is observed over: one run holding
/// every input, so that a start is known up to its end, and starting then
/// ending gives the extent inserting the span gives.
fn up_extent() -> Extent {
    Extent::from_spans(vec![span(i64::MIN, 100)])
}

fn up_system() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "up",
            TimeIntervalSequence::new("up").with_observed(up_extent()),
        )
        .unwrap();
    system
}

#[test]
fn starts_and_ends_give_the_timeline_of_the_same_spans_however_the_updates_are_cut() {
    for_each_seed(property_cases(), |random, _| {
        // In time order, some starting where the span before ends: that start
        // re-opens it.
        let pieces = spans_in_time_order(random, 8);
        let leave_open = !pieces.is_empty() && random.chance(1, 2);
        let closed = if leave_open {
            &pieces[..pieces.len() - 1]
        } else {
            &pieces[..]
        };
        let open = leave_open.then(|| pieces[pieces.len() - 1].0);

        // By starts and ends: the flat list of every start and end in time
        // order, cut at random positions, so an update may end between a start
        // and its end, leaving the span open until a later one. While a span is
        // open, sometimes a whole span arrives late, inside the gap before it.
        let mut inputs = Vec::new();
        let mut late = Vec::new();
        let mut previous_end = DOMAIN_START - 4;
        for (index, &(start, end)) in pieces.iter().enumerate() {
            inputs.push(Input::Start(start));
            if previous_end < start && random.chance(1, 3) {
                let late_start = random.between(previous_end, start);
                let late_end = random.between(late_start + 1, start + 1);
                inputs.push(Input::Span(late_start, late_end));
                late.push((late_start, late_end));
            }
            if !(leave_open && index + 1 == pieces.len()) {
                inputs.push(Input::End(end));
            }
            previous_end = end;
        }
        let recorded: Vec<_> = closed
            .iter()
            .chain(&late)
            .map(|&(start, end)| span(start, end))
            .collect();

        let mut expected =
            TimeIntervalSequence::from_spans("up", recorded.clone()).with_observed(up_extent());
        if let Some(start) = open {
            expected.start_at(start).unwrap();
        }

        // By spans, in one update, then the open span's start.
        let mut by_spans = up_system();
        let mut update = Update::new();
        update.spans("up", recorded);
        update.starts("up", open);
        by_spans.update(update).unwrap();
        let edges = |inputs: &[Input]| {
            // Within an update, ends are pushed before starts: recording puts
            // them back in time order.
            let mut update = Update::new();
            for input in inputs {
                if let Input::End(at) = *input {
                    update.ends("up", [at]);
                }
            }
            for input in inputs {
                match *input {
                    Input::Start(at) => {
                        update.starts("up", [at]);
                    }
                    Input::Span(start, end) => {
                        update.spans("up", [span(start, end)]);
                    }
                    Input::End(_) => {}
                }
            }
            update
        };
        let mut by_edges = up_system();
        let mut sequence = TimeIntervalSequence::new("up").with_observed(up_extent());
        let mut rest = inputs.as_slice();
        while !rest.is_empty() {
            let cut = 1 + random.below(rest.len() as u64) as usize;
            let (piece, after) = rest.split_at(cut);
            rest = after;
            by_edges.update(edges(piece)).unwrap();
            for input in piece {
                input.apply(&mut sequence).unwrap();
            }
            // Between updates, the timeline is what the inputs so far make.
            assert_eq!(by_edges.intervals("up"), Some(&sequence));
        }

        // Not cut at all.
        let mut by_one_update = up_system();
        by_one_update.update(edges(&inputs)).unwrap();

        assert_eq!(by_edges.intervals("up"), Some(&expected));
        assert_eq!(by_spans.intervals("up"), Some(&expected));
        assert_eq!(by_one_update.intervals("up"), Some(&expected));
        assert_eq!(sequence, expected);

        // One end more, at or before the last start or end: the update holding
        // every input refuses it, and so does an update of its own after them,
        // even inside a span a start re-opened.
        let last = open.or(pieces.last().map(|&(_, end)| end)).unwrap_or(0);
        let early = random.between(-4, last + 1);
        let mut with_early = inputs.clone();
        with_early.push(Input::End(early));
        let mut refusing = up_system();
        assert!(refusing.update(edges(&with_early)).is_err());
        assert_eq!(refusing, up_system());

        let before = by_edges.clone();
        assert!(by_edges.update(edges(&[Input::End(early)])).is_err());
        assert_eq!(by_edges, before);
        assert_eq!(
            sequence.end_at(early),
            Err(IntervalError::NoOpenSpan { end: early })
        );
    });
}

#[test]
fn a_span_reaching_across_a_start_is_refused_however_the_updates_are_cut() {
    for (start, end) in [(5, 15), (10, 15)] {
        let refusal = UpdateError::Record(RecordError::Timeline {
            stream: "up".into(),
            error: IntervalError::StartBeforeLastEnd { end, start: 10 },
        });

        // The start in an earlier update.
        let mut cut = up_system();
        let mut update = Update::new();
        update.starts("up", [10]);
        cut.update(update).unwrap();
        let before = cut.clone();
        let mut update = Update::new();
        update.spans("up", [span(start, end)]);
        assert_eq!(cut.update(update).unwrap_err(), refusal);
        assert_eq!(cut, before);

        // In one update with the start.
        let mut whole = up_system();
        let mut update = Update::new();
        update.starts("up", [10]).spans("up", [span(start, end)]);
        assert_eq!(whole.update(update).unwrap_err(), refusal);
        assert_eq!(whole, up_system());
    }
}

/// Pins a known difference: a span starting inside a span that a start and an
/// end closed is refused in the update holding them, where it comes while the
/// span is open, but accepted in a later update.
#[test]
fn a_span_inside_a_closed_span_is_accepted_only_after_its_end() {
    let mut cut = up_system();
    let mut update = Update::new();
    update.starts("up", [0]).ends("up", [10]);
    cut.update(update).unwrap();
    let mut update = Update::new();
    update.spans("up", [span(5, 15)]);
    cut.update(update).unwrap();
    assert_eq!(bounds(cut.intervals("up").unwrap()), [(0, 15)]);

    let mut whole = up_system();
    let mut update = Update::new();
    update
        .starts("up", [0])
        .ends("up", [10])
        .spans("up", [span(5, 15)]);
    assert_eq!(
        whole.update(update).unwrap_err(),
        UpdateError::Record(RecordError::Timeline {
            stream: "up".into(),
            error: IntervalError::AfterOpenSpan { open: 0, start: 5 },
        })
    );
    assert_eq!(whole, up_system());
}

#[test]
fn spans_around_a_start_give_the_same_result_however_the_update_is_cut() {
    for_each_seed(property_cases(), |random, _| {
        // Starts and ends in time order, the last start left open two times in
        // three.
        let pieces = spans_in_time_order(random, 6);
        let leave_open = !pieces.is_empty() && random.chance(2, 3);
        let closed = if leave_open {
            &pieces[..pieces.len() - 1]
        } else {
            &pieces[..]
        };
        let open = leave_open.then(|| pieces[pieces.len() - 1].0);
        let mut inputs = Vec::new();
        for &(start, end) in closed {
            inputs.push(Input::Start(start));
            inputs.push(Input::End(end));
        }
        inputs.extend(open.map(Input::Start));

        // Whole spans after the last closed one, ending before the open
        // instant, at it, across it or starting at or after it.
        let last_end = closed.last().map_or(DOMAIN_START - 4, |&(_, end)| end);
        let horizon = open.unwrap_or(last_end + 10) + 10;
        let count = random.below(4);
        let mut refused = 0;
        for _ in 0..count {
            let start = random.between(last_end, horizon);
            let end = random.between(start + 1, horizon + 10);
            inputs.push(Input::Span(start, end));
            if open.is_some_and(|open| end > open) {
                refused += 1;
            }
        }

        // In the order they become known, cut at random positions.
        inputs.sort_by_key(|input| input.arrival());
        let update_of = |inputs: &[Input]| {
            let mut update = Update::new();
            for input in inputs {
                match *input {
                    Input::Span(start, end) => update.spans("up", [span(start, end)]),
                    Input::Start(at) => update.starts("up", [at]),
                    Input::End(at) => update.ends("up", [at]),
                };
            }
            update
        };
        let mut whole = up_system();
        let whole_result = whole.update(update_of(&inputs)).map(|_| ());

        let mut cut = up_system();
        let mut cut_result = Ok(());
        let mut rest = inputs.as_slice();
        while cut_result.is_ok() && !rest.is_empty() {
            let at = 1 + random.below(rest.len() as u64) as usize;
            let (piece, after) = rest.split_at(at);
            rest = after;
            cut_result = cut.update(update_of(piece)).map(|_| ());
        }

        match whole_result {
            Ok(()) => {
                assert_eq!(cut_result, Ok(()), "{inputs:?}");
                assert_eq!(cut, whole, "{inputs:?}");
            }
            Err(error) => {
                assert_eq!(whole, up_system());
                let cut_error = cut_result.expect_err("the cut updates should be refused too");
                // One span refused: both cuts name it alike.
                if refused == 1 {
                    assert_eq!(cut_error, error, "{inputs:?}");
                }
            }
        }
    });
}

#[test]
fn an_end_before_the_instant_a_span_was_re_opened_is_refused_however_the_updates_are_cut() {
    let refusal = IntervalError::NoOpenSpan { end: 15 };
    let refused = |error: UpdateError| match error {
        UpdateError::Record(RecordError::Timeline { error, .. }) => error,
        other => panic!("not a refusal of the timeline: {other:?}"),
    };

    // In one update.
    let mut system = up_system();
    let mut update = Update::new();
    update
        .spans("up", [span(10, 20)])
        .starts("up", [20])
        .ends("up", [15]);
    assert_eq!(refused(system.update(update).unwrap_err()), refusal);
    assert_eq!(system, up_system());

    // Cut after the start: `[10, 20)` was recorded before the span re-opened.
    let mut update = Update::new();
    update.spans("up", [span(10, 20)]).starts("up", [20]);
    system.update(update).unwrap();
    let before = system.clone();
    for end in [15, 20] {
        let mut update = Update::new();
        update.ends("up", [end]);
        assert_eq!(
            refused(system.update(update).unwrap_err()),
            IntervalError::NoOpenSpan { end }
        );
        assert_eq!(system, before);
    }

    // An end after it closes the re-opened span.
    let mut update = Update::new();
    update.ends("up", [25]);
    system.update(update).unwrap();
    assert_eq!(bounds(system.intervals("up").unwrap()), [(10, 25)]);
}

#[test]
fn an_update_mixing_spans_starts_and_ends_records_them_in_time_order() {
    let mut system = up_system();
    let mut update = Update::new();
    update
        .starts("up", [50, 10])
        .ends("up", [30, 10])
        .spans("up", [span(35, 40)])
        .starts("up", [0]);
    assert_eq!(update.len(), 6);
    system.update(update).unwrap();

    // An end and a start at 10 re-open the span, so it runs from 0 to 30.
    let up = system.intervals("up").unwrap();
    assert_eq!(bounds(up), [(0, 30), (35, 40), (50, 100)]);
    assert_eq!(up.open_start(), Some(50));

    // A later update ends the open span, and a span starting where it ends
    // follows it.
    let mut update = Update::new();
    update.spans("up", [span(60, 70)]).ends("up", [60]);
    system.update(update).unwrap();
    assert_eq!(
        bounds(system.intervals("up").unwrap()),
        [(0, 30), (35, 40), (50, 70)]
    );
}

#[test]
fn a_refused_start_or_end_records_nothing() {
    let mut system = up_system();
    system
        .insert_stream("count", TimePointSequence::<i64>::new("count"))
        .unwrap();
    let mut opened = Update::new();
    opened.spans("up", [span(0, 5)]).starts("up", [10]);
    system.update(opened).unwrap();
    let before = system.clone();

    let refused = |fill: &dyn Fn(&mut Update)| {
        let mut system = before.clone();
        let mut update = Update::new();
        update.points("count", [TimePointEvent::new(1, 3_i64)]);
        fill(&mut update);
        let error = system.update(update).unwrap_err();
        assert_eq!(system, before);
        match error {
            UpdateError::Record(RecordError::Timeline { stream: id, error }) => {
                assert_eq!(id, "up");
                error
            }
            other => panic!("not a refusal of the timeline: {other:?}"),
        }
    };

    assert_eq!(
        refused(&|update| {
            update.starts("up", [12]);
        }),
        IntervalError::AfterOpenSpan {
            open: 10,
            start: 12
        }
    );
    assert_eq!(
        refused(&|update| {
            update.ends("up", [10]);
        }),
        IntervalError::NoOpenSpan { end: 10 }
    );
    assert_eq!(
        refused(&|update| {
            update.ends("up", [20, 30]);
        }),
        IntervalError::NoOpenSpan { end: 30 }
    );
    assert_eq!(
        refused(&|update| {
            update
                .starts("up", [28])
                .ends("up", [20])
                .spans("up", [span(25, 30)]);
        }),
        IntervalError::StartBeforeLastEnd { end: 30, start: 28 }
    );
    assert_eq!(
        refused(&|update| {
            update.spans("up", [span(12, 14)]);
        }),
        IntervalError::AfterOpenSpan {
            open: 10,
            start: 12
        }
    );
    // Inputs reaching back before the open span are checked in time order
    // too: the end at 3 comes before the start of the open span, when no span
    // is open yet.
    assert_eq!(
        refused(&|update| {
            update
                .ends("up", [20])
                .spans("up", [span(1, 2)])
                .ends("up", [3]);
        }),
        IntervalError::NoOpenSpan { end: 3 }
    );
}

#[test]
fn a_refused_start_or_end_names_the_timeline_and_the_instant() {
    let error = RecordError::Timeline {
        stream: "up".to_owned(),
        error: IntervalError::NoOpenSpan { end: 3 },
    };
    assert_eq!(
        error.to_string(),
        "the timeline for `up` refused: no span is open to end at (3)"
    );
    assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn a_span_between_a_start_and_its_end_in_one_update_is_refused() {
    let mut system = up_system();
    let before = system.clone();

    let mut update = Update::new();
    update
        .starts("up", [0])
        .ends("up", [20])
        .spans("up", [span(5, 8)]);
    assert_eq!(
        system.update(update),
        Err(UpdateError::Record(RecordError::Timeline {
            stream: "up".into(),
            error: IntervalError::AfterOpenSpan { open: 0, start: 5 },
        }))
    );
    assert_eq!(system, before);
}

/// One input for a timeline, as the test pushes and replays it.
#[derive(Debug, Clone, Copy)]
enum Input {
    Span(i64, i64),
    Start(i64),
    End(i64),
}

impl Input {
    /// The time order recording applies: by instant, an end before a span
    /// before a start at one instant.
    fn order(self) -> (i64, u8) {
        match self {
            Self::End(at) => (at, 0),
            Self::Span(start, _) => (start, 1),
            Self::Start(at) => (at, 2),
        }
    }

    /// The order the inputs become known in: a start or an end at its
    /// instant, a span at its end, and at one instant a span before an end
    /// before a start.
    fn arrival(self) -> (i64, u8) {
        match self {
            Self::Span(_, end) => (end, 0),
            Self::End(at) => (at, 1),
            Self::Start(at) => (at, 2),
        }
    }

    fn apply(self, timeline: &mut TimeIntervalSequence) -> Result<(), IntervalError> {
        match self {
            Self::Span(start, end) => timeline.insert(span(start, end)),
            Self::Start(at) => timeline.start_at(at),
            Self::End(at) => timeline.end_at(at),
        }
    }
}

#[test]
fn an_update_of_a_timeline_is_accepted_exactly_when_its_inputs_apply_in_time_order() {
    for_each_seed(property_cases(), |random, _| {
        let mut up = TimeIntervalSequence::from_spans("up", spans(random, 6))
            .with_observed(common::extent(random));
        if random.chance(1, 3) {
            let after = up.last().map_or(0, |last| last.end());
            up.start_at(after + random.between(0, 4)).unwrap();
        }
        let mut system = StreamSystem::batch();
        system.insert_stream("up", up.clone()).unwrap();
        let before = system.clone();

        let instant = |random: &mut Random| random.between(-2, 66);
        let inputs: Vec<Input> = (0..random.below(6))
            .map(|_| match random.below(3) {
                0 => {
                    let start = instant(random);
                    Input::Span(start, start + random.between(1, 10))
                }
                1 => Input::Start(instant(random)),
                _ => Input::End(instant(random)),
            })
            .collect();

        let mut update = Update::new();
        for input in &inputs {
            match *input {
                Input::Span(start, end) => update.spans("up", [span(start, end)]),
                Input::Start(at) => update.starts("up", [at]),
                Input::End(at) => update.ends("up", [at]),
            };
        }

        let mut ordered = inputs.clone();
        ordered.sort_by_key(|input| input.order());
        let mut oracle = up;
        let expected = ordered
            .iter()
            .try_for_each(|input| input.apply(&mut oracle));

        match (system.update(update), expected) {
            (Ok(_), Ok(())) => assert_eq!(system.intervals("up"), Some(&oracle)),
            (Err(error), Err(first)) => {
                assert_eq!(
                    error,
                    UpdateError::Record(RecordError::Timeline {
                        stream: "up".into(),
                        error: first,
                    })
                );
                assert_eq!(system, before);
            }
            (got, expected) => panic!("{inputs:?}: recorded {got:?}, expected {expected:?}"),
        }
    });
}

#[test]
fn a_system_starts_in_the_mode_it_is_made_in() {
    assert_eq!(StreamSystem::batch().mode(), DatasetMode::Batch);
    assert_eq!(StreamSystem::live().mode(), DatasetMode::Live);
    assert_eq!(StreamSystem::new(), StreamSystem::batch());
    assert_eq!(StreamSystem::default(), StreamSystem::batch());
    assert_eq!(DatasetMode::default(), DatasetMode::Batch);
    assert_ne!(StreamSystem::live(), StreamSystem::batch());
}

#[test]
fn set_mode_changes_the_mode_and_nothing_else() {
    let mut room = StreamSystem::batch();
    room.insert_stream("motion", TimePointSequence::<String>::new("motion"))
        .unwrap();
    room.insert_stream(
        "door",
        TimeIntervalSequence::from_spans("door", vec![span(40, 50)]),
    )
    .unwrap();
    room.update(motion(&[(10, "start"), (25, "end")])).unwrap();
    let before = room.clone();

    room.set_mode(DatasetMode::Live);
    assert_eq!(room.mode(), DatasetMode::Live);
    assert_ne!(room, before);
    assert!(room.stream_ids().eq(before.stream_ids()));
    for id in before.stream_ids() {
        assert_eq!(room.get(id.as_str()), before.get(id.as_str()), "{id}");
    }

    room.set_mode(DatasetMode::Batch);
    assert_eq!(room, before);

    // The mode is kept by a slice.
    room.set_mode(DatasetMode::Live);
    assert_eq!(room.slice(0..20).mode(), DatasetMode::Live);
}

#[test]
fn a_live_system_answers_every_change_to_its_streams_as_a_batch_one() {
    for_each_seed(property_cases(), |random, _| {
        let stream = stream(random);
        let (mut live, mut batch) = (StreamSystem::live(), StreamSystem::batch());

        let inputs = empty_streams();
        let ids: Vec<&str> = inputs.stream_ids().map(|id| id.as_str()).collect();
        for id in &ids {
            let sequence = inputs.get(id).unwrap();
            alike(&mut live, &mut batch, |system| {
                system.insert_stream(*id, sequence.clone())
            });
        }
        for (for_live, for_batch) in updates(random, &stream) {
            assert_eq!(live.update(for_live), batch.update(for_batch));
            agree(&live, &batch);
        }
        // A refused update, into a stream the systems do not hold.
        let into_unknown = || {
            let mut update = Update::new();
            update.spans("unknown", [span(0, 5)]);
            update
        };
        assert_eq!(live.update(into_unknown()), batch.update(into_unknown()));
        agree(&live, &batch);

        alike(&mut live, &mut batch, |system| {
            system.relabel(ids[0], "renamed")
        });
        alike(&mut live, &mut batch, |system| {
            system.relabel("unknown", "renamed")
        });
        if stream.from < stream.horizon {
            let window = Extent::from_spans(vec![span(stream.from, stream.horizon)]);
            alike(&mut live, &mut batch, |system| system.observe(&window));
        }
        for id in &ids {
            alike(&mut live, &mut batch, |system| system.remove_stream(id));
        }
        alike(&mut live, &mut batch, |system| {
            system.remove_stream("unknown")
        });
        assert!(live.is_empty() && batch.is_empty());
    });
}

/// Apply `operation` to a live and a batch system: both must answer alike
/// and be left equal but for their mode.
fn alike<T: PartialEq + std::fmt::Debug>(
    live: &mut StreamSystem,
    batch: &mut StreamSystem,
    operation: impl Fn(&mut StreamSystem) -> T,
) {
    assert_eq!(operation(live), operation(batch));
    agree(live, batch);
}

/// `live` and `batch` are equal but for their mode.
fn agree(live: &StreamSystem, batch: &StreamSystem) {
    assert_eq!(live.mode(), DatasetMode::Live);
    assert_eq!(batch.mode(), DatasetMode::Batch);
    let mut as_batch = live.clone();
    as_batch.set_mode(DatasetMode::Batch);
    assert_eq!(&as_batch, batch);
}

#[test]
fn an_end_in_a_later_update_is_checked_on_a_copy_of_the_open_span() {
    let mut system = up_system();
    let mut direct = TimeIntervalSequence::new("up").with_observed(up_extent());

    let mut start = Update::new();
    start.starts("up", [10]);
    system.update(start).unwrap();
    direct.start_at(10).unwrap();
    assert_eq!(bounds(system.intervals("up").unwrap()), [(10, 100)]);
    assert_eq!(system.intervals("up"), Some(&direct));

    let mut early = Update::new();
    early.spans("up", [span(2, 4)]);
    system.update(early).unwrap();
    direct.insert(span(2, 4)).unwrap();

    // An end alone is checked on a copy of the spans ending at or after 50:
    // only the open span, with its open start 10 copied onto it.
    let mut end = Update::new();
    end.ends("up", [50]);
    system.update(end).unwrap();
    direct.end_at(50).unwrap();
    assert_eq!(system.intervals("up"), Some(&direct));
    assert_eq!(bounds(&direct), [(2, 4), (10, 50)]);
    assert!(!direct.is_open());
}

#[test]
fn a_start_past_a_bounded_extent_is_accepted_and_grows_it_by_its_instant() {
    let bounded = Extent::from_spans(vec![span(0, 20)]);
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "up",
            TimeIntervalSequence::new("up").with_observed(bounded.clone()),
        )
        .unwrap();
    let mut direct = TimeIntervalSequence::new("up").with_observed(bounded);

    let mut update = Update::new();
    update.spans("up", [span(5, 8)]).starts("up", [100]);
    system.update(update).unwrap();
    direct.insert(span(5, 8)).unwrap();
    direct.start_at(100).unwrap();

    let up = system.intervals("up").unwrap();
    assert_eq!(up, &direct);
    assert_eq!(bounds(up), [(5, 8), (100, 101)]);
    assert_eq!(
        up.observed(),
        &Extent::from_spans(vec![span(0, 20), span(100, 101)])
    );
    assert!(up.is_open() && !up.is_observed(101));
}
