// Parked with `While`, the sample-and-hold formula, until the operator rework.
// Not compiled: Cargo builds only the files directly in `tests/`. The helpers
// these tests call, but for `observed_start`, are those of `tests/processing.rs`.

//! `While`: what it means, checked against literal expectations and against
//! its definition stated one instant at a time over random inputs.

#[test]
fn while_holds_the_last_sample() {
    let counts = [1, 7, 9, 3, 2, 6, 8, 4, 1];
    let events: Vec<(i64, i64)> = counts
        .iter()
        .enumerate()
        .map(|(index, count)| (index as i64 * 10, *count))
        .collect();
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            numbers("count", &events).with_observation_time(ObservationTime::everything()),
        )
        .unwrap();
    let crowded = Formula::while_matching(Pattern::new("count", Condition::Greater(5_i64)));
    let active = crowded.evaluate_over(&system).unwrap();

    assert_eq!(bounds(&active), [(10, 30), (50, 70)]);
    assert_eq!(active.label(), "while(count > 5)");
    // Unknown before the first sample, known from it on.
    assert!(!active.is_observed(-1) && active.is_observed(0));
    assert_eq!(observed_bounds(active.observation_time()), [(0, i64::MAX)]);
}

#[test]
fn while_holds_the_last_sample_to_the_end_of_the_observation_time() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(numbers("count", &[(10, 2), (20, 9)]).with_observation_time(window(0, 100)))
        .unwrap();
    let active = Formula::while_matching(Pattern::new("count", Condition::Greater(5_i64)))
        .evaluate_over(&system)
        .unwrap();

    assert_eq!(bounds(&active), [(20, 100)]);
    assert_eq!(observed_bounds(active.observation_time()), [(10, 100)]);
}

#[test]
fn while_takes_the_last_recorded_of_the_samples_sharing_an_instant() {
    let crowded = Formula::while_matching(Pattern::new("count", Condition::Greater(5_i64)));
    let spans_of = |events: &[(i64, i64)]| {
        let mut system = StreamSystem::batch();
        system
            .insert_stream(numbers("count", events).with_observation_time(window(0, 40)))
            .unwrap();
        bounds(&crowded.evaluate_over(&system).unwrap())
    };

    assert_eq!(spans_of(&[(10, 9), (10, 2)]), []);
    assert_eq!(spans_of(&[(10, 2), (10, 9)]), [(10, 40)]);
}

#[test]
fn while_within_reads_a_range() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            numbers("level", &[(0, 4), (10, 5), (20, 9), (30, 10)])
                .with_observation_time(window(0, 50)),
        )
        .unwrap();
    let active = Formula::while_matching(Pattern::new(
        "level",
        Condition::Within {
            low: 5_i64,
            high: 10,
        },
    ))
    .evaluate_over(&system)
    .unwrap();

    assert_eq!(bounds(&active), [(10, 30)]);
}

#[test]
fn while_matches_its_definition_at_every_instant() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, test) = random_test(random);
        let mut system = StreamSystem::batch();
        system.insert_stream(points.clone()).unwrap();

        let active = Formula::while_matching(Pattern::new("p", condition))
            .evaluate_over(&system)
            .unwrap();

        for instant in CHECK {
            let expected = if points.is_observed(instant) {
                let from = observed_start(instant, &|t| points.is_observed(t));
                // The last sample at or before the instant, in the observation time.
                points
                    .iter()
                    .rfind(|event| (from..=instant).contains(&event.timestamp()))
                    .map(|event| test(*event.value()))
            } else {
                None
            };
            assert_eq!(state(&active, instant), expected, "instant {instant}");
        }
    });
}

#[test]
fn while_within_matches_its_definition_at_every_instant() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, test) = random_test(random);
        let timeout = random.between(1, 12);
        let mut system = StreamSystem::batch();
        system.insert_stream(points.clone()).unwrap();

        let active = Formula::while_within(Pattern::new("p", condition), timeout)
            .evaluate_over(&system)
            .unwrap();

        for instant in CHECK {
            let expected = if points.is_observed(instant) {
                let from = observed_start(instant, &|t| points.is_observed(t));
                // The last sample at or before the instant, in the observation time, holds
                // for `timeout` ticks; then inactive until a later sample, and
                // unknown when none comes.
                let later = points.iter().any(|event| {
                    event.timestamp() > instant && points.is_observed(event.timestamp())
                });
                points
                    .iter()
                    .rfind(|event| (from..=instant).contains(&event.timestamp()))
                    .and_then(|event| {
                        if instant - event.timestamp() < timeout {
                            Some(test(*event.value()))
                        } else {
                            later.then_some(false)
                        }
                    })
            } else {
                None
            };
            assert_eq!(
                state(&active, instant),
                expected,
                "instant {instant}, timeout {timeout}"
            );
        }
    });
}

#[test]
fn while_within_equals_while_matching_when_no_gap_outlasts_the_timeout() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, _) = random_test(random);
        let mut system = StreamSystem::batch();
        system.insert_stream(points).unwrap();

        let pattern = || Pattern::new("p", condition.clone());
        // Longer than the domain, so no sample or run is ever that long.
        let within = Formula::while_within(pattern(), 10 * (DOMAIN_END - DOMAIN_START) + 100)
            .evaluate_over(&system)
            .unwrap();
        let matching = Formula::while_matching(pattern())
            .evaluate_over(&system)
            .unwrap();

        // The timeout only matters past the domain, where the last sample
        // would hold to the end of time.
        for instant in CHECK {
            assert_eq!(
                state(&within, instant),
                state(&matching, instant),
                "instant {instant}"
            );
        }
    });
}

