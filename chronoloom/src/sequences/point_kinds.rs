//! The value kinds a point may carry, listed once.
//!
//! Every type that holds points of any kind (a point sequence of a system, the
//! points an update waits to record) is an enum with one variant per kind,
//! named after its [`Kind`](super::Kind) variant. The enums, their `kind`, the
//! seal of [`PointValue`](super::PointValue) and every match over a kind are
//! written from the list in [`point_kinds`], so a new kind is a `Kind` variant,
//! a `PointValue` impl and one line there, and every exhaustive match follows.

/// Call `$callback! { [arguments] Variant(type), … }` with every point kind:
/// its [`Kind`](super::Kind) variant and its value type. The one list of kinds.
macro_rules! point_kinds {
    ($($callback:ident)::+, $($arguments:tt)*) => {
        $($callback)::+! {
            [$($arguments)*]
            Bool(bool),
            Integer(i64),
            Float(f64),
            Text(String),
        }
    };
}

/// Declare an enum with one variant per kind, each holding `$holder<type>`,
/// with a `kind()` naming the variant's [`Kind`](super::Kind).
macro_rules! kinded_enum_with {
    (
        [$(#[$meta:meta])* $name:ident, $holder:ident]
        $($variant:ident($value:ty),)*
    ) => {
        $(#[$meta])*
        pub enum $name {
            $(
                #[doc = concat!("`", stringify!($value), "` points.")]
                $variant($holder<$value>),
            )*
        }

        impl $name {
            /// The kind of the points held.
            pub(crate) const fn kind(&self) -> $crate::sequences::Kind {
                match self {
                    $(Self::$variant(_) => $crate::sequences::Kind::$variant,)*
                }
            }
        }
    };
}

/// Declare an enum with one variant per kind, each holding `$holder<type>`:
/// `kinded_enum!(#[derive(Clone)] Points, TimePointSequence)`.
macro_rules! kinded_enum {
    ($(#[$meta:meta])* $name:ident, $holder:ident) => {
        $crate::sequences::point_kinds!(
            crate::sequences::kinded_enum_with,
            $(#[$meta])* $name, $holder
        );
    };
}

/// The `match` of [`match_points`] over the listed kinds.
macro_rules! match_points_with {
    ([$enum:ident, $value:expr, $typed:pat => $body:expr] $($variant:ident($type:ty),)*) => {
        match $value {
            $($enum::$variant($typed) => $body,)*
        }
    };
}

/// Run `$body` on the typed content of `$value`, an enum declared with
/// [`kinded_enum`], whatever its kind:
/// `match_points!(Points, &self.0, typed => typed.len())`. `$body` is
/// compiled once per kind, so it may call generic code over
/// [`PointValue`](super::PointValue).
macro_rules! match_points {
    ($enum:ident, $value:expr, $typed:pat => $body:expr) => {
        $crate::sequences::point_kinds!(
            crate::sequences::match_points_with,
            $enum, $value, $typed => $body
        )
    };
}

pub(crate) use {kinded_enum, kinded_enum_with, match_points, match_points_with, point_kinds};
