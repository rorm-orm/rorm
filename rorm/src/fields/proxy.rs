//! [`FieldProxy`] and some utility functions which are used by rorm's various macros

use std::marker::PhantomData;
use std::mem::ManuallyDrop;

#[cfg(feature = "postgres-only")]
use ipnetwork::IpNetwork;
use rorm_db::sql::aggregation::SelectAggregator;
#[cfg(feature = "postgres-only")]
use rorm_db::sql::expr::BinaryOperator;

use crate::crud::selector::AggregatedColumn;
use crate::crud::selector::PathedSelector;
use crate::crud::selector::Selector;
use crate::expr::Expr;
use crate::fields::traits::FieldAvg;
use crate::fields::traits::FieldColumns;
use crate::fields::traits::FieldCount;
use crate::fields::traits::FieldEq;
#[cfg(feature = "postgres-only")]
use crate::fields::traits::FieldILike;
use crate::fields::traits::FieldIn;
use crate::fields::traits::FieldLike;
use crate::fields::traits::FieldMax;
use crate::fields::traits::FieldMin;
use crate::fields::traits::FieldOrd;
use crate::fields::traits::FieldRegexp;
use crate::fields::traits::FieldSum;
use crate::fields::utils::column_name::ColumnName;
use crate::internal::field::Field;
use crate::internal::field::SingleColumnField;
use crate::internal::hmr::annotations::Annotations;
use crate::internal::hmr::Source;
use crate::internal::relation_path::Path;
use crate::internal::relation_path::PathField;
use crate::sealed;
#[cfg(feature = "postgres-only")]
use crate::value::Value;
use crate::FieldType;
use crate::Model;

/// This unit struct acts as a proxy exposing a model's field (the field's declaration not its value)
/// as a value to pass around and call methods on.
///
/// It also constructs JOIN paths by following relations between models.
///
/// TODO: more docs
pub struct FieldProxy<T>(PhantomData<ManuallyDrop<T>>);

macro_rules! FieldType {
    ($I:ident) => {
        <<$I as FieldProxyImpl>::Field as Field>::Type
    };
}

impl<F, P, I> FieldProxy<I>
where
    F: PathField,
    P: Path<Current = <F::ParentField as Field>::Model>,
    I: FieldProxyImpl<Field = F, Path = P>,
{
    /// Query the model this field points to using `selector`
    pub fn query_as<S>(self, selector: S) -> PathedSelector<S, <I::Path as Path>::Step<I::Field>>
    where
        S: Selector<Model = <F::ChildField as Field>::Model>,
    {
        PathedSelector {
            selector,
            path: Default::default(),
        }
    }
}

impl<I: FieldProxyImpl> FieldProxy<I> {
    /// Checks if the column contains `None`
    pub fn is_none<'a, T>(self) -> Expr<'a, I::Origin>
    where
        // This would have to be a trait for multi-column fields
        I::Field: SingleColumnField<Type = Option<T>>,
    {
        Expr::is_none(self.into())
    }

    /// Checks if the column contains `Some`
    pub fn is_some<'a, T>(self) -> Expr<'a, I::Origin>
    where
        // This would have to be a trait for multi-column fields
        I::Field: SingleColumnField<Type = Option<T>>,
    {
        Expr::is_some(self.into())
    }

