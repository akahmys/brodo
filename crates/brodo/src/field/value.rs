//! The values a field holds (ARCHITECTURE.md §4.8, ADR-0029): any plain-bytes type, the
//! types brodo stores, and a field of any of them.

use super::*;

/// A value a field holds (ARCHITECTURE.md §4.8): plain bytes, so that `freeze` can lay
/// it out and a view read it in place. Open to types outside brodo, which a field, its
/// parallel update, gathers and analyses take in memory; only a [`Stored`] type goes into a
/// frozen grid or a file (ADR-0029).
///
/// A method added to it later comes with a default, so that a type implementing it keeps
/// building. Its bounds are zerocopy 0.8's traits, which such a type derives: zerocopy is a
/// public dependency, and a release of it breaking 0.8 is taken in a major release of brodo.
pub trait Value:
    Copy + Send + Sync + 'static + FromBytes + IntoBytes + Immutable + KnownLayout
{
    /// Whether two values have the same bits.
    fn same_bits(&self, other: &Self) -> bool;
}

mod sealed {
    use super::{AnyField, Field};

    /// Keeps [`super::Stored`] to the types brodo names in its files, and wraps a field of
    /// one in its variant of [`AnyField`].
    pub trait Sealed: Sized {
        fn any(f: Field<Self>) -> AnyField;
        fn from_any(a: AnyField) -> Result<Field<Self>, AnyField>;
    }
    impl Sealed for f32 {
        fn any(f: Field<Self>) -> AnyField {
            AnyField::F32(f)
        }
        fn from_any(a: AnyField) -> Result<Field<Self>, AnyField> {
            if let AnyField::F32(f) = a { Ok(f) } else { Err(a) }
        }
    }
    impl Sealed for f64 {
        fn any(f: Field<Self>) -> AnyField {
            AnyField::F64(f)
        }
        fn from_any(a: AnyField) -> Result<Field<Self>, AnyField> {
            if let AnyField::F64(f) = a { Ok(f) } else { Err(a) }
        }
    }
    impl Sealed for u8 {
        fn any(f: Field<Self>) -> AnyField {
            AnyField::U8(f)
        }
        fn from_any(a: AnyField) -> Result<Field<Self>, AnyField> {
            if let AnyField::U8(f) = a { Ok(f) } else { Err(a) }
        }
    }
    impl Sealed for u32 {
        fn any(f: Field<Self>) -> AnyField {
            AnyField::U32(f)
        }
        fn from_any(a: AnyField) -> Result<Field<Self>, AnyField> {
            if let AnyField::U32(f) = a { Ok(f) } else { Err(a) }
        }
    }
    impl Sealed for [f32; 3] {
        fn any(f: Field<Self>) -> AnyField {
            AnyField::F32x3(f)
        }
        fn from_any(a: AnyField) -> Result<Field<Self>, AnyField> {
            if let AnyField::F32x3(f) = a { Ok(f) } else { Err(a) }
        }
    }
    impl Sealed for [f64; 3] {
        fn any(f: Field<Self>) -> AnyField {
            AnyField::F64x3(f)
        }
        fn from_any(a: AnyField) -> Result<Field<Self>, AnyField> {
            if let AnyField::F64x3(f) = a { Ok(f) } else { Err(a) }
        }
    }
}

/// A value type brodo's frozen grids and files hold, each named in them by its code
/// (docs/formats.md §1.1, ADR-0056).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ValueType {
    /// `f32`, code 1.
    F32,
    /// `f64`, code 2.
    F64,
    /// `u8`, code 3.
    U8,
    /// `u32`, code 4.
    U32,
    /// `[f32; 3]`, code 5.
    F32x3,
    /// `[f64; 3]`, code 6, read by brodo from 0.3.0 on (ADR-0029).
    F64x3,
}

impl ValueType {
    /// The number naming the type in a frozen grid's header and a cache file's directory.
    pub const fn code(self) -> u32 {
        match self {
            ValueType::F32 => 1,
            ValueType::F64 => 2,
            ValueType::U8 => 3,
            ValueType::U32 => 4,
            ValueType::F32x3 => 5,
            ValueType::F64x3 => 6,
        }
    }

    /// The type a code names; none for a code no type has.
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            1 => Some(ValueType::F32),
            2 => Some(ValueType::F64),
            3 => Some(ValueType::U8),
            4 => Some(ValueType::U32),
            5 => Some(ValueType::F32x3),
            6 => Some(ValueType::F64x3),
            _ => None,
        }
    }

    /// The type's name, as Rust writes it: `f32`, `[f32; 3]`.
    pub const fn name(self) -> &'static str {
        match self {
            ValueType::F32 => "f32",
            ValueType::F64 => "f64",
            ValueType::U8 => "u8",
            ValueType::U32 => "u32",
            ValueType::F32x3 => "[f32; 3]",
            ValueType::F64x3 => "[f64; 3]",
        }
    }
}

