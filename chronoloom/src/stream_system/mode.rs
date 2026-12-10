//! The mode of a stream system.

/// How a [`StreamSystem`] takes its data: as a dataset held whole, or as
/// data still arriving.
///
/// Every function that changes or evaluates a system matches on its mode.
/// Live mode is a placeholder for now: it behaves exactly as batch mode, so a
/// `Live` system answers every change as a `Batch` one does.
///
/// [`StreamSystem`]: crate::StreamSystem
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum DatasetMode {
    /// A dataset held whole.
    #[default]
    Batch,
    /// Data still arriving; for now, the same as [`Batch`](DatasetMode::Batch).
    Live,
}