#[test]
fn while_within_is_inactive_after_a_timeout_and_unknown_after_the_last() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            numbers("count", &[(10, 9), (50, 1), (60, 9)]).with_observation_time(window(0, 100)),
        )
        .unwrap();
    let crowded = Formula::while_within(Pattern::new("count", Condition::Greater(5_i64)), 15);
    let active = crowded.evaluate_over(&system).unwrap();

    assert_eq!(bounds(&active), [(10, 25), (60, 75)]);
    // Inactive from a timeout to the next sample, and unknown from the last
    // timeout to the end of the observation time.
    assert_eq!(observed_bounds(active.observation_time()), [(10, 75)]);
    assert!(active.is_observed(30) && !active.contains(30));
    assert!(!active.is_observed(90));
    assert_eq!(active.label(), "while(count > 5, within 15)");
    assert_eq!(crowded.to_string(), "while(count > 5, within 15)");
}

#[test]
fn while_within_is_an_atom_of_the_normal_form() {
    let sample = Formula::while_within(Pattern::new("count", Condition::Greater(5_i64)), 15);
    let formula = !(sample.clone().and(Formula::state("up")));

    assert_eq!(
        formula.conjunctive_normal_form().to_string(),
        "(¬while(count > 5, within 15) ∨ ¬up)"
    );
}

#[test]
#[should_panic(expected = "a sample holds at least one tick")]
fn while_within_refuses_a_timeout_that_is_not_positive() {
    let _ = Formula::while_within(Pattern::new("count", Condition::Any::<i64>), 0);
}

/// The first observed instant of the stretch of `observed` instants that holds
/// `instant`, with nothing happening before the domain.
fn observed_start(instant: i64, observed: &dyn Fn(i64) -> bool) -> i64 {
    let mut start = instant;
    while start > DOMAIN_START - 1 && observed(start - 1) {
        start -= 1;
    }
    start
}

#[test]
fn changes_are_idempotent_and_leave_while_unchanged() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, _) = random_test(random);
        let mut system = StreamSystem::batch();
        system.insert_stream(points).unwrap();

        let processor = vec![
            Processor::new("changes", "changes", Events::changes("p")),
            Processor::new("again", "again", Events::changes("changes")),
        ];
        let derived = update::run(&system, &processor).unwrap();
        let once = derived.points::<i64>("changes").unwrap();
        let twice = derived.points::<i64>("again").unwrap();
        assert!(once.iter().eq(twice.iter()), "applying it twice");
        assert_eq!(once.observation_time(), twice.observation_time());

        // No two consecutive samples are equal unless an unobserved instant
        // lies between them.
        let kept: Vec<_> = once.iter().collect();
        assert!(kept.windows(2).all(|pair| {
            let (before, after) = (pair[0], pair[1]);
            before.timestamp() < after.timestamp()
                && (before.value() != after.value()
                    || (before.timestamp()..after.timestamp())
                        .any(|instant| !once.is_observed(instant)))
        }));

        let mut together = system.clone();
        together.insert_stream(once.clone()).unwrap();
        let original = Formula::while_matching(Pattern::new("p", condition.clone()))
            .evaluate_over(&together)
            .unwrap();
        let reduced = Formula::while_matching(Pattern::new("changes", condition))
            .evaluate_over(&together)
            .unwrap();
        assert!(original.covers_same(&reduced));
        assert_eq!(original.observation_time(), reduced.observation_time());
    });
}

// The `While` leaf of the random formulas of `tests/properties.rs`, a branch of
// its `leaf`, and the helper it called there.

/// The first observed instant of the stretch of `observed` instants holding
/// `instant`, with nothing happening before the domain.
fn observed_start(instant: i64, observed: &dyn Fn(i64) -> bool) -> i64 {
    let mut start = instant;
    while start > -1 && observed(start - 1) {
        start -= 1;
    }
    start
}

/// The `While` leaf, the third branch of `leaf` there.
fn while_leaf(random: &mut Random, world: &World, first: usize) -> (Formula, Knowledge) {
    let points = &world.points[first];
    let (condition, test) = condition(random);
    let formula = Formula::while_matching(Pattern::new(POINT_KEYS[first], condition));
    let knowledge = Knowledge::from_states(|instant| {
        truth(points.is_observed(instant).then_some(()).and_then(|()| {
            let from = observed_start(instant, &|t| points.is_observed(t));
            points
                .iter()
                .rfind(|event| (from..=instant).contains(&event.timestamp()))
                .map(|event| test(*event.value()))
        }))
    });
    (formula, knowledge)
}

// From `tests/serialisation.rs`.

#[test]
fn a_timeout_that_holds_nothing_is_refused() {
    let document = |timeout: i64| {
        processor_of(
            "a",
            json!({"state": {"while": {
                "pattern": {"stream": "k", "type": "integer", "condition": "any"},
                "timeout": timeout
            }}}),
        )
    };

    for timeout in [0, -4] {
        assert!(refusal::<Processor>(&document(timeout)).contains("at least one tick"));
    }
    assert!(load::<Processor>(&document(1)).is_ok());
}

// From `tests/serialisation.rs`, in `the_schema_accepts_every_pattern_type_and_output_kind`.

#[cfg(feature = "json-schema")]
#[test]
fn the_schema_accepts_a_timeout() {
    assert_matches_schema(&Processor::new(
        "timeout",
        "timeout",
        Formula::while_within(Pattern::new("p", Condition::Any::<f64>), 3),
    ));
}