impl std::fmt::Display for ValueType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// A field of any [`Stored`] type, the type known at run time: a grid read from a file
/// whose value type the reader did not choose (ADR-0056).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum AnyField {
    /// Of `f32`.
    F32(Field<f32>),
    /// Of `f64`.
    F64(Field<f64>),
    /// Of `u8`.
    U8(Field<u8>),
    /// Of `u32`.
    U32(Field<u32>),
    /// Of `[f32; 3]`.
    F32x3(Field<[f32; 3]>),
    /// Of `[f64; 3]`.
    F64x3(Field<[f64; 3]>),
}

impl AnyField {
    /// Its values' type.
    pub fn value_type(&self) -> ValueType {
        match self {
            AnyField::F32(_) => ValueType::F32,
            AnyField::F64(_) => ValueType::F64,
            AnyField::U8(_) => ValueType::U8,
            AnyField::U32(_) => ValueType::U32,
            AnyField::F32x3(_) => ValueType::F32x3,
            AnyField::F64x3(_) => ValueType::F64x3,
        }
    }
}

impl<T: Stored> From<Field<T>> for AnyField {
    fn from(f: Field<T>) -> Self {
        T::any(f)
    }
}

/// The field, if it holds values of `T`; otherwise the `AnyField` back, unchanged.
impl<T: Stored> TryFrom<AnyField> for Field<T> {
    type Error = AnyField;

    fn try_from(a: AnyField) -> Result<Self, AnyField> {
        T::from_any(a)
    }
}

/// A value type brodo's frozen grids and files hold, named by its [`ValueType`]
/// (docs/formats.md §1.1). Sealed, so that a file holds only codes every build reads, and
/// no other type takes one of them (ADR-0029).
///
/// ```compile_fail
/// #[derive(Clone, Copy, zerocopy::FromBytes, zerocopy::IntoBytes, zerocopy::Immutable, zerocopy::KnownLayout)]
/// #[repr(transparent)]
/// struct Count(i32);
/// impl brodo::field::Value for Count {
///     fn same_bits(&self, other: &Self) -> bool { self.0 == other.0 }
/// }
/// impl brodo::field::Stored for Count {
///     const VALUE_TYPE: brodo::field::ValueType = brodo::field::ValueType::F32;
/// }
/// ```
pub trait Stored: Value + sealed::Sealed {
    /// The type, by which its code is written.
    const VALUE_TYPE: ValueType;
}

impl Value for f32 {
    fn same_bits(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl Stored for f32 {
    const VALUE_TYPE: ValueType = ValueType::F32;
}

impl Value for f64 {
    fn same_bits(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl Stored for f64 {
    const VALUE_TYPE: ValueType = ValueType::F64;
}

impl Value for u8 {
    fn same_bits(&self, other: &Self) -> bool {
        self == other
    }
}

impl Stored for u8 {
    const VALUE_TYPE: ValueType = ValueType::U8;
}

impl Value for u32 {
    fn same_bits(&self, other: &Self) -> bool {
        self == other
    }
}

impl Stored for u32 {
    const VALUE_TYPE: ValueType = ValueType::U32;
}

impl Value for [f32; 3] {
    fn same_bits(&self, other: &Self) -> bool {
        self.iter().zip(other).all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl Stored for [f32; 3] {
    const VALUE_TYPE: ValueType = ValueType::F32x3;
}

impl Value for [f64; 3] {
    fn same_bits(&self, other: &Self) -> bool {
        self.iter().zip(other).all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl Stored for [f64; 3] {
    const VALUE_TYPE: ValueType = ValueType::F64x3;
}

/// Work done for one stored type, chosen at run time (`with_type`).
pub(crate) trait ForType {
    type Out;
    fn run<T: Stored>(self) -> Self::Out;
}

/// `work` run for the stored type `value_type`.
pub(crate) fn with_type<W: ForType>(value_type: ValueType, work: W) -> W::Out {
    match value_type {
        ValueType::F32 => work.run::<f32>(),
        ValueType::F64 => work.run::<f64>(),
        ValueType::U8 => work.run::<u8>(),
        ValueType::U32 => work.run::<u32>(),
        ValueType::F32x3 => work.run::<[f32; 3]>(),
        ValueType::F64x3 => work.run::<[f64; 3]>(),
    }
}