    /// Compare the field to another value using `==`
    pub fn equals<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldEq<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_equals(self, rhs)
    }

    /// Compare the field to another value using `!=`
    pub fn not_equals<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldEq<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_not_equals(self, rhs)
    }

    /// Check if the field's value is in a given list of values
    pub fn r#in<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldIn<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_in(self, rhs)
    }

    /// Check if the field's value is not in a given list of values
    pub fn not_in<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldIn<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_not_in(self, rhs)
    }

    /// Compare the field to another value using `<`
    pub fn less_than<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldOrd<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_less_than(self, rhs)
    }

    /// Compare the field to another value using `<=`
    pub fn less_equals<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldOrd<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_less_equals(self, rhs)
    }

    /// Compare the field to another value using `<`
    pub fn greater_than<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldOrd<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_greater_than(self, rhs)
    }

    /// Compare the field to another value using `>=`
    pub fn greater_equals<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldOrd<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_greater_equals(self, rhs)
    }

    /// Compare the field to another value using `LIKE`
    pub fn like<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldLike<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_like(self, rhs)
    }

    /// Compare the field to another value using `NOT LIKE`
    pub fn not_like<'rhs, Rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldLike<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_not_like(self, rhs)
    }

    /// Uses `LIKE` to check whether the field contains the string `rhs`
    pub fn contains<'rhs, Any>(self, rhs: &str) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldLike<'rhs, String, Any>,
    {
        self.like(format!("%{}%", escape_like(rhs)))
    }

    /// Uses `LIKE` to check whether the field starts with the string `rhs`
    pub fn starts_with<'rhs, Any>(self, rhs: &str) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldLike<'rhs, String, Any>,
    {
        self.like(format!("{}%", escape_like(rhs)))
    }

    /// Uses `LIKE` to check whether the field ends with the string `rhs`
    pub fn ends_with<'rhs, Any>(self, rhs: &str) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldLike<'rhs, String, Any>,
    {
        self.like(format!("%{}", escape_like(rhs)))
    }

    /// Compare the field to another value using `>=`
    pub fn regexp<'rhs, Rhs: 'rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldRegexp<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_regexp(self, rhs)
    }

    /// Compare the field to another value using `>=`
    pub fn not_regexp<'rhs, Rhs: 'rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldRegexp<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_not_regexp(self, rhs)
    }

    /// Returns the count of the number of times that the column is not null.
    ///
    /// If you just want to count rows, use `MyModel.count()` instead.
    /// It produces `COUNT(*)` which the database can execute much more efficiently.
    pub fn count(self) -> AggregatedColumn<I, i64>
    where
        FieldType!(I): FieldCount,
    {
        AggregatedColumn {
            sql: SelectAggregator::Count,
            _field: self,
            result: PhantomData,
        }
    }

    /// Returns the summary off all non-null values in the group.
    /// If there are only null values in the group, this function will return null.
    pub fn sum(self) -> AggregatedColumn<I, <FieldType!(I) as FieldSum>::Result>
    where
        FieldType!(I): FieldSum,
    {
        AggregatedColumn {
            sql: SelectAggregator::Sum,
            _field: self,
            result: PhantomData,
        }
    }

    /// Returns the average value of all non-null values.
    /// The result of avg is a floating point value, except all input values are null, than the
    /// result will also be null.
    pub fn avg(self) -> AggregatedColumn<I, Option<f64>>
    where
        FieldType!(I): FieldAvg,
    {
        AggregatedColumn {
            sql: SelectAggregator::Avg,
            _field: self,
            result: PhantomData,
        }
    }

    /// Returns the maximum value of all values in the group.
    /// If there are only null values in the group, this function will return null.
    pub fn max(self) -> AggregatedColumn<I, <FieldType!(I) as FieldMax>::Result>
    where
        FieldType!(I): FieldMax,
    {
        AggregatedColumn {
            sql: SelectAggregator::Max,
            _field: self,
            result: PhantomData,
        }
    }

    /// Returns the minimum value of all values in the group.
    /// If there are only null values in the group, this function will return null.
    pub fn min(self) -> AggregatedColumn<I, <FieldType!(I) as FieldMin>::Result>
    where
        FieldType!(I): FieldMin,
    {
        AggregatedColumn {
            sql: SelectAggregator::Min,
            _field: self,
            result: PhantomData,
        }
    }
}

#[cfg(feature = "postgres-only")]
impl<I: FieldProxyImpl> FieldProxy<I> {
    /// Compare the field to another value using `ILIKE`
    pub fn like_ignore_case<'rhs, Rhs: 'rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldILike<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_ilike(self, rhs)
    }

    /// Compare the field to another value using `NOT ILIKE`
    pub fn not_like_ignore_case<'rhs, Rhs: 'rhs, Any>(self, rhs: Rhs) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldILike<'rhs, Rhs, Any>,
    {
        <FieldType!(I)>::field_not_ilike(self, rhs)
    }

    /// Uses `ILIKE` to check whether the field contains the string `rhs` while ignoring case
    pub fn contains_ignore_case<'rhs, Any>(self, rhs: &str) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldILike<'rhs, String, Any>,
    {
        self.like_ignore_case(format!("%{}%", escape_like(rhs)))
    }

    /// Uses `ILIKE` to check whether the field starts with the string `rhs` while ignoring case
    pub fn starts_with_ignore_case<'rhs, Any>(self, rhs: &str) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldILike<'rhs, String, Any>,
    {
        self.like_ignore_case(format!("{}%", escape_like(rhs)))
    }

    /// Uses `ILIKE` to check whether the field ends with the string `rhs` while ignoring case
    pub fn ends_with_ignore_case<'rhs, Any>(self, rhs: &str) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldILike<'rhs, String, Any>,
    {
        self.like_ignore_case(format!("%{}", escape_like(rhs)))
    }

    /// Uses `ILIKE` to check whether the field is equal to the string `rhs` while ignoring case
    pub fn equals_ignore_case<'rhs, Any>(self, rhs: &str) -> Expr<'rhs, I::Origin>
    where
        FieldType!(I): FieldILike<'rhs, String, Any>,
    {
        self.like_ignore_case(escape_like(rhs))
    }
}

