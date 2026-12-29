//! Set of traits similar to [`PartialEq`] and [`PartialOrd`] from `std::cmp`
//! which can be implemented on a [`FieldType`] to allow comparing its value with sql.
//!
//! Also contains more traits corresponding to other sql comparison operators.
//!
//! ## Using
//! Don't call the traits' methods directly. Instead use the corresponding method on [`FieldProxy`].
//! Otherwise the assumptions an implementation is allowed to make, might be violated.
//!
//! ## Implementing
//! - Each method takes an [`FieldProxy`]; an implementation may assume that the access' field's type
//!   matches the type the trait is implemented on. This isn't enforced using trait bounds (yet?) to reduce complexity.

use super::FieldType;
use crate::expr::Expr;
use crate::fields::proxy::FieldProxy;
use crate::fields::proxy::FieldProxyImpl;
use crate::internal::field::Field;
use crate::internal::field::SingleColumnField;

/// Trait for equality comparisons.
///
/// **Read module notes, before using.**
pub trait FieldEq<'rhs, Rhs, Any = ()>: FieldType {
    /// Compare the field to another value using `==`
    fn field_equals<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;

    /// Compare the field to another value using `!=`
    fn field_not_equals<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs> {
        Self::field_equals(field, value).not()
    }
}

/// Trait for field types that form an order.
///
/// **Read module notes, before using.**
pub trait FieldOrd<'rhs, Rhs, Any = ()>: FieldType {
    /// Compare the field to another value using `<`
    fn field_less_than<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;

    /// Compare the field to another value using `<=`
    fn field_less_equals<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;

    /// Compare the field to another value using `<`
    fn field_greater_than<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;

    /// Compare the field to another value using `>=`
    fn field_greater_equals<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;
}

/// Trait for field types to implement sql's `LIKE` comparison.
///
/// **Read module notes, before using.**
pub trait FieldLike<'rhs, Rhs, Any = ()>: FieldType {
    /// Compare the field to another value using `LIKE`
    fn field_like<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;

    /// Compare the field to another value using `NOT LIKE`
    fn field_not_like<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs> {
        Self::field_like(field, value).not()
    }
}

/// Trait for field types to implement sql's `REGEXP` comparison.
///
/// **Read module notes, before using.**
pub trait FieldRegexp<'rhs, Rhs, Any = ()>: FieldType {
    /// Compare the field to another value using `REGEXP`
    fn field_regexp<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;

    /// Compare the field to another value using `NOT REGEXP`
    fn field_not_regexp<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs> {
        Self::field_regexp(field, value).not()
    }
}

/// Trait for field types to implement sql's `IN` comparison.
///
/// **Read module notes, before using.**
pub trait FieldIn<'rhs, Rhs, Any = ()>: FieldType {
    /// Compare the field to another value using `IN`
    fn field_in<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;

    /// Compare the field to another value using `NOT IN`
    fn field_not_in<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs> {
        Self::field_in(field, value).not()
    }
}

/// Trait for field types to implement postgresql's `ILIKE` comparison.
///
/// **Read module notes, before using.**
#[cfg(feature = "postgres-only")]
pub trait FieldILike<'rhs, Rhs, Any = ()>: FieldType {
    /// Compare the field to another value using `LIKE`
    fn field_ilike<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs>;

    /// Compare the field to another value using `NOT LIKE`
    fn field_not_ilike<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs> {
        Self::field_ilike(field, value).not()
    }
}

// TODO: null check, BETWEEN, IN

// Impl FieldEq<FieldProxy> iff FieldEq<Self>
impl<'rhs, I2, T> FieldEq<'rhs, FieldProxy<I2>> for T
where
    T: FieldEq<'rhs, T>,
    I2: FieldProxyImpl<Field: Field<Type = T> + SingleColumnField>,
{
    fn field_equals<I: FieldProxyImpl>(field: FieldProxy<I>, value: FieldProxy<I2>) -> Expr<'rhs> {
        Expr::equals(field.into(), value.into())
    }

    fn field_not_equals<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: FieldProxy<I2>,
    ) -> Expr<'rhs> {
        Expr::not_equals(field.into(), value.into())
    }
}

/// Provides the "default" implementation of [`FieldOrd`].
///
/// It takes
/// - the left hand side type i.e. type to implement on
/// - the right hand side (use `'rhs` a lifetime if required)
/// - a closure to convert the right hand side into a [`Value`]
#[doc(hidden)]
#[allow(non_snake_case)] // makes it clearer that a trait and which trait is meant
#[deprecated(note = "Use `SimpleFieldOrd` instead")]
#[macro_export]
macro_rules! impl_FieldOrd {
    ($lhs:ty, $rhs:ty, $into_value:expr) => {
        impl<'rhs> $crate::fields::traits::cmp::FieldOrd<'rhs, $rhs> for $lhs {
            fn field_less_than<I: $crate::fields::proxy::FieldProxyImpl>(
                field: $crate::fields::proxy::FieldProxy<I>,
                value: $rhs,
            ) -> $crate::expr::Expr<'rhs> {
                $crate::expr::Expr::less_than(
                    field.into(),
                    #[allow(clippy::redundant_closure_call)] // clean way to pass code to a macro
                    $into_value(value),
                )
            }

            fn field_less_equals<I: $crate::fields::proxy::FieldProxyImpl>(
                field: $crate::fields::proxy::FieldProxy<I>,
                value: $rhs,
            ) -> $crate::expr::Expr<'rhs> {
                $crate::expr::Expr::less_equals(
                    field.into(),
                    #[allow(clippy::redundant_closure_call)] // clean way to pass code to a macro
                    $into_value(value),
                )
            }

            fn field_greater_than<I: $crate::fields::proxy::FieldProxyImpl>(
                field: $crate::fields::proxy::FieldProxy<I>,
                value: $rhs,
            ) -> $crate::expr::Expr<'rhs> {
                $crate::expr::Expr::greater_than(
                    field.into(),
                    #[allow(clippy::redundant_closure_call)] // clean way to pass code to a macro
                    $into_value(value),
                )
            }

            fn field_greater_equals<I: $crate::fields::proxy::FieldProxyImpl>(
                field: $crate::fields::proxy::FieldProxy<I>,
                value: $rhs,
            ) -> $crate::expr::Expr<'rhs> {
                $crate::expr::Expr::greater_equals(
                    field.into(),
                    #[allow(clippy::redundant_closure_call)] // clean way to pass code to a macro
                    $into_value(value),
                )
            }
        }
    };
}

// Impl FieldOrd<FieldProxy> iff FieldOrd<Self>
impl<'rhs, I2, T> FieldOrd<'rhs, FieldProxy<I2>> for T
where
    T: FieldOrd<'rhs, T>,
    I2: FieldProxyImpl<Field: Field<Type = T> + SingleColumnField>,
{
    fn field_less_than<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: FieldProxy<I2>,
    ) -> Expr<'rhs> {
        Expr::less_than(field.into(), value.into())
    }

    fn field_less_equals<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: FieldProxy<I2>,
    ) -> Expr<'rhs> {
        Expr::less_equals(field.into(), value.into())
    }

    fn field_greater_than<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: FieldProxy<I2>,
    ) -> Expr<'rhs> {
        Expr::greater_than(field.into(), value.into())
    }

    fn field_greater_equals<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: FieldProxy<I2>,
    ) -> Expr<'rhs> {
        Expr::greater_equals(field.into(), value.into())
    }
}
