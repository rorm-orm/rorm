use rorm_db::row::RowError;
use rorm_db::sql::value::NullType;
use rorm_db::Row;

use crate::const_fn;
use crate::expr::Expr;
use crate::fields::proxy;
use crate::fields::proxy::FieldProxy;
use crate::fields::proxy::FieldProxyImpl;
use crate::fields::traits::into_value::IntoValue;
use crate::fields::traits::simple::SimpleFieldIn;
use crate::fields::traits::simple::SimpleFieldOrd;
use crate::fields::traits::Array;
use crate::fields::traits::Columns;
use crate::fields::traits::FieldColumns;
use crate::fields::traits::FieldEq;
use crate::fields::traits::FieldIn;
use crate::fields::traits::FieldLike;
use crate::fields::traits::FieldOrd;
use crate::fields::traits::FieldType;
use crate::fields::utils::const_fn::ConstFn;
use crate::fields::utils::const_fn::Contains;
use crate::internal::field::Field;
use crate::internal::hmr::annotations::Annotations;
use crate::value::Value;

impl<'rhs, T, Rhs: 'rhs, Any> FieldEq<'rhs, Option<Rhs>, private::OptionFieldEq<Any>> for Option<T>
where
    T: FieldType<Columns = Array<1>>,
    T: FieldEq<'rhs, Rhs, Any>,
{
    fn field_equals<I>(field: FieldProxy<I>, value: Option<Rhs>) -> Expr<'rhs, I::Origin>
    where
        I: FieldProxyImpl<Field: Field<Type = Self>>,
    {
        if let Some(value) = value {
            Expr::and([
                Expr::is_some(field.into()),
                <T as FieldEq<'rhs, Rhs, Any>>::field_equals(proxy::fake_type(field), value),
            ])
            .unwrap()
        } else {
            Expr::is_none(field.into())
        }
    }

    fn field_not_equals<I>(field: FieldProxy<I>, value: Option<Rhs>) -> Expr<'rhs, I::Origin>
    where
        I: FieldProxyImpl<Field: Field<Type = Self>>,
    {
        if let Some(value) = value {
            Expr::or([
                Expr::is_none(field.into()),
                <T as FieldEq<'rhs, Rhs, Any>>::field_not_equals(proxy::fake_type(field), value),
            ])
            .unwrap()
        } else {
            Expr::is_some(field.into())
        }
    }
}

impl<'rhs, Rhs, T> FieldIn<'rhs, Rhs, private::OptionFieldIn<()>> for Option<T>
where
    Rhs: IntoIterator,
    Rhs::Item: IntoValue<'rhs>,
    T: SimpleFieldIn<Rhs::Item> + FieldType,
{
    fn field_in<I>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs, I::Origin>
    where
        I: FieldProxyImpl<Field: Field<Type = Self>>,
    {
        let args = value
            .into_iter()
            .map(|x| Expr::equals(field.into(), x.into_value().into()));
        Expr::or(args).unwrap_or(Expr::FALSE)
    }

    fn field_not_in<I>(field: FieldProxy<I>, value: Rhs) -> Expr<'rhs, I::Origin>
    where
        I: FieldProxyImpl<Field: Field<Type = Self>>,
    {
        let args = value
            .into_iter()
            .map(|x| Expr::not_equals(field.into(), x.into_value().into()));
        Expr::and(args).unwrap_or(Expr::TRUE)
    }
}

impl<'rhs, T, Rhs> FieldOrd<'rhs, Option<Rhs>, private::OptionFieldOrd<()>> for Option<T>
where
    Rhs: IntoValue<'rhs>,
    T: SimpleFieldOrd<Rhs> + FieldType<Columns = Array<1>>,
{
    fn field_less_than<I>(field: FieldProxy<I>, value: Option<Rhs>) -> Expr<'rhs, I::Origin>
    where
        I: FieldProxyImpl<Field: Field<Type = Self>>,
    {
        Expr::less_than(
            field.into(),
            value
                .map(IntoValue::into_value)
                .unwrap_or(Value::Null(T::NULL[0]))
                .into(),
        )
    }

    fn field_less_equals<I>(field: FieldProxy<I>, value: Option<Rhs>) -> Expr<'rhs, I::Origin>
    where
        I: FieldProxyImpl<Field: Field<Type = Self>>,
    {
        Expr::less_equals(
            field.into(),
            value
                .map(IntoValue::into_value)
                .unwrap_or(Value::Null(T::NULL[0]))
                .into(),
        )
    }

    fn field_greater_than<I>(field: FieldProxy<I>, value: Option<Rhs>) -> Expr<'rhs, I::Origin>
    where
        I: FieldProxyImpl<Field: Field<Type = Self>>,
    {
        Expr::greater_than(
            field.into(),
            value
                .map(IntoValue::into_value)
                .unwrap_or(Value::Null(T::NULL[0]))
                .into(),
        )
    }

    fn field_greater_equals<I>(field: FieldProxy<I>, value: Option<Rhs>) -> Expr<'rhs, I::Origin>
    where
        I: FieldProxyImpl<Field: Field<Type = Self>>,
    {
        Expr::greater_equals(
            field.into(),
            value
                .map(IntoValue::into_value)
                .unwrap_or(Value::Null(T::NULL[0]))
                .into(),
        )
    }
}

