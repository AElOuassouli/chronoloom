//! The main abstraction of the crate: a system of streams and the processors
//! that derive new streams from them.

#[cfg(doc)]
use crate::processor::Processor;
use crate::store::Store;

use super::pipeline::Pipeline;

/// The streams of a subject and the processors that derive new streams from
/// them, kept up to date as data arrives.
///
/// # Streams and derived streams
///
/// A stream system holds two kinds of member, each under its own [`Key`](crate::Key):
///
/// - **Streams**, the raw data: point sequences of a basic value type (see
///   [`PointValue`](crate::PointValue)) and timelines, with their extent. They are what is
///   recorded into.
/// - **Derived streams**, each the output of one [`Processor`]. They are
///   read-only and always current: whenever a stream a processor reads
///   changes, the system evaluates that processor again, and then every
///   processor that reads its output, if that output changed, so a derived stream never goes stale.
///   Recording into one is [`UpdateError::Derived`].
///
/// A recorded stream always stays as it was recorded: no processor rewrites
/// it. Cleaning a stream is a processor writing a new derived stream, such as
/// `motion.clean`, which then follows every change to `motion`; a processor
/// reading its own output is a cycle ([`ProcessError::Cycle`]).
///
/// Reading is the same for all: [`get`](StreamSystem::get),
/// [`points`](StreamSystem::points) and [`intervals`](StreamSystem::intervals)
/// look a key up wherever it is, and [`is_derived`](StreamSystem::is_derived)
/// and [`producer`](StreamSystem::producer) tell them apart.
///
/// # Processors
///
/// A [`Processor`] is one recipe: the inputs it reads, a formula over them,
/// and the key of the one output it produces. The system holds a list of them.
/// A processor may read streams and the outputs of processors added before
/// it; reading a key the system does not hold is refused when it is added, and
/// a stream or a processor another processor reads cannot be removed. The list
/// is therefore always in an order where every processor comes after what it
/// reads, and the system evaluates it in that order.
///
/// # Changes
///
/// The system holds a dataset whole. An [`update`](StreamSystem::update)
/// records its points and evaluates again the processors that read what
/// changed, directly or through the output of a processor that changed, and
/// no others. The [`Report`] it returns names the derived streams whose
/// content changed.
///
/// Every change is all or nothing: if recording, or evaluating any processor
/// it affects, fails, the system is left as it was.
///
/// ```
/// use chronoloom::processor::Processor;
/// use chronoloom::stream_system::{StreamSystem, Update};
/// use chronoloom::{Condition, Formula, Pattern, TimeIntervalEvent, TimeIntervalSequence};
/// use chronoloom::{TimePointEvent, TimePointSequence};
///
/// let mut room = StreamSystem::new();
/// room.insert_stream("motion", TimePointSequence::<String>::new("motion"))?;
/// room.insert_stream("door", TimeIntervalSequence::from_spans("door", vec![
///     TimeIntervalEvent::span(40, 50)?,
/// ]))?;
///
/// // Present between a start of motion and the next end.
/// room.add_processor(Processor::new("presence", Formula::between(
///     Pattern::new("motion", Condition::Equals("start".to_owned())),
///     Pattern::new("motion", Condition::Equals("end".to_owned())),
/// )))?;
/// // Occupied while present or while the door is open: reads an output.
/// room.add_processor(Processor::new(
///     "occupied",
///     Formula::state("presence").or(Formula::state("door")),
/// ))?;
///
/// // New motion: both derived streams follow.
/// let mut update = Update::new();
/// update.points("motion", [
///     TimePointEvent::new(10, "start".to_owned()),
///     TimePointEvent::new(25, "end".to_owned()),
/// ]);
/// let report = room.update(update)?;
/// assert!(report.changed().contains("presence") && report.changed().contains("occupied"));
/// assert_eq!(room.intervals("presence").unwrap()[0].bounds(), (10, 25));
/// assert_eq!(room.intervals("occupied").unwrap().len(), 2);
///
/// // Derived streams are read-only.
/// let mut into_derived = Update::new();
/// into_derived.spans("presence", [TimeIntervalEvent::span(0, 5)?]);
/// assert!(room.update(into_derived).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// [`Report`]: super::Report
/// [`UpdateError::Derived`]: super::UpdateError::Derived
/// [`ProcessError::Cycle`]: crate::processing::ProcessError::Cycle
#[derive(Debug, Clone, PartialEq)]
pub struct StreamSystem {
    /// Streams and derived streams together, so that a processor reads both
    /// the same way.
    pub(super) members: Store,
    /// The processors, each after what it reads.
    pub(super) pipeline: Pipeline,
}
