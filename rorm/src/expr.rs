use rorm_db::sql::expr::ExprBinary;
use rorm_db::sql::expr::ExprLeaf;
use rorm_db::sql::expr::ExprNary;
use rorm_db::sql::expr::ExprTernary;
use rorm_db::sql::expr::ExprUnary;
use rorm_db::sql::expr::NaryOperator;
use rorm_db::sql::expr::TernaryOperator;
use rorm_db::sql::expr::UnaryOperator;

use crate::conditions::BinaryOperator;
use crate::conditions::Value;
use crate::fields::proxy::FieldProxy;
use crate::fields::proxy::FieldProxyImpl;
use crate::fields::utils::column_name::ColumnName;
use crate::internal::field::Field;
use crate::internal::query_context::QueryContext;
use crate::internal::relation_path::Path;
use crate::internal::relation_path::PathId;

mod sql {
    pub use rorm_db::sql::expr::ColumnOrValue;
    use rorm_db::sql::expr::Expr as RawExpr;
    pub type Expr<'a> = RawExpr<super::ColumnOrValue<'a>>;
}

pub struct Expr<'a> {
    pub sql: sql::Expr<'a>,
}

impl Expr<'_> {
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

pub enum ColumnOrValue<'a> {
    Column(ExprColumn),
    Value(Value<'a>),
}
pub struct ExprColumn {
    name: &'static ColumnName,
    path_id: fn(&mut QueryContext) -> PathId,
}

impl<'a> From<Value<'a>> for ColumnOrValue<'a> {
    fn from(value: Value<'a>) -> Self {
        Self::Value(value)
    }
}

impl<'a, I: FieldProxyImpl> From<FieldProxy<I>> for ColumnOrValue<'a> {
    fn from(_value: FieldProxy<I>) -> Self {
        Self::Column(ExprColumn {
            name: &<I::Field as Field>::NAME,
            path_id: |ctx| <I::Path as Path>::add_to_context(ctx),
        })
    }
}

impl ExprLeaf for ColumnOrValue<'_> {
    fn column_or_value(&self) -> sql::ColumnOrValue<'_> {
        match self {
            ColumnOrValue::Value(x) => sql::ColumnOrValue::Value(x.as_sql()),
            ColumnOrValue::Column(x) => {
                let ctx: &'static mut QueryContext<'static> = todo!();
                let path_id = (x.path_id)(ctx);
                sql::ColumnOrValue::Column {
                    column_name: &x.name,
                    table_name: Some(ctx.get_join_alias(&path_id).leak()), // TODO !!!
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
