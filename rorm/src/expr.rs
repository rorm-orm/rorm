//! SQL expressions

use std::marker::PhantomData;

pub use rorm_db::sql::expr::BinaryOperator;
use rorm_db::sql::expr::ExprBinary;
use rorm_db::sql::expr::ExprLeaf;
use rorm_db::sql::expr::ExprNary;
use rorm_db::sql::expr::ExprTernary;
use rorm_db::sql::expr::ExprUnary;
pub use rorm_db::sql::expr::NaryOperator;
pub use rorm_db::sql::expr::TernaryOperator;
pub use rorm_db::sql::expr::UnaryOperator;

use crate::fields::proxy::FieldProxy;
use crate::fields::proxy::FieldProxyImpl;
use crate::fields::utils::column_name::ColumnName;
use crate::internal::field::Field;
use crate::internal::query_context::QueryContext;
use crate::internal::relation_path::Path;
use crate::internal::relation_path::PathId;
use crate::value::Value;

mod sql {
    pub use rorm_db::sql::expr::ColumnOrValue;
    use rorm_db::sql::expr::Expr as RawExpr;
    pub type Expr<'a> = RawExpr<super::ColumnOrValue<'a>>;
}

/// An SQL expression tree
pub struct Expr<'a, Origin> {
    sql: sql::Expr<'a>,
    origin: PhantomData<Origin>,
}

// SAFETY: sql::Expr is the only actual runtime data
unsafe impl<'a, O> Send for Expr<'a, O> where sql::Expr<'a>: Send {}

impl<'a, Origin> Clone for Expr<'a, Origin> {
    fn clone(&self) -> Self {
        Self {
            sql: self.sql.clone(),
            origin: PhantomData,
        }
    }
}

impl<'a, Origin> Expr<'a, Origin> {
    /// Constant `true` value
    pub const TRUE: Self = Self {
        sql: sql::Expr::Leaf(ColumnOrValue::Value(Value::Bool(true))),
        origin: PhantomData,
    };

    /// Constant `false` value
    pub const FALSE: Self = Self {
        sql: sql::Expr::Leaf(ColumnOrValue::Value(Value::Bool(false))),
        origin: PhantomData,
    };

    /// `{self} IS NULL`
    pub fn is_none(self) -> Self {
        self.unary(UnaryOperator::IsNull)
    }

    /// `{self} IS NOT NULL`
    pub fn is_some(self) -> Self {
        self.unary(UnaryOperator::IsNotNull)
    }

    /// `NOT {self}`
    #[allow(clippy::should_implement_trait)]
    pub fn not(self) -> Self {
        self.unary(UnaryOperator::Not)
    }

    /// `{self} = {other}`
    pub fn equals(self, other: Self) -> Self {
        self.binary(BinaryOperator::Equals, other)
    }

    /// `{self} != {other}`
    pub fn not_equals(self, other: Self) -> Self {
        self.binary(BinaryOperator::NotEquals, other)
    }

    /// `{self} < {other}`
    pub fn less_than(self, other: Self) -> Self {
        self.binary(BinaryOperator::Less, other)
    }

    /// `{self} <= {other}`
    pub fn less_equals(self, other: Self) -> Self {
        self.binary(BinaryOperator::LessOrEquals, other)
    }

    /// `{self} > {other}`
    pub fn greater_than(self, other: Self) -> Self {
        self.binary(BinaryOperator::Greater, other)
    }

    /// `{self} >= {other}`
    pub fn greater_equals(self, other: Self) -> Self {
        self.binary(BinaryOperator::GreaterOrEquals, other)
    }

    /// `{self} LIKE {other}`
    pub fn like(self, other: Self) -> Self {
        self.binary(BinaryOperator::Like, other)
    }

    /// `{self} NOT LIKE {other}`
    pub fn not_like(self, other: Self) -> Self {
        self.binary(BinaryOperator::NotLike, other)
    }

    /// `{self} ILIKE {other}`
    #[cfg(feature = "postgres-only")]
    pub fn ilike(self, other: Self) -> Self {
        self.binary(BinaryOperator::ILike, other)
    }

    /// `{self} NOT ILIKE {other}`
    #[cfg(feature = "postgres-only")]
    pub fn not_ilike(self, other: Self) -> Self {
        self.binary(BinaryOperator::NotILike, other)
    }

    /// `{args} OR {args} ...`
    pub fn or(args: impl IntoIterator<Item = Self>) -> Option<Self> {
        Self::nary(NaryOperator::Or, args)
    }

    /// `{args} AND {args} ...`
    pub fn and(args: impl IntoIterator<Item = Self>) -> Option<Self> {
        Self::nary(NaryOperator::And, args)
    }

    /// Constructs a unary expression
    pub fn unary(self, op: UnaryOperator) -> Self {
        Self {
            sql: sql::Expr::Unary(ExprUnary {
                op,
                arg: Box::new(self.sql),
            }),
            origin: PhantomData,
        }
    }

