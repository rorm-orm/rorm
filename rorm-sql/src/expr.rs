use crate::builder::BuildSql;
use crate::builder::SqlBuilder;
use crate::value::Value;
use crate::DBImpl;

/// Any expression
#[derive(Debug, PartialEq, Clone)]
pub enum Expr<Leaf> {
    /// Operator with one argument
    Unary(ExprUnary<Leaf>),
    /// Operator with two arguments
    Binary(ExprBinary<Leaf>),
    /// Operator with three arguments
    Ternary(ExprTernary<Leaf>),
    /// Operator with N arguments
    Nary(ExprNary<Leaf>),
    /// Column or Value
    ///
    /// Its type implements [`ExprLeaf`] which borrows it as [`ColumnOrValue`].
    Leaf(Leaf),
}

/// Expression using an operator with one argument
#[derive(Debug, PartialEq, Clone)]
pub struct ExprUnary<Leaf> {
    /// Operator applied to the argument
    pub op: UnaryOperator,

    /// Argument the operator operates on
    pub arg: Box<Expr<Leaf>>,
}

/// Expression using an operator with two arguments
#[derive(Debug, PartialEq, Clone)]
pub struct ExprBinary<Leaf> {
    /// Operator applied to the arguments
    pub op: BinaryOperator,

    /// Arguments the operator operates on
    pub args: Box<[Expr<Leaf>; 2]>,
}

/// Expression using an operator with three arguments
#[derive(Debug, PartialEq, Clone)]
pub struct ExprTernary<Leaf> {
    /// Operator applied to the arguments
    pub op: TernaryOperator,

    /// Arguments the operator operates on
    pub args: Box<[Expr<Leaf>; 3]>,
}

/// Expression using an operator with N arguments
#[derive(Debug, PartialEq, Clone)]
pub struct ExprNary<Leaf> {
    /// Operator applied to the arguments
    pub op: NaryOperator,

    /// Arguments the operator operates on
    pub args: Vec<Expr<Leaf>>,
}

/// An SQL expression's leaves
///
/// `rorm-sql`'s only implementation is [`ColumnOrValue`].
/// It only supports borrows, meaning the column names and values are owned outside the AST.
pub trait ExprLeaf {
    /// Borrows the leaf as a column or value
    fn column_or_value(&self) -> ColumnOrValue<'_>;
}

/// Either a column or a value
///
/// This is the "leaf" type of [`Expr`] accessed through the [`ExprLeaf`] trait.
#[derive(Debug, PartialEq, Clone)]
pub enum ColumnOrValue<'a> {
    /// Representation of a column name with
    /// an optional table name
    Column {
        /// Name of the table
        table_name: Option<&'a str>,
        /// Name of the column
        column_name: &'a str,
    },

    /// Representation of a value.
    Value(Value<'a>),
}
impl ExprLeaf for ColumnOrValue<'_> {
    fn column_or_value(&self) -> ColumnOrValue<'_> {
        self.clone()
    }
}

/// Operator of an [`ExprUnary`]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum UnaryOperator {
    /// `{} IS NULL"
    IsNull,
    /// `{} IS NOT NULL"
    IsNotNull,
    /// "EXISTS {}`
    Exists,
    /// "NOT EXISTS {}`
    NotExists,
    /// "NOT {}`
    Not,
}

/// Operator of an [`ExprBinary`]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum BinaryOperator {
    /// `{} = {}`
    Equals,
    /// `{} <> {}`
    NotEquals,
    /// `{} > {}`
    Greater,
    /// `{} >= {}`
    GreaterOrEquals,
    /// `{} < {}`
    Less,
    /// `{} <= {}`
    LessOrEquals,
    /// `{} LIKE {}`
    Like,
    /// `{} NOT LIKE {}`
    NotLike,
    /// `{} REGEXP {}`
    Regexp,
    /// `{} NOT REGEXP {}`
    NotRegexp,
    /// `{} IN {}`
    In,
    /// `{} NOT IN {}`
    NotIn,
    /// `{} ILIKE {}` (postgres feature)
    #[cfg(feature = "postgres-only")]
    ILike,
    /// `{} NOT ILIKE {}` (postgres feature)
    #[cfg(feature = "postgres-only")]
    NotILike,
    /// `{} << {}` for `inet` (postgres feature)
    #[cfg(feature = "postgres-only")]
    Contained,
    /// `{} <<= {}` for `inet` (postgres feature)
    #[cfg(feature = "postgres-only")]
    ContainedOrEquals,
    /// `{} >> {}` for `inet` (postgres feature)
    #[cfg(feature = "postgres-only")]
    Contains,
    /// `{} >>= {}` for `inet` (postgres feature)
    #[cfg(feature = "postgres-only")]
    ContainsOrEquals,
    /// `{} = ANY({})`
    #[cfg(feature = "postgres-only")]
    EqualsAny,
    /// `{} <> ANY({})`
    #[cfg(feature = "postgres-only")]
    NotEqualsAny,
}

