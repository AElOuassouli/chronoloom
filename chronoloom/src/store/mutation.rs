//! Changing a system: which sequences it holds, and recording events into
//! them as they arrive.

use crate::sequences::interval::{sort_inputs, TimelineInput};
use crate::sequences::Extent;

use super::{Key, Member, RecordError, Sequence, Store};
use crate::stream_system::update::Pending;
use crate::stream_system::Update;

impl Store {
    /// Add a sequence under `key`, returning whichever sequence that key filed
    /// before.
    pub fn insert(
        &mut self,
        key: impl Into<Key>,
        sequence: impl Into<Sequence>,
    ) -> Option<Sequence> {
        let member = Member {
            sequence: sequence.into(),
            derived: false,
        };

        self.members
            .insert(key.into(), member)
            .map(|replaced| replaced.sequence)
    }

    /// Add a sequence written by a processor under `key`, as [`insert`] does
    /// but marking the member as derived.
    ///
    /// [`insert`]: Store::insert
    pub(crate) fn insert_derived(&mut self, key: Key, sequence: Sequence) {
        let derived = Member {
            sequence,
            derived: true,
        };
        self.members.insert(key, derived);
    }

    /// Mark the member under `key` as no longer derived, because its data has
    /// been recorded into.
    fn forget_derivation(&mut self, key: &str) {
        if let Some(member) = self.members.get_mut(key) {
            member.derived = false;
        }
    }

    /// Replace the attribute of the sequence for `key`, keeping its key and its
    /// data.
    ///
    /// A timeline's [`transformation`] is reset, as [`set_attribute`] does.
    ///
    /// # Errors
    ///
    /// [`RecordError::Unknown`] if no sequence is for `key`; nothing changes.
    ///
    /// [`set_attribute`]: crate::sequences::TimeIntervalSequence::set_attribute
    /// [`transformation`]: crate::sequences::TimeIntervalSequence::transformation
    pub fn relabel(&mut self, key: &str, attribute: impl Into<String>) -> Result<(), RecordError> {
        match self.member_mut(key)? {
            Sequence::TimePoint(points) => points.set_attribute(attribute.into()),
            Sequence::TimeInterval(timeline) => timeline.set_attribute(attribute),
        }

        Ok(())
    }

    /// Take the sequence for `key` out of the system.
    pub fn remove(&mut self, key: &str) -> Option<Sequence> {
        self.members.remove(key).map(|member| member.sequence)
    }

    /// Record every event in `update`, all or nothing.
    ///
    /// Every push in the update is checked against its sequence before anything
    /// is recorded, so an update that fails leaves the system exactly as it was.
    /// Each push of points then goes in through its sequence's `Extend`, which
    /// reorders only when the arrivals broke the time order — so an update of
    /// in-order events costs no sorting, and is cheaper than recording them one
    /// by one. The spans, starts and ends for one timeline, from every push to
    /// its key, are added together in time order (see [`Update`]).
    ///
    /// # Errors
    ///
    /// The first push, in push order, whose key is unknown or holds the other
    /// shape or value type, then the first timeline, in the order of its first
    /// push, that refuses its spans, starts or ends
    /// ([`RecordError::Timeline`]).
    pub fn record_update(&mut self, update: Update) -> Result<(), RecordError> {
        for (key, pending) in &update.chunks {
            self.check(key.as_str(), pending)?;
        }

        let mut points = Vec::new();
        let mut timelines: Vec<(Key, Vec<TimelineInput>)> = Vec::new();
        for (key, pending) in update.chunks {
            match pending {
                Pending::Points(events) => points.push((key, events)),
                Pending::Timeline(inputs) => {
                    match timelines.iter_mut().find(|(known, _)| *known == key) {
                        Some((_, gathered)) => gathered.extend(inputs),
                        None => timelines.push((key, inputs)),
                    }
                }
            }
        }

        for (key, inputs) in &mut timelines {
            sort_inputs(inputs);
            self.intervals(key.as_str())
                .expect("every push was checked against its sequence above")
                .check_inputs(inputs)
                .map_err(|error| RecordError::Timeline {
                    key: key.as_str().to_owned(),
                    error,
                })?;
        }

        for (key, events) in points {
            let Sequence::TimePoint(sequence) =
                self.member_mut(key.as_str()).expect("checked above")
            else {
                unreachable!("every push was checked against its sequence above");
            };
            events.record_into(sequence.as_erased_mut());
            self.forget_derivation(key.as_str());
        }
        for (key, inputs) in timelines {
            let Sequence::TimeInterval(timeline) =
                self.member_mut(key.as_str()).expect("checked above")
            else {
                unreachable!("every push was checked against its sequence above");
            };
            timeline.add_inputs(inputs);
            self.forget_derivation(key.as_str());
        }

        Ok(())
    }

    /// Whether `pending` could be recorded into the sequence for `key`.
    fn check(&self, key: &str, pending: &Pending) -> Result<(), RecordError> {
        let member = self.members.get(key).ok_or_else(|| unknown(key))?;

        match (&member.sequence, pending) {
            (Sequence::TimePoint(points), Pending::Points(events)) => {
                if events.fits(&*points.0) {
                    Ok(())
                } else {
                    Err(RecordError::ValueTypeMismatch {
                        key: key.to_owned(),
                        expected: points.value_type_name(),
                        found: events.value_type_name(),
                    })
                }
            }
            (Sequence::TimeInterval(_), Pending::Timeline(_)) => Ok(()),
            _ => Err(shape_mismatch(key)),
        }
    }

    /// The sequence for `key`, for recording into.
    fn member_mut(&mut self, key: &str) -> Result<&mut Sequence, RecordError> {
        self.members
            .get_mut(key)
            .map(|member| &mut member.sequence)
            .ok_or_else(|| unknown(key))
    }
}

fn unknown(key: &str) -> RecordError {
    RecordError::Unknown {
        key: key.to_owned(),
    }
}

fn shape_mismatch(key: &str) -> RecordError {
    RecordError::ShapeMismatch {
        key: key.to_owned(),
    }
}

impl Store {
    /// Narrow every member's extent to its overlap with `extent`, cutting the
    /// data outside it.
    pub fn observe(&mut self, extent: &Extent) {
        for member in self.members.values_mut() {
            match &mut member.sequence {
                Sequence::TimePoint(points) => points.as_erased_mut().observe(extent),
                Sequence::TimeInterval(timeline) => timeline.observe(extent),
            }
        }
    }
}
