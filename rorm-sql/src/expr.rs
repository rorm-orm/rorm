use std::fmt::Debug;
use std::fmt::Error;
use std::fmt::Write;

#[cfg(feature = "postgres")]
use crate::db_specific::postgres;
#[cfg(feature = "sqlite")]
use crate::db_specific::sqlite;
use crate::value::NullType;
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

/**
Trait implementing constructing sql queries from a condition tree.

This trait auto implements `build` which has a simpler api from the more complex `build_to_writer`.
 */
pub trait BuildCondition {
    /**
    This method is used to convert a condition to SQL.
     */
    fn build<'a>(&'a self, dialect: DBImpl, lookup: &mut Vec<Value<'a>>) -> String {
        let mut string = String::new();
        self.build_to_writer(&mut string, dialect, lookup)
            .expect("Writing to a string shouldn't fail");
        string
    }

    /**
    This method is used to convert a condition to SQL without allocating a dedicated string.
     */
    fn build_to_writer<'a>(
        &'a self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error>;
}

impl<Leaf: ExprLeaf> BuildCondition for ExprNary<Leaf> {
    fn build_to_writer<'a>(
        &'a self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
        let keyword = match self.op {
            NaryOperator::And => "AND ",
            NaryOperator::Or => "OR ",
        };
        write!(writer, "(")?;
        let mut args = self.args.iter();
        if let Some(first) = args.next() {
            first.build_to_writer(writer, dialect, lookup)?;
            for arg in args {
                write!(writer, " {keyword}")?;
                arg.build_to_writer(writer, dialect, lookup)?;
            }
        }
        write!(writer, ")")?;
        Ok(())
    }
}

impl<Leaf: ExprLeaf> BuildCondition for ExprTernary<Leaf> {
    fn build_to_writer<'a>(
        &'a self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
        let [lhs, mhs, rhs] = &*self.args;
        let keyword = match self.op {
            TernaryOperator::Between => "BETWEEN",
            TernaryOperator::NotBetween => "NOT BETWEEN",
        };
        write!(writer, "(")?;
        lhs.build_to_writer(writer, dialect, lookup)?;
        write!(writer, " {keyword} ")?;
        mhs.build_to_writer(writer, dialect, lookup)?;
        write!(writer, " AND ")?;
        rhs.build_to_writer(writer, dialect, lookup)?;
        write!(writer, ")")?;
        Ok(())
    }
}

impl<Leaf: ExprLeaf> BuildCondition for ExprBinary<Leaf> {
    fn build_to_writer<'a>(
        &'a self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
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
        write!(writer, "(")?;
        lhs.build_to_writer(writer, dialect, lookup)?;
        write!(writer, " {keyword} ")?;
        rhs.build_to_writer(writer, dialect, lookup)?;
        #[cfg(feature = "sqlite")]
        if matches!(dialect, DBImpl::SQLite) && matches!(keyword, "LIKE" | "NOT LIKE") {
            // Sqlite does not default it
            write!(writer, " ESCAPE '\'")?;
        }
        #[cfg(feature = "postgres-only")]
        if matches!(
            self.operator,
            BinaryOperator::EqualsAny | BinaryOperator::NotEqualsAny
        ) {
            write!(writer, ")")?;
        }
        write!(writer, ")")?;
        Ok(())
    }
}

impl<Leaf: ExprLeaf> BuildCondition for ExprUnary<Leaf> {
    fn build_to_writer<'a>(
        &'a self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
        let (postfix, keyword) = match self.op {
            UnaryOperator::IsNull => (true, "IS NULL"),
            UnaryOperator::IsNotNull => (true, "IS NOT NULL"),
            UnaryOperator::Exists => (false, "EXISTS"),
            UnaryOperator::NotExists => (false, "NOT EXISTS"),
            UnaryOperator::Not => (false, "NOT"),
        };
        write!(writer, "(")?;
        if postfix {
            self.arg.build_to_writer(writer, dialect, lookup)?;
            write!(writer, " {keyword}")?;
        } else {
            write!(writer, "{keyword} ")?;
            self.arg.build_to_writer(writer, dialect, lookup)?;
        }
        write!(writer, ")")?;
        Ok(())
    }
}

impl<Leaf: ExprLeaf> BuildCondition for Expr<Leaf> {
    fn build_to_writer<'a>(
        &'a self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
        match self {
            Expr::Leaf(x) => match x.column_or_value() {
                ColumnOrValue::Column {
                    table_name,
                    column_name,
                } => match dialect {
                    #[cfg(feature = "sqlite")]
                    DBImpl::SQLite => {
                        if let Some(table_name) = table_name {
                            write!(writer, "\"{table_name}\".")?;
                        }
                        write!(writer, "{column_name}")
                    }
                    #[cfg(feature = "postgres")]
                    DBImpl::Postgres => {
                        if let Some(table_name) = table_name {
                            write!(writer, "\"{table_name}\".")?;
                        }
                        write!(writer, "{column_name}")
                    }
                },
                ColumnOrValue::Value(value) => match value {
                    Value::Choice(c) => match dialect {
                        #[cfg(feature = "sqlite")]
                        DBImpl::SQLite => write!(writer, "{}", sqlite::fmt(&c)),
                        #[cfg(feature = "postgres")]
                        DBImpl::Postgres => write!(writer, "{}", postgres::fmt(&c)),
                    },
                    Value::Null(NullType::Choice) => write!(writer, "NULL"),

                    _ => {
                        lookup.push(value.clone());
                        match dialect {
                            #[cfg(feature = "sqlite")]
                            DBImpl::SQLite => {
                                write!(writer, "?")
                            }
                            #[cfg(feature = "postgres")]
                            DBImpl::Postgres => {
                                write!(writer, "${}", lookup.len())
                            }
                        }
                    }
                },
            },
            Expr::Unary(x) => x.build_to_writer(writer, dialect, lookup),
            Expr::Binary(x) => x.build_to_writer(writer, dialect, lookup),
            Expr::Ternary(x) => x.build_to_writer(writer, dialect, lookup),
            Expr::Nary(x) => x.build_to_writer(writer, dialect, lookup),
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