    /// Constructs a binary expression
    pub fn binary(self, op: BinaryOperator, other: Self) -> Self {
        Self {
            sql: sql::Expr::Binary(ExprBinary {
                op,
                args: Box::new([self.sql, other.sql]),
            }),
            origin: PhantomData,
        }
    }

    /// Constructs a ternary expression
    pub fn ternary(self, op: TernaryOperator, fst_other: Self, snd_other: Self) -> Self {
        Self {
            sql: sql::Expr::Ternary(ExprTernary {
                op,
                args: Box::new([self.sql, fst_other.sql, snd_other.sql]),
            }),
            origin: PhantomData,
        }
    }

    /// Constructs an n-ary expression
    pub fn nary(op: NaryOperator, args: impl IntoIterator<Item = Self>) -> Option<Self> {
        let args: Vec<_> = args.into_iter().map(|x| x.sql).collect();
        if args.is_empty() {
            None
        } else {
            Some(Self {
                sql: sql::Expr::Nary(ExprNary { op, args }),
                origin: PhantomData,
            })
        }
    }

    /// Unwraps `self` assuming it has already been prepared
    ///
    /// It is a logic bug to call this method
    /// if there is an unprepared column anywhere in the expr tree.
    /// This is asserted on debug builds.
    pub(crate) fn assume_prepared(mut self) -> sql::Expr<'a> {
        debug_assert!({
            let mut all_prepared = true;
            self.visit_leaves(|column_or_value| {
                if let ColumnOrValue::Column(ExprColumn {
                    alias: ExprColumnTable::Unprepared(_),
                    ..
                }) = column_or_value
                {
                    all_prepared = false;
                }
            });
            all_prepared
        });

        self.sql
    }

    /// Unwraps `self` preparing all columns in the expr tree
    pub(crate) fn prepare(mut self, ctx: &mut QueryContext) -> sql::Expr<'a> {
        self.visit_leaves(|column_or_value| {
            let ColumnOrValue::Column(column) = column_or_value else {
                return;
            };

            let ExprColumnTable::Unprepared(f) = column.alias else {
                return;
            };

            let path_id = f(ctx);
            column.alias = ExprColumnTable::Prepared(ctx.get_join_alias(&path_id).into());
        });
        self.sql
    }

    /// Calls `visitor` for all leaves in the expr tree.
    ///
    /// This method does not guarantee any traversal order.
    pub(crate) fn visit_leaves(&mut self, mut visitor: impl FnMut(&mut ColumnOrValue)) {
        let mut stack = vec![&mut self.sql];
        while let Some(expr) = stack.pop() {
            match expr {
                sql::Expr::Unary(x) => stack.push(&mut x.arg),
                sql::Expr::Binary(x) => stack.extend(x.args.as_mut()),
                sql::Expr::Ternary(x) => stack.extend(x.args.as_mut()),
                sql::Expr::Nary(x) => stack.extend(x.args.as_mut_slice()),
                sql::Expr::Leaf(x) => visitor(x),
            }
        }
    }

    /// Constructs a prepared column
    pub(crate) fn prepared_column(column: ColumnName, table_alias: &str) -> Self {
        Self {
            sql: sql::Expr::Leaf(ColumnOrValue::Column(ExprColumn::prepared(
                column,
                table_alias,
            ))),
            origin: PhantomData,
        }
    }

    /// Constructs an MCF's unprepared columns
    pub(crate) fn mcf_columns<I>(_field: FieldProxy<I>) -> impl Iterator<Item = Self>
    where
        I: FieldProxyImpl<Origin = Origin>,
    {
        I::Field::EFFECTIVE_NAMES.into_iter().map(|x| Self {
            sql: sql::Expr::Leaf(ColumnOrValue::Column(ExprColumn::unprepared::<I::Path>(x))),
            origin: PhantomData,
        })
    }

    pub(crate) fn set_origin<NewOrigin>(self) -> Expr<'a, NewOrigin> {
        Expr {
            sql: self.sql,
            origin: PhantomData,
        }
    }

    pub(crate) fn erase_origin(self) -> Expr<'a, ()> {
        self.set_origin()
    }
}

impl<'a, Origin, I> From<FieldProxy<I>> for Expr<'a, Origin>
where
    I: FieldProxyImpl<Origin = Origin>,
{
    fn from(value: FieldProxy<I>) -> Self {
        Self {
            sql: sql::Expr::Leaf(value.into()),
            origin: PhantomData,
        }
    }
}

impl<'a, Origin> From<Value<'a>> for Expr<'a, Origin> {
    fn from(value: Value<'a>) -> Self {
        Self {
            sql: sql::Expr::Leaf(value.into()),
            origin: PhantomData,
        }
    }
}