/// Operator of an [`ExprTernary`]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum TernaryOperator {
    /// `{} BETWEEN {} AND {}`
    Between,
    /// `{} NOT BETWEEN {} AND {}`
    NotBetween,
}

/// Operator of an [`ExprNary`]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum NaryOperator {
    /// `{} AND {} …`
    And,
    /// `{} AND {} …`
    Or,
}

impl<Leaf: ExprLeaf> BuildSql for ExprNary<Leaf> {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        let keyword = match self.op {
            NaryOperator::And => "AND ",
            NaryOperator::Or => "OR ",
        };
        builder.push_str("(");
        let mut args = self.args.iter();
        if let Some(first) = args.next() {
            first.push_to(builder);
            for arg in args {
                builder.push_str(" ");
                builder.push_str(keyword);
                arg.push_to(builder);
            }
        }
        builder.push_str(")");
    }
}

impl<Leaf: ExprLeaf> BuildSql for ExprTernary<Leaf> {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        let [lhs, mhs, rhs] = &*self.args;
        let keyword = match self.op {
            TernaryOperator::Between => "BETWEEN",
            TernaryOperator::NotBetween => "NOT BETWEEN",
        };
        builder.push_str("(");
        lhs.push_to(builder);
        builder.push_str(" ");
        builder.push_str(keyword);
        builder.push_str(" ");
        mhs.push_to(builder);
        builder.push_str(" AND ");
        rhs.push_to(builder);
        builder.push_str(")");
    }
}

impl<Leaf: ExprLeaf> BuildSql for ExprBinary<Leaf> {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        let [lhs, rhs] = &*self.args;
        let keyword = match self.op {
            BinaryOperator::Equals => "=",
            BinaryOperator::NotEquals => "<>",
            BinaryOperator::Greater => ">",
            BinaryOperator::GreaterOrEquals => ">=",
            BinaryOperator::Less => "<",
            BinaryOperator::LessOrEquals => "<=",
            BinaryOperator::Like => "LIKE",
            BinaryOperator::NotLike => "NOT LIKE",
            BinaryOperator::Regexp => "REGEXP",
            BinaryOperator::NotRegexp => "NOT REGEXP",
            BinaryOperator::In => "IN",
            BinaryOperator::NotIn => "NOT IN",
            #[cfg(feature = "postgres-only")]
            BinaryOperator::ILike => "ILIKE",
            #[cfg(feature = "postgres-only")]
            BinaryOperator::NotILike => "NOT ILIKE",
            #[cfg(feature = "postgres-only")]
            BinaryOperator::Contained => "<<",
            #[cfg(feature = "postgres-only")]
            BinaryOperator::ContainedOrEquals => "<<=",
            #[cfg(feature = "postgres-only")]
            BinaryOperator::Contains => ">>",
            #[cfg(feature = "postgres-only")]
            BinaryOperator::ContainsOrEquals => ">>=",
            #[cfg(feature = "postgres-only")]
            BinaryOperator::EqualsAny => "= ANY(",
            #[cfg(feature = "postgres-only")]
            BinaryOperator::NotEqualsAny => "<> ANY(",
        };
        builder.push_str("(");
        lhs.push_to(builder);
        builder.push_str(" ");
        builder.push_str(keyword);
        builder.push_str(" ");
        rhs.push_to(builder);
        #[cfg(feature = "sqlite")]
        if matches!(builder.dialect(), DBImpl::SQLite) && matches!(keyword, "LIKE" | "NOT LIKE") {
            // Sqlite does not default it
            builder.push_str(" ESCAPE '\'");
        }
        #[cfg(feature = "postgres-only")]
        if matches!(
            self.operator,
            BinaryOperator::EqualsAny | BinaryOperator::NotEqualsAny
        ) {
            builder.push_str(")");
        }
        builder.push_str(")");
    }
}

