//! `Value`, its conversions and `ValueTypeError`; `Event`; and `Temporal` on
//! every event shape.

use chronoloom::primitives::{
    DType, Event, IntervalError, Temporal, TimeIntervalEvent, TimePointEvent, Value, ValueTypeError,
};

/// One value of each dtype, with its dtype.
fn one_of_each() -> [(Value, DType); 4] {
    [
        (Value::from(true), DType::Bool),
        (Value::from(-7_i64), DType::Integer),
        (Value::from(0.5_f64), DType::Float),
        (Value::from(String::from("on")), DType::Text),
    ]
}

#[test]
fn every_dtype_round_trips_through_from_and_try_from() {
    for typed in [false, true] {
        assert_eq!(bool::try_from(Value::from(typed)), Ok(typed));
    }
    for typed in [i64::MIN, -1, 0, i64::MAX] {
        assert_eq!(i64::try_from(Value::from(typed)), Ok(typed));
    }
    for typed in [f64::MIN, -0.0, 0.0, 21.5, f64::INFINITY, f64::NEG_INFINITY] {
        let back = f64::try_from(Value::from(typed)).unwrap();
        assert_eq!(back.to_bits(), typed.to_bits());
    }
    for typed in ["", "boot", "é"] {
        assert_eq!(
            String::try_from(Value::from(typed.to_owned())),
            Ok(typed.to_owned())
        );
    }
}

#[test]
fn a_nan_round_trips_bit_for_bit_but_is_not_equal_to_itself() {
    let value = Value::from(f64::NAN);

    assert_ne!(value, value.clone());
    let back = f64::try_from(value).unwrap();
    assert_eq!(back.to_bits(), f64::NAN.to_bits());
}

#[test]
fn a_str_becomes_a_text_value() {
    assert_eq!(Value::from("boot"), Value::Text(String::from("boot")));
    assert_eq!(Value::from(""), Value::Text(String::new()));
}

#[test]
fn from_gives_the_variant_of_the_type() {
    assert_eq!(Value::from(true), Value::Bool(true));
    assert_eq!(Value::from(3_i64), Value::Integer(3));
    assert_eq!(Value::from(1.5_f64), Value::Float(1.5));
    assert_eq!(
        Value::from(String::from("a")),
        Value::Text(String::from("a"))
    );
}

#[test]
fn dtype_names_the_variant() {
    for (value, dtype) in one_of_each() {
        assert_eq!(value.dtype(), dtype, "{value:?}");
    }
}

#[test]
fn try_from_a_value_of_another_dtype_names_both_dtypes() {
    for (value, found) in one_of_each() {
        let refused = |expected: DType| {
            let error = match expected {
                DType::Bool => bool::try_from(value.clone()).err(),
                DType::Integer => i64::try_from(value.clone()).err(),
                DType::Float => f64::try_from(value.clone()).err(),
                DType::Text => String::try_from(value.clone()).err(),
                _ => unreachable!("the four dtypes are listed"),
            };
            (expected, error)
        };
        for (expected, error) in
            [DType::Bool, DType::Integer, DType::Float, DType::Text].map(refused)
        {
            if expected == found {
                assert_eq!(error, None, "{value:?} read as {expected}");
            } else {
                assert_eq!(error, Some(ValueTypeError { expected, found }), "{value:?}");
            }
        }
    }
}

#[test]
fn a_value_type_error_prints_both_dtypes() {
    let error = ValueTypeError {
        expected: DType::Integer,
        found: DType::Text,
    };
    let as_error: &dyn std::error::Error = &error;

    assert_eq!(as_error.to_string(), "a text value read as integer");
}

#[test]
fn temporal_on_a_point_is_its_instant_twice() {
    for instant in [i64::MIN, -1, 0, i64::MAX] {
        let point = TimePointEvent::new(instant, "a");
        assert_eq!(Temporal::start(&point), instant);
        assert_eq!(Temporal::end(&point), Some(instant));
    }
}

#[test]
fn temporal_on_an_interval_is_its_bounds() -> Result<(), IntervalError> {
    let span = TimeIntervalEvent::new(-5, 5, 'x')?;
    assert_eq!(Temporal::start(&span), -5);
    assert_eq!(Temporal::end(&span), Some(5));
    // The inherent methods still win on the event itself.
    assert_eq!(span.end(), 5);

    let to_the_end = TimeIntervalEvent::span(0, i64::MAX)?;
    assert_eq!(Temporal::end(&to_the_end), Some(i64::MAX));
    Ok(())
}

#[test]
fn temporal_on_an_event_delegates_to_its_shape() {
    let point = Event::Point(TimePointEvent::new(10, Value::from(1.5)));
    assert_eq!((point.start(), point.end()), (10, Some(10)));

    let closed = Event::Interval {
        start: 3,
        end: Some(8),
    };
    assert_eq!((closed.start(), closed.end()), (3, Some(8)));

    let open = Event::Interval {
        start: 3,
        end: None,
    };
    assert_eq!((open.start(), open.end()), (3, None));
}

#[test]
fn an_event_does_not_validate_its_bounds() {
    let backwards = Event::Interval {
        start: 8,
        end: Some(3),
    };
    assert_eq!((backwards.start(), backwards.end()), (8, Some(3)));

    let empty = Event::Interval {
        start: 3,
        end: Some(3),
    };
    assert_eq!((empty.start(), empty.end()), (3, Some(3)));
}

#[cfg(feature = "serde")]
mod serde_round_trips {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_value_is_saved_as_its_dtype_name_holding_the_value() {
        let saved = [
            json!({"bool": true}),
            json!({"integer": -7}),
            json!({"float": 0.5}),
            json!({"text": "on"}),
        ];
        for ((value, _), saved) in one_of_each().into_iter().zip(saved) {
            assert_eq!(serde_json::to_value(&value).unwrap(), saved);
            assert_eq!(serde_json::from_value::<Value>(saved).unwrap(), value);
        }
    }

    #[test]
    fn an_event_round_trips() {
        let events = [
            Event::Point(TimePointEvent::new(10, Value::from("boot"))),
            Event::Point(TimePointEvent::new(i64::MIN, Value::from(i64::MAX))),
            Event::Interval {
                start: 3,
                end: Some(8),
            },
            Event::Interval {
                start: 3,
                end: None,
            },
        ];
        for event in events {
            let saved = serde_json::to_value(&event).unwrap();
            assert_eq!(serde_json::from_value::<Event>(saved).unwrap(), event);
        }
    }

    #[test]
    fn an_event_is_saved_as_its_shape_name() {
        let open = Event::Interval {
            start: 3,
            end: None,
        };
        assert_eq!(
            serde_json::to_value(&open).unwrap(),
            json!({"interval": {"start": 3, "end": null}})
        );

        let point = Event::Point(TimePointEvent::new(10, Value::from(true)));
        assert_eq!(
            serde_json::to_value(&point).unwrap(),
            json!({"point": {"timestamp": 10, "value": {"bool": true}}})
        );
    }
}
