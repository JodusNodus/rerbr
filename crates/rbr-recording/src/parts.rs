//! The parts a record of named values is made of: each written and read field by field in one listed order
//! ([`parts!`]), so a value cannot be written in one place and read in another, and a field left out does not compile.

use crate::live::{put, Fields};

/// A value with a place in a record.
pub trait Part: Sized {
    /// Appends it to `out`.
    fn put(&self, out: &mut Vec<u8>);
    /// Takes it from the front of `from`; `None` past its end.
    fn take(from: &mut Fields) -> Option<Self>;
}

impl Part for u32 {
    fn put(&self, out: &mut Vec<u8>) {
        put(out, [*self]);
    }

    fn take(from: &mut Fields) -> Option<Self> {
        from.u32()
    }
}

/// A type that a u32 holds.
macro_rules! word {
    ($($kind:ty: $to:expr, $of:expr;)+) => {$(
        impl Part for $kind {
            fn put(&self, out: &mut Vec<u8>) {
                put(out, [$to(*self)]);
            }

            fn take(from: &mut Fields) -> Option<Self> {
                from.u32().map($of)
            }
        }
    )+};
}

word! {
    f32: f32::to_bits, f32::from_bits;
    i32: i32::cast_unsigned, u32::cast_signed;
    bool: u32::from, |word| word != 0;
}

impl<T: Part, const N: usize> Part for [T; N] {
    fn put(&self, out: &mut Vec<u8>) {
        self.iter().for_each(|part| part.put(out));
    }

    fn take(from: &mut Fields) -> Option<Self> {
        let parts = std::array::from_fn(|_| T::take(from));
        parts.iter().all(Option::is_some).then(|| parts.map(|part| part.expect("every part is there")))
    }
}

impl<T: Part> Part for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.is_some().put(out);
        self.iter().for_each(|part| part.put(out));
    }

    fn take(from: &mut Fields) -> Option<Self> {
        if bool::take(from)? {
            T::take(from).map(Some)
        } else {
            Some(None)
        }
    }
}

/// [`Part`] for structs of parts, from their fields.
macro_rules! parts {
    ($($name:ty { $($field:ident),+ $(,)? })+) => {$(
        impl $crate::parts::Part for $name {
            fn put(&self, out: &mut Vec<u8>) {
                $($crate::parts::Part::put(&self.$field, out);)+
            }

            fn take(from: &mut $crate::live::Fields) -> Option<Self> {
                Some(Self { $($field: $crate::parts::Part::take(from)?),+ })
            }
        }
    )+};
}

/// The [`Record`](crate::live::Record) of a [`Part`] under a tag.
macro_rules! part_record {
    ($name:ty, $tag:expr) => {
        impl $crate::live::Record for $name {
            const TAG: [u8; 4] = *$tag;

            fn write(&self, out: &mut Vec<u8>) {
                $crate::parts::Part::put(self, out);
            }

            fn read(payload: &mut $crate::live::Fields) -> Option<Self> {
                $crate::parts::Part::take(payload)
            }
        }
    };
}

pub(crate) use {part_record, parts};