impl<'rhs, T, Rhs: 'rhs, Any> FieldLike<'rhs, Option<Rhs>, private::OptionFieldLike<Any>>
    for Option<T>
where
    T: FieldType<Columns = Array<1>>,
    T: FieldLike<'rhs, Rhs, Any>,
{
    fn field_like<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Expr<'rhs, I::Origin> {
        if let Some(value) = value {
            Expr::and([
                Expr::is_some(field.into()),
                <T as FieldLike<'rhs, Rhs, Any>>::field_like(proxy::fake_type(field), value),
            ])
            .unwrap()
        } else {
            Expr::is_none(field.into())
        }
    }

    fn field_not_like<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Expr<'rhs, I::Origin> {
        if let Some(value) = value {
            Expr::or([
                Expr::is_none(field.into()),
                <T as FieldLike<'rhs, Rhs, Any>>::field_not_like(proxy::fake_type(field), value),
            ])
            .unwrap()
        } else {
            Expr::is_some(field.into())
        }
    }
}

impl<T: FieldType> FieldType for Option<T> {
    type Columns = T::Columns;

    const NULL: FieldColumns<Self, NullType> = T::NULL;

    fn into_values<'a>(self) -> FieldColumns<Self, Value<'a>> {
        self.map(T::into_values)
            .unwrap_or(T::Columns::map(T::NULL, Value::Null))
    }

    fn as_values(&self) -> FieldColumns<Self, Value<'_>> {
        self.as_ref()
            .map(T::as_values)
            .unwrap_or(T::Columns::map(T::NULL, Value::Null))
    }

    fn decode(row: &Row, index: usize) -> Result<Self, RowError<'static>> {
        // Single-column field (including no columns)
        if <T::Columns as Columns>::NUM < 2 {
            T::decode(row, index)
                .map(Some)
                .or_else(|error| match error {
                    RowError::UnexpectedNull { .. } => Ok(None),
                    _ => Err(error),
                })
        }
        // Multi-column fields
        else {
            let mut all_null = true;
            for di in 0..<T::Columns as Columns>::NUM {
                if !row.is_null(index + di)? {
                    all_null = false;
                    break;
                }
            }
            if all_null {
                Ok(None)
            } else {
                T::decode(row, index)
                    .map(Some)
                    .map_err(|error| match error {
                        RowError::UnexpectedNull { index } => RowError::Decode {
                            index,
                            source: "Inconsistent database: Mixed NULLs in an optional MCF".into(),
                        },
                        _ => error,
                    })
            }
        }
    }

    type GetNames = T::GetNames;
    type GetAnnotations = get_option_annotations<T>;
}

const_fn! {
    /// [`FieldType::GetAnnotations`] implementation for `Option<T>`
    pub fn get_option_annotations<T: FieldType>(#[raw] Arg: (Annotations,)) -> FieldColumns<T, Annotations> {
        type CallInner<T, Arg> = <<T as FieldType>::GetAnnotations as ConstFn<
            (Annotations,),
            FieldColumns<T, Annotations>,
        >>::Body<Arg>;
        type CallOuter<T, Arg> = <<<T as FieldType>::Columns as Columns>::SetNull as ConstFn<
            (FieldColumns<T, Annotations>,),
            FieldColumns<T, Annotations>,
        >>::Body<Arg>;
        <CallOuter<T, (CallInner<T, Arg>,)> as Contains<_>>::ITEM
    }
}

mod private {
    use std::marker::PhantomData;

    pub struct OptionFieldEq<T>(PhantomData<T>);
    pub struct OptionFieldIn<T>(PhantomData<T>);
    pub struct OptionFieldOrd<T>(PhantomData<T>);
    pub struct OptionFieldLike<T>(PhantomData<T>);
}
