//! Various helper for implementing the `FieldType` traits

use crate::expr::Expr;
use crate::fields::proxy;
use crate::fields::traits::into_value::IntoValue;
use crate::fields::traits::FieldEq;
#[cfg(feature = "postgres-only")]
use crate::fields::traits::FieldILike;
use crate::fields::traits::FieldIn;
use crate::fields::traits::FieldLike;
use crate::fields::traits::FieldOrd;
use crate::fields::traits::FieldType;

/// A simpler alternative to [`FieldEq`]
///
/// `Rhs` should implement [`IntoValue`] in order to be useful.
pub trait SimpleFieldEq<Rhs = Self> {}
impl<'rhs, Rhs, T> FieldEq<'rhs, Rhs, private::Private> for T
where
    Rhs: IntoValue<'rhs>,
    T: SimpleFieldEq<Rhs> + FieldType,
{
    fn field_equals<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::equals(field.into(), value.into_value().into())
    }

    fn field_not_equals<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::not_equals(field.into(), value.into_value().into())
    }
}

/// A simpler alternative to [`FieldOrd`]
///
/// `Rhs` should implement [`IntoValue`] in order to be useful.
pub trait SimpleFieldOrd<Rhs = Self> {}
impl<'rhs, Rhs, T> FieldOrd<'rhs, Rhs, private::Private> for T
where
    Rhs: IntoValue<'rhs>,
    T: SimpleFieldOrd<Rhs> + FieldType,
{
    fn field_less_than<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::less_than(field.into(), value.into_value().into())
    }

    fn field_less_equals<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::less_equals(field.into(), value.into_value().into())
    }

    fn field_greater_than<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::greater_than(field.into(), value.into_value().into())
    }

    fn field_greater_equals<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::greater_equals(field.into(), value.into_value().into())
    }
}

/// A simpler alternative to [`FieldLike`]
///
/// `Rhs` should implement [`IntoValue`] in order to be useful.
pub trait SimpleFieldLike<Rhs = Self> {}
impl<'rhs, Rhs, T> FieldLike<'rhs, Rhs, private::Private> for T
where
    Rhs: IntoValue<'rhs>,
    T: SimpleFieldLike<Rhs> + FieldType,
{
    fn field_like<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::like(field.into(), value.into_value().into())
    }

    fn field_not_like<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::not_like(field.into(), value.into_value().into())
    }
}

/// A simpler alternative to [`FieldIn`]
///
/// `Rhs` should implement [`IntoValue`] in order to be useful.
pub trait SimpleFieldIn<RhsItem = Self> {}
impl<'rhs, Rhs, T> FieldIn<'rhs, Rhs, private::Private> for T
where
    Rhs: IntoIterator,
    Rhs::Item: IntoValue<'rhs>,
    T: SimpleFieldIn<Rhs::Item> + FieldType,
{
    fn field_in<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        let args = value
            .into_iter()
            .map(|x| Expr::equals(field.into(), x.into_value().into()));
        Expr::or(args).unwrap_or(Expr::FALSE)
    }

    fn field_not_in<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        let args = value
            .into_iter()
            .map(|x| Expr::not_equals(field.into(), x.into_value().into()));
        Expr::and(args).unwrap_or(Expr::TRUE)
    }
}

/// A simpler alternative to [`FieldILike`]
///
/// `Rhs` should implement [`IntoValue`] in order to be useful.
#[cfg(feature = "postgres-only")]
pub trait SimpleFieldILike<Rhs = Self> {}
#[cfg(feature = "postgres-only")]
impl<'rhs, Rhs, T> FieldILike<'rhs, Rhs, private::Private> for T
where
    Rhs: IntoValue<'rhs>,
    T: SimpleFieldLike<Rhs> + FieldType,
{
    fn field_ilike<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::ilike(field.into(), value.into_value().into())
    }

    fn field_not_ilike<I: proxy::FieldProxyImpl>(
        field: proxy::FieldProxy<I>,
        value: Rhs,
    ) -> Expr<'rhs, I::Origin> {
        Expr::not_ilike(field.into(), value.into_value().into())
    }
}

mod private {
    pub struct Private;
}