impl<Leaf: ExprLeaf> BuildSql for ExprUnary<Leaf> {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        let (postfix, keyword) = match self.op {
            UnaryOperator::IsNull => (true, "IS NULL"),
            UnaryOperator::IsNotNull => (true, "IS NOT NULL"),
            UnaryOperator::Exists => (false, "EXISTS"),
            UnaryOperator::NotExists => (false, "NOT EXISTS"),
            UnaryOperator::Not => (false, "NOT"),
        };
        builder.push_str("(");
        if postfix {
            self.arg.push_to(builder);
            builder.push_str(" ");
            builder.push_str(keyword);
        } else {
            builder.push_str(keyword);
            builder.push_str(" ");
            self.arg.push_to(builder);
        }
        builder.push_str(")");
    }
}

impl<Leaf: ExprLeaf> BuildSql for Expr<Leaf> {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        match self {
            Expr::Leaf(x) => match x.column_or_value() {
                ColumnOrValue::Column {
                    table_name,
                    column_name,
                } => match builder.dialect() {
                    #[cfg(feature = "sqlite")]
                    DBImpl::SQLite => {
                        if let Some(table_name) = table_name {
                            builder.push_fmt(format_args!("\"{table_name}\"."));
                        }
                        builder.push_str(column_name);
                    }
                    #[cfg(feature = "postgres")]
                    DBImpl::Postgres => {
                        if let Some(table_name) = table_name {
                            builder.push_fmt(format_args!("\"{table_name}\"."));
                        }
                        builder.push_str(column_name);
                    }
                },
                ColumnOrValue::Value(x) => builder.push_value(x),
            },
            Expr::Unary(x) => x.push_to(builder),
            Expr::Binary(x) => x.push_to(builder),
            Expr::Ternary(x) => x.push_to(builder),
            Expr::Nary(x) => x.push_to(builder),
        }
    }
}

/// This macro is used to simplify the creation of conjunctive [Expr]s.
/// It takes a variadic amount of conditions and places them in a [Expr::Conjunction].
///
/// It does **not** try to simplify any conditions where one or no conditions are passed,
/// so no one gets confused. This also ensures, that the return type of this macro
/// is always [Expr::Conjunction].
///
/// **Usage**:
///
/// Just like `vec!`:
///
/// ```
/// use rorm_sql::and;
/// use rorm_sql::expr::Expr;
///
/// fn and<Leaf>(a: Expr<Leaf>, b: Expr<Leaf>, c: Expr<Leaf>) -> Expr<Leaf> {
///     and![a, b, c]
/// }
/// ```
#[macro_export]
macro_rules! and {
    ($($expr:expr),* $(,)?) => {
        $crate::expr::Expr::Nary($crate::expr::ExprNary {
            op: $crate::expr::NaryOperator::And,
            args: vec![$($expr,)*],
        })
    };
}

/// This macro is used to simplify the creation of disjunctive [Expr]s.
/// It takes a variadic amount of conditions and places them in a [Expr::Disjunction].
///
/// It does **not** try to simplify any conditions where one or no conditions are passed,
/// so no one gets confused. This also ensures, that the return type of this macro
/// is always [Expr::Disjunction].
///
/// **Usage**:
///
/// Just like `vec!`:
///
/// ```
/// use rorm_sql::or;
/// use rorm_sql::expr::Expr;
///
/// fn or<Leaf>(a: Expr<Leaf>, b: Expr<Leaf>, c: Expr<Leaf>) -> Expr<Leaf> {
///     or![a, b, c]
/// }
/// ```
#[macro_export]
macro_rules! or {
    ($($expr:expr),* $(,)?) => {
        $crate::expr::Expr::Nary($crate::expr::ExprNary {
            op: $crate::expr::NaryOperator::Or,
            args: vec![$($expr,)*],
        })
    };
}
