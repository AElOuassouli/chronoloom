//! Parked: `While`, the sample-and-hold operator, kept here as it was for the
//! operator rework to start from. With a timeout it reads the silence between
//! a timeout and the next sample as known inactive, which is wrong, so no
//! formula builds it: nothing in the crate calls it.

mod r#while;
