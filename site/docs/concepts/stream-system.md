# Stream system

## Streams under labels

A stream system is a set of streams: it maps labels to sequences. Each stream is a sequence under its label,
which is unique in the system, such as `temperature` or `door open`. The label says what the stream records and
which stream it is, so a system holds a label once.

The streams of a system may differ in primitive and in value type, such as the temperature as time points beside a
sequence of intervals for when a door was open.
