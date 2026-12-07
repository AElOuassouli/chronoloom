# Time

## Discrete time

Time is discrete: an instant is an integer, a count of ticks, $T = \mathbb{Z}$, stored on 64 bits. Negative
instants are ordinary.

## The tick

The tick is an arbitrary time unit that the caller chooses: a second, a millisecond, a day, one sample. The
library never knows it: it only compares, shifts and subtracts instants.
