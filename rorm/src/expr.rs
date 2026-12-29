//! SQL expressions

use rorm_db::sql::expr::ExprBinary;
use rorm_db::sql::expr::ExprLeaf;
use rorm_db::sql::expr::ExprNary;
use rorm_db::sql::expr::ExprTernary;
use rorm_db::sql::expr::ExprUnary;
use rorm_db::sql::expr::NaryOperator;
use rorm_db::sql::expr::TernaryOperator;
use rorm_db::sql::expr::UnaryOperator;

use crate::fields::proxy::FieldProxy;
use crate::fields::proxy::FieldProxyImpl;
use crate::fields::utils::column_name::ColumnName;
use crate::internal::field::Field;
use crate::internal::query_context::QueryContext;
use crate::internal::relation_path::Path;
use crate::internal::relation_path::PathId;
use crate::value::BinaryOperator;
use crate::value::Value;

mod sql {
    pub use rorm_db::sql::expr::ColumnOrValue;
    use rorm_db::sql::expr::Expr as RawExpr;
    pub type Expr<'a> = RawExpr<super::ColumnOrValue<'a>>;
}

pub struct Expr<'a> {
    sql: sql::Expr<'a>,
}

impl<'a> Expr<'a> {
    pub const TRUE: Self = Self {
        sql: sql::Expr::Leaf(ColumnOrValue::Value(Value::Bool(true))),
    };
    pub const FALSE: Self = Self {
        sql: sql::Expr::Leaf(ColumnOrValue::Value(Value::Bool(false))),
    };

    pub fn is_none(self) -> Self {
        self.unary(UnaryOperator::IsNull)
    }

    pub fn is_some(self) -> Self {
        self.unary(UnaryOperator::IsNotNull)
    }

    pub fn not(self) -> Self {
        self.unary(UnaryOperator::Not)
    }

    pub fn equals(self, other: Self) -> Self {
        self.binary(BinaryOperator::Equals, other)
    }

    pub fn not_equals(self, other: Self) -> Self {
        self.binary(BinaryOperator::NotEquals, other)
    }

    pub fn less_than(self, other: Self) -> Self {
        self.binary(BinaryOperator::Less, other)
    }

    pub fn less_equals(self, other: Self) -> Self {
        self.binary(BinaryOperator::LessOrEquals, other)
    }

    pub fn greater_than(self, other: Self) -> Self {
        self.binary(BinaryOperator::Greater, other)
    }

    pub fn greater_equals(self, other: Self) -> Self {
        self.binary(BinaryOperator::GreaterOrEquals, other)
    }

    pub fn like(self, other: Self) -> Self {
        self.binary(BinaryOperator::Like, other)
    }

    pub fn not_like(self, other: Self) -> Self {
        self.binary(BinaryOperator::NotLike, other)
    }

    #[cfg(feature = "postgres-only")]
    pub fn ilike(self, other: Self) -> Self {
        self.binary(BinaryOperator::ILike, other)
    }

    #[cfg(feature = "postgres-only")]
    pub fn not_ilike(self, other: Self) -> Self {
        self.binary(BinaryOperator::NotILike, other)
    }

    pub fn or(args: impl IntoIterator<Item = Self>) -> Option<Self> {
        Self::nary(NaryOperator::Or, args)
    }

    pub fn and(args: impl IntoIterator<Item = Self>) -> Option<Self> {
        Self::nary(NaryOperator::And, args)
    }

    pub fn unary(self, op: UnaryOperator) -> Self {
        Self {
            sql: sql::Expr::Unary(ExprUnary {
                op,
                arg: Box::new(self.sql),
            }),
        }
    }

    pub fn binary(self, op: BinaryOperator, other: Self) -> Self {
        Self {
            sql: sql::Expr::Binary(ExprBinary {
                op,
                args: Box::new([self.sql, other.sql]),
            }),
        }
    }

    pub fn ternary(self, op: TernaryOperator, fst_other: Self, snd_other: Self) -> Self {
        Self {
            sql: sql::Expr::Ternary(ExprTernary {
                op,
                args: Box::new([self.sql, fst_other.sql, snd_other.sql]),
            }),
        }
    }

    pub fn nary(op: NaryOperator, args: impl IntoIterator<Item = Self>) -> Option<Self> {
        let args: Vec<_> = args.into_iter().map(|x| x.sql).collect();
        if args.is_empty() {
            None
        } else {
            Some(Self {
                sql: sql::Expr::Nary(ExprNary { op, args }),
            })
        }
    }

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

    pub(crate) fn prepared_column(column: ColumnName, table_alias: &str) -> Self {
        Self {
            sql: sql::Expr::Leaf(ColumnOrValue::Column(ExprColumn::prepared(
                column,
                table_alias,
            ))),
        }
    }

    pub(crate) fn mcf_columns<I: FieldProxyImpl>(
        _field: FieldProxy<I>,
    ) -> impl Iterator<Item = Self> {
        I::Field::EFFECTIVE_NAMES.into_iter().map(|x| Self {
            sql: sql::Expr::Leaf(ColumnOrValue::Column(ExprColumn::unprepared::<I::Path>(x))),
        })
    }
}

impl<'a, I: FieldProxyImpl> From<FieldProxy<I>> for Expr<'a> {
    fn from(value: FieldProxy<I>) -> Self {
        Self {
            sql: sql::Expr::Leaf(value.into()),
        }
    }
}

impl<'a> From<Value<'a>> for Expr<'a> {
    fn from(value: Value<'a>) -> Self {
        Self {
            sql: sql::Expr::Leaf(value.into()),
        }
    }
}

pub type Joins<'a> = rorm_db::sql::join_table::Joins<ColumnOrValue<'a>>;
pub type Join<'a> = rorm_db::sql::join_table::Join<ColumnOrValue<'a>>;

pub enum ColumnOrValue<'a> {
    Column(ExprColumn),
    Value(Value<'a>),
}
pub struct ExprColumn {
    name: ColumnName,
    alias: ExprColumnTable,
}

enum ExprColumnTable {
    Unprepared(fn(&mut QueryContext) -> PathId),
    Prepared(Box<str>),
}

impl<'a> From<Value<'a>> for ColumnOrValue<'a> {
    fn from(value: Value<'a>) -> Self {
        Self::Value(value)
    }
}

impl ExprColumn {
    pub(crate) fn prepared(column: ColumnName, table_alias: &str) -> Self {
        ExprColumn {
            name: column,
            alias: ExprColumnTable::Prepared(table_alias.into()),
        }
    }

    pub(crate) fn unprepared<P: Path>(column: ColumnName) -> Self {
        ExprColumn {
            name: column,
            alias: ExprColumnTable::Unprepared(|ctx| P::add_to_context(ctx)),
        }
    }
}

impl<'a, I: FieldProxyImpl> From<FieldProxy<I>> for ColumnOrValue<'a> {
    fn from(_value: FieldProxy<I>) -> Self {
        Self::Column(ExprColumn::unprepared::<I::Path>(<I::Field as Field>::NAME))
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

#[macro_export]
macro_rules! and {
    ($($expr:expr),+ $(,)?) => {
        $crate::expr::Expr::and([$($expr),+]).expect("More than one item")
    };
}

#[macro_export]
macro_rules! or {
    ($($expr:expr),+ $(,)?) => {
        $crate::expr::Expr::or([$($expr),+]).expect("More than one item")
    };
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
        assert_eq!(size_of::<Expr>(), 88);
    }
}