#[cfg(feature = "postgres-only")]
impl<I> FieldProxy<I>
where
    I: FieldProxyImpl,
    I::Field: Field<Type = IpNetwork>,
{
    /// Compare the field to another value using postgresql's `<<`
    pub fn net_contained_in(self, rhs: IpNetwork) -> Expr<'static, I::Origin> {
        Expr::binary(
            self.into(),
            BinaryOperator::Contained,
            Value::IpNetwork(rhs).into(),
        )
    }

    /// Compare the field to another value using postgresql's `<<=`
    pub fn net_contained_in_or_equals(self, rhs: IpNetwork) -> Expr<'static, I::Origin> {
        Expr::binary(
            self.into(),
            BinaryOperator::ContainedOrEquals,
            Value::IpNetwork(rhs).into(),
        )
    }

    /// Compare the field to another value using postgresql's `>>`
    pub fn net_contains(self, rhs: IpNetwork) -> Expr<'static, I::Origin> {
        Expr::binary(
            self.into(),
            BinaryOperator::Contains,
            Value::IpNetwork(rhs).into(),
        )
    }

    /// Compare the field to another value using postgresql's `>>=`
    pub fn net_contains_or_equals(self, rhs: IpNetwork) -> Expr<'static, I::Origin> {
        Expr::binary(
            self.into(),
            BinaryOperator::ContainsOrEquals,
            Value::IpNetwork(rhs).into(),
        )
    }
}

// SAFETY:
// struct contains no data
unsafe impl<T> Send for FieldProxy<T> {}
unsafe impl<T> Sync for FieldProxy<T> {}

impl<T> Clone for FieldProxy<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for FieldProxy<T> {}

/// Implementation detail of [`FieldProxy`], `FieldProxy`'s generic must implement this trait.
///
/// This trait is not relevant for the average rorm user.
pub trait FieldProxyImpl: 'static {
    sealed!(trait);

    /// Field which is proxied
    type Field: Field;

    /// Path the field is accessed through
    type Path: Path;

    /// Short-hand for [`Path::Origin`]
    type Origin: Model;
}

impl<F, P> FieldProxyImpl for (F, P)
where
    F: Field,
    P: Path,
{
    sealed!(impl);

    type Field = F;
    type Path = P;
    type Origin = P::Origin;
}

/// Construct a new `FieldProxy`
///
/// *Not relevant for the average rorm user*
///
/// This function is used by the `#[derive(Model)]` macro to populate the Fields struct.
pub const fn new<I: FieldProxyImpl>() -> FieldProxy<I> {
    FieldProxy(PhantomData)
}

/// Get a [`Field`]'s `INDEX` from a `FieldProxy`
///
/// *Not relevant for the average rorm user*
///
/// This function is used by the [`get_field`](crate::get_field) and [`field`](crate::field) macros.
pub const fn index<I: FieldProxyImpl>(_: fn() -> FieldProxy<I>) -> usize {
    <I::Field as Field>::INDEX
}

/// Get the names of the columns which store the field
///
/// *Not relevant for the average rorm user*
///
/// This function is used by the `#[derive(Patch)]` macro to gather a list of all columns.
pub const fn columns<T: FieldProxyImpl>(
    _: fn() -> FieldProxy<T>,
) -> FieldColumns<<T::Field as Field>::Type, ColumnName> {
    <T::Field as Field>::EFFECTIVE_NAMES
}

/// Escape the special character from an argument to `LIKE`
fn escape_like(string: &str) -> String {
    string
        .replace('\\', r"\\")
        .replace('%', r"\%")
        .replace('_', r"\_")
}

/// Fakes a `FieldProxy`'s `Field`'s `Type`
///
/// This can be necessary for some implementation of comparison traits
/// which want to forward to a different implementation.
#[allow(private_interfaces)]
pub fn fake_type<T: FieldType, I: FieldProxyImpl>(
    _proxy: FieldProxy<I>,
) -> FieldProxy<private::FakeProxyImpl<T, I>> {
    new()
}

mod private {
    use std::marker::PhantomData;

    use crate::fields::proxy::FakeField;
    use crate::fields::proxy::FieldProxyImpl;
    use crate::sealed;
    use crate::FieldType;

    pub struct FakeProxyImpl<T, I> {
        new_type: PhantomData<T>,
        original_impl: PhantomData<I>,
    }
    impl<T: FieldType, I: FieldProxyImpl> FieldProxyImpl for FakeProxyImpl<T, I> {
        sealed!(impl);

        type Field = FakeField<T, I::Field>;
        type Path = I::Path;
        type Origin = I::Origin;
    }
}

/// Fakes a `Field`'s `Type`
///
/// # Generics
/// - `F`: original field to mimic
/// - `T`: fake type to use for the field
pub struct FakeField<T, F> {
    new_type: PhantomData<T>,
    original_field: PhantomData<F>,
}
impl<T, F> Copy for FakeField<T, F> {}
impl<T, F> Clone for FakeField<T, F> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T, F> Field for FakeField<T, F>
where
    T: FieldType,
    F: Field,
{
    type Type = T;
    type Model = F::Model;
    const INDEX: usize = F::INDEX;
    const NAME: ColumnName = F::NAME;
    const EXPLICIT_ANNOTATIONS: Annotations = F::EXPLICIT_ANNOTATIONS;
    const SOURCE: Source = F::SOURCE;

    fn new() -> Self {
        Self {
            new_type: PhantomData,
            original_field: PhantomData,
        }
    }
}