/// `rorm-sql`'s `Joins` using `rorm`'s [`ExprLeaf`] impl
pub type Joins<'a> = rorm_db::sql::join_table::Joins<ColumnOrValue<'a>>;

/// `rorm-sql`'s `Join` using `rorm`'s [`ExprLeaf`] impl
pub type Join<'a> = rorm_db::sql::join_table::Join<ColumnOrValue<'a>>;

/// `rorm`'s [`ExprLeaf`] implementation
///
/// Part of [`Expr`].
///
/// Difference to `rorm-sql`:
/// - values may be owned
/// - columns support implicit joins
#[derive(Clone)]
pub enum ColumnOrValue<'a> {
    /// A column
    Column(ExprColumn),

    /// A value
    Value(Value<'a>),
}

impl<'a> From<Value<'a>> for ColumnOrValue<'a> {
    fn from(value: Value<'a>) -> Self {
        Self::Value(value)
    }
}

impl<'a, I: FieldProxyImpl> From<FieldProxy<I>> for ColumnOrValue<'a> {
    fn from(_value: FieldProxy<I>) -> Self {
        Self::Column(ExprColumn::unprepared::<I::Path>(<I::Field as Field>::NAME))
    }
}

/// A column
///
/// Part of [`ColumnOrValue`].
///
/// It has two state:
/// - unprepared: might contain an implicit join; needs processing before building sql
/// - prepared: any implicit join has been handled; ready for sql
#[derive(Clone)]
pub struct ExprColumn {
    name: ColumnName,
    alias: ExprColumnTable,
}

#[derive(Clone)]
enum ExprColumnTable {
    Unprepared(fn(&mut QueryContext) -> PathId),
    Prepared(Box<str>),
}

impl ExprColumn {
    /// Constructs a "prepared" column
    pub(crate) fn prepared(column: ColumnName, table_alias: &str) -> Self {
        ExprColumn {
            name: column,
            alias: ExprColumnTable::Prepared(table_alias.into()),
        }
    }

    /// Constructs an "unprepared" column
    pub(crate) fn unprepared<P: Path>(column: ColumnName) -> Self {
        ExprColumn {
            name: column,
            alias: ExprColumnTable::Unprepared(|ctx| P::add_to_context(ctx)),
        }
    }
}

impl ExprLeaf for ColumnOrValue<'_> {
    fn column_or_value(&self) -> sql::ColumnOrValue<'_> {
        match self {
            ColumnOrValue::Value(x) => sql::ColumnOrValue::Value(x.as_sql()),
            ColumnOrValue::Column(x) => {
                let ExprColumnTable::Prepared(table_name) = &x.alias else {
                    panic!();
                };
                sql::ColumnOrValue::Column {
                    column_name: &x.name,
                    table_name: Some(table_name),
                }
            }
        }
    }
}

/// Combine several boolean [`Expr`]s into a single one using "OR".
///
/// It takes a variadic number of expressions (min 1).
#[macro_export]
macro_rules! and {
    ($($expr:expr),+ $(,)?) => {
        $crate::expr::private::AndOrDispatch::and([$($expr),+])
    };
}

/// Combine several boolean [`Expr`]s into a single one using "AND".
///
/// It takes a variadic number of expressions (min 1).
#[macro_export]
macro_rules! or {
    ($($expr:expr),+ $(,)?) => {
        $crate::expr::private::AndOrDispatch::or([$($expr),+])
    };
}

#[doc(hidden)]
pub mod private {
    use crate::expr::Expr;

    pub trait AndOrDispatch<'a, O>: Sized {
        fn and<const N: usize>(array: [Self; N]) -> Expr<'a, O>;
        fn or<const N: usize>(array: [Self; N]) -> Expr<'a, O>;
    }
    impl<'a, O> AndOrDispatch<'a, O> for Expr<'a, O> {
        fn and<const N: usize>(array: [Self; N]) -> Expr<'a, O> {
            Self::and(array).expect("and! macro should ensure not empty")
        }

        fn or<const N: usize>(array: [Self; N]) -> Expr<'a, O> {
            Self::or(array).expect("or! macro should ensure not empty")
        }
    }
    impl<'a, O> AndOrDispatch<'a, O> for Option<Expr<'a, O>> {
        fn and<const N: usize>(array: [Self; N]) -> Expr<'a, O> {
            Expr::and(array.into_iter().flatten()).unwrap_or(Expr::TRUE)
        }

        fn or<const N: usize>(array: [Self; N]) -> Expr<'a, O> {
            Expr::or(array.into_iter().flatten()).unwrap_or(Expr::FALSE)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::expr::ColumnOrValue;
    use crate::expr::Expr;
    use crate::expr::ExprColumn;

    #[test]
    fn expr_sizes() {
        assert_eq!(size_of::<ExprColumn>(), 80);
        assert_eq!(size_of::<ColumnOrValue>(), 80);
        assert_eq!(size_of::<Expr<()>>(), 88);
    }
}
