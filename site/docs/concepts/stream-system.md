# Stream system

## Streams under names

A stream system is a set of streams. Each stream is a sequence with a name that is unique in the system, such as
`Sensor1` or `Sensor2`. The name and the attribute differ: the name says which stream it is, the attribute what
it records, so several streams may share an attribute. `Sensor1` and `Sensor2` can both measure the temperature.

The streams of a system may differ in primitive and in value type, such as the temperature as time points beside a
sequence of intervals for when a door was open. In the crate, a stream's name is its label; with one stream per
attribute, the guide's examples name each stream after its attribute, such as `temperature`.
