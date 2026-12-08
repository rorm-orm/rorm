use rorm_db::row::RowError;
use rorm_db::sql::value::NullType;
use rorm_db::Row;

use crate::and;
use crate::conditions::Binary;
use crate::conditions::BinaryOperator;
use crate::conditions::Column;
use crate::conditions::Condition;
use crate::conditions::In;
use crate::conditions::InOperator;
use crate::conditions::Unary;
use crate::conditions::UnaryOperator;
use crate::conditions::Value;
use crate::const_fn;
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
use crate::internal::hmr::annotations::Annotations;
use crate::internal::query_context::ConditionBuilder;
use crate::or;

impl<'rhs, T, Rhs: 'rhs, Any> FieldEq<'rhs, Option<Rhs>, private::OptionFieldEq<Any>> for Option<T>
where
    T: FieldType<Columns = Array<1>>,
    T: FieldEq<'rhs, Rhs, Any>,
{
    type EqCond<I: FieldProxyImpl> =
        OptionFieldEqCond<I, <T as FieldEq<'rhs, Rhs, Any>>::EqCond<I>>;

    fn field_equals<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Self::EqCond<I> {
        OptionFieldEqCond {
            not: false,
            // where clause required `T` to be a single column field
            column: field,
            value: value.map(|value| <T as FieldEq<'rhs, Rhs, Any>>::field_equals(field, value)),
        }
    }

    type NeCond<I: FieldProxyImpl> =
        OptionFieldEqCond<I, <T as FieldEq<'rhs, Rhs, Any>>::NeCond<I>>;

    fn field_not_equals<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Self::NeCond<I> {
        OptionFieldEqCond {
            not: true,
            // where clause required `T` to be a single column field
            column: field,
            value: value
                .map(|value| <T as FieldEq<'rhs, Rhs, Any>>::field_not_equals(field, value)),
        }
    }
}

impl<'rhs, Rhs, T> FieldIn<'rhs, Rhs, private::OptionFieldIn<()>> for Option<T>
where
    Rhs: IntoIterator,
    Rhs::Item: IntoValue<'rhs>,
    T: SimpleFieldIn<Rhs::Item> + FieldType,
{
    type InCond<I: FieldProxyImpl> = In<Column<I>, Value<'rhs>>;

    fn field_in<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Self::InCond<I> {
        In {
            operator: InOperator::In,
            fst_arg: Column(field),
            snd_arg: value.into_iter().map(IntoValue::into_value).collect(),
        }
    }

    type NiCond<I: FieldProxyImpl> = In<Column<I>, Value<'rhs>>;

    fn field_not_in<I: FieldProxyImpl>(field: FieldProxy<I>, value: Rhs) -> Self::NiCond<I> {
        In {
            operator: InOperator::NotIn,
            fst_arg: Column(field),
            snd_arg: value.into_iter().map(IntoValue::into_value).collect(),
        }
    }
}

impl<'rhs, T, Rhs> FieldOrd<'rhs, Option<Rhs>, private::OptionFieldOrd<()>> for Option<T>
where
    Rhs: IntoValue<'rhs>,
    T: SimpleFieldOrd<Rhs> + FieldType<Columns = Array<1>>,
{
    type LtCond<I: FieldProxyImpl> = Binary<Column<I>, Value<'rhs>>;
    fn field_less_than<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Self::LtCond<I> {
        Binary {
            operator: BinaryOperator::Less,
            fst_arg: Column(field),
            snd_arg: value
                .map(IntoValue::into_value)
                .unwrap_or(Value::Null(T::NULL[0])),
        }
    }

    type LeCond<I: FieldProxyImpl> = Binary<Column<I>, Value<'rhs>>;
    fn field_less_equals<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Self::LeCond<I> {
        Binary {
            operator: BinaryOperator::LessOrEquals,
            fst_arg: Column(field),
            snd_arg: value
                .map(IntoValue::into_value)
                .unwrap_or(Value::Null(T::NULL[0])),
        }
    }

    type GtCond<I: FieldProxyImpl> = Binary<Column<I>, Value<'rhs>>;
    fn field_greater_than<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Self::GtCond<I> {
        Binary {
            operator: BinaryOperator::Greater,
            fst_arg: Column(field),
            snd_arg: value
                .map(IntoValue::into_value)
                .unwrap_or(Value::Null(T::NULL[0])),
        }
    }

    type GeCond<I: FieldProxyImpl> = Binary<Column<I>, Value<'rhs>>;
    fn field_greater_equals<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Self::GeCond<I> {
        Binary {
            operator: BinaryOperator::GreaterOrEquals,
            fst_arg: Column(field),
            snd_arg: value
                .map(IntoValue::into_value)
                .unwrap_or(Value::Null(T::NULL[0])),
        }
    }
}

impl<'rhs, T, Rhs: 'rhs, Any> FieldLike<'rhs, Option<Rhs>, private::OptionFieldLike<Any>>
    for Option<T>
where
    T: FieldType<Columns = Array<1>>,
    T: FieldLike<'rhs, Rhs, Any>,
{
    type LiCond<I: FieldProxyImpl> =
        OptionFieldEqCond<I, <T as FieldLike<'rhs, Rhs, Any>>::LiCond<I>>;

    fn field_like<I: FieldProxyImpl>(field: FieldProxy<I>, value: Option<Rhs>) -> Self::LiCond<I> {
        OptionFieldEqCond {
            not: false,
            // where clause required `T` to be a single column field
            column: field,
            value: value.map(|value| <T as FieldLike<'rhs, Rhs, Any>>::field_like(field, value)),
        }
    }

    type NlCond<I: FieldProxyImpl> =
        OptionFieldEqCond<I, <T as FieldLike<'rhs, Rhs, Any>>::NlCond<I>>;

    fn field_not_like<I: FieldProxyImpl>(
        field: FieldProxy<I>,
        value: Option<Rhs>,
    ) -> Self::NlCond<I> {
        OptionFieldEqCond {
            not: true,
            // where clause required `T` to be a single column field
            column: field,
            value: value
                .map(|value| <T as FieldLike<'rhs, Rhs, Any>>::field_not_like(field, value)),
        }
    }
}

/// Condition produced by `Option<T>`'s [`FieldEq`] (and c[`FieldLike`]) implementation
///
/// It wraps an optional condition produced by `T`'s `FieldEq` implementation.
///
/// On `None` it will emit a `IS NULL` (or `IS NOT NULL`) check.
/// On `Some` it will use `T`'s condition after checking for `NULL` explicitly
/// instead of hoping `T` to do the right thing with `NULL`.
pub struct OptionFieldEqCond<I, C> {
    /// Is the equality check negated?
    not: bool,

    /// The column to check
    ///
    /// This MUST be a column i.e. a single column field.
    /// This is enforced by an extra where bound in `Option<T>`'s implementation.
    column: FieldProxy<I>,

    /// The condition produced by `T` or `None` if the right hand side was `None`.
    value: Option<C>,
}
impl<'a, I, C> Condition<'a> for OptionFieldEqCond<I, C>
where
    I: FieldProxyImpl,
    C: Condition<'a>,
{
    fn build(&self, builder: ConditionBuilder<'_, 'a>) {
        if !self.not {
            // equals
            match &self.value {
                None => Unary {
                    operator: UnaryOperator::IsNull,
                    fst_arg: Column(self.column),
                }
                .build(builder),
                Some(condition) => and![
                    Unary {
                        operator: UnaryOperator::IsNotNull,
                        fst_arg: Column(self.column),
                    },
                    condition
                ]
                .build(builder),
            }
        } else {
            // no equals
            match &self.value {
                None => Unary {
                    operator: UnaryOperator::IsNotNull,
                    fst_arg: Column(self.column),
                }
                .build(builder),
                Some(condition) => or![
                    Unary {
                        operator: UnaryOperator::IsNull,
                        fst_arg: Column(self.column),
                    },
                    condition
                ]
                .build(builder),
            }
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
