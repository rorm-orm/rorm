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

///  Any expression
#[derive(Debug, PartialEq, Clone)]
pub enum Expr<'a> {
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
    /// Representation of a unary condition.
    Unary(UnaryExpr<'a>),
    /// Representation of a binary condition.
    Binary(BinaryExpr<'a>),
    /// Representation of a ternary condition.
    Ternary(TernaryExpr<'a>),
    /// A list of [Expr]s, that get expanded to "{} AND {} ..."
    Conjunction(Vec<Expr<'a>>),
    /// A list of [Expr]s, that get expanded to "{} OR {} ..."
    Disjunction(Vec<Expr<'a>>),
}

/// An expression using a single value
#[derive(Debug, PartialEq, Clone)]
pub struct UnaryExpr<'a> {
    /// Operator applied to the value
    pub operator: UnaryOperator,

    /// Value the operator operates on
    pub value: Box<Expr<'a>>,
}

/// An expression using two values
#[derive(Debug, PartialEq, Clone)]
pub struct BinaryExpr<'a> {
    /// Operator applied to the values
    pub operator: BinaryOperator,

    /// Values the operator operates on
    pub values: Box<[Expr<'a>; 2]>,
}

/// An expression using three values
#[derive(Debug, PartialEq, Clone)]
pub struct TernaryExpr<'a> {
    /// Operator applied to the values
    pub operator: TernaryOperator,

    /// Values the operator operates on
    pub values: Box<[Expr<'a>; 3]>,
}

/// Operator of an [`UnaryExpr`]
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

/// Operator of an [`BinaryExpr`]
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

/// Operator of an [`TernaryExpr`]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum TernaryOperator {
    /// `{} BETWEEN {} AND {}`
    Between,
    /// `{} NOT BETWEEN {} AND {}`
    NotBetween,
}

/**
Trait implementing constructing sql queries from a condition tree.

This trait auto implements `build` which has a simpler api from the more complex `build_to_writer`.
 */
pub trait BuildCondition<'a>: 'a {
    /**
    This method is used to convert a condition to SQL.
     */
    fn build(&self, dialect: DBImpl, lookup: &mut Vec<Value<'a>>) -> String {
        let mut string = String::new();
        self.build_to_writer(&mut string, dialect, lookup)
            .expect("Writing to a string shouldn't fail");
        string
    }

    /**
    This method is used to convert a condition to SQL without allocating a dedicated string.
     */
    fn build_to_writer(
        &self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error>;
}

impl<'a> BuildCondition<'a> for TernaryExpr<'a> {
    fn build_to_writer(
        &self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
        let [lhs, mhs, rhs] = &*self.values;
        let keyword = match self.operator {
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

impl<'a> BuildCondition<'a> for BinaryExpr<'a> {
    fn build_to_writer(
        &self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
        let [lhs, rhs] = &*self.values;
        let keyword = match self.operator {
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

impl<'a> BuildCondition<'a> for UnaryExpr<'a> {
    fn build_to_writer(
        &self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
        let (postfix, keyword) = match self.operator {
            UnaryOperator::IsNull => (true, "IS NULL"),
            UnaryOperator::IsNotNull => (true, "IS NOT NULL"),
            UnaryOperator::Exists => (false, "EXISTS"),
            UnaryOperator::NotExists => (false, "NOT EXISTS"),
            UnaryOperator::Not => (false, "NOT"),
        };
        write!(writer, "(")?;
        if postfix {
            self.value.build_to_writer(writer, dialect, lookup)?;
            write!(writer, " {keyword}")?;
        } else {
            write!(writer, "{keyword} ")?;
            self.value.build_to_writer(writer, dialect, lookup)?;
        }
        write!(writer, ")")?;
        Ok(())
    }
}

impl<'a> BuildCondition<'a> for Expr<'a> {
    fn build_to_writer(
        &self,
        writer: &mut impl Write,
        dialect: DBImpl,
        lookup: &mut Vec<Value<'a>>,
    ) -> Result<(), Error> {
        match self {
            Expr::Column {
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
            Expr::Conjunction(conditions) | Expr::Disjunction(conditions) => {
                let keyword = match self {
                    Expr::Conjunction(_) => "AND ",
                    Expr::Disjunction(_) => "OR ",
                    _ => unreachable!("All other possibilities would pass the outer match arm"),
                };
                write!(writer, "(")?;
                if let Some(first) = conditions.first() {
                    first.build_to_writer(writer, dialect, lookup)?;
                    conditions.iter().enumerate().try_for_each(|(idx, cond)| {
                        if idx > 0 {
                            write!(writer, " {keyword}")?;
                            cond.build_to_writer(writer, dialect, lookup)?;
                        }
                        Ok(())
                    })?;
                }
                write!(writer, ")")?;
                Ok(())
            }
            Expr::Unary(unary) => unary.build_to_writer(writer, dialect, lookup),
            Expr::Binary(binary) => binary.build_to_writer(writer, dialect, lookup),
            Expr::Ternary(ternary) => ternary.build_to_writer(writer, dialect, lookup),
            Expr::Value(value) => match value {
                Value::Choice(c) => match dialect {
                    #[cfg(feature = "sqlite")]
                    DBImpl::SQLite => write!(writer, "{}", sqlite::fmt(c)),
                    #[cfg(feature = "postgres")]
                    DBImpl::Postgres => write!(writer, "{}", postgres::fmt(c)),
                },
                Value::Null(NullType::Choice) => write!(writer, "NULL"),

                _ => {
                    lookup.push(*value);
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
/// ```
/// use rorm_sql::and;
/// use rorm_sql::expr::Expr;
/// use rorm_sql::expr::BinaryExpr;
/// use rorm_sql::expr::BinaryOperator;
/// use rorm_sql::value::Value;
///
/// let condition = and!(
///     Expr::Binary(
///         BinaryExpr {
///             operator: BinaryOperator::Equals,
///             values: Box::new([
///                 Expr::Column { column_name: "id", table_name: None },
///                 Expr::Value(Value::I64(23)),
///             ])
///         }
///     ),
///     Expr::Binary(
///         BinaryExpr {
///             operator: BinaryOperator::Like,
///             values: Box::new([
///                 Expr::Column { column_name: "foo", table_name: None },
///                 Expr::Value(Value::String("%bar")),
///             ])
///         }
///     ),
/// );
/// ```
#[macro_export]
macro_rules! and {
    () => {{
        $crate::expr::Expr::Conjunction(vec![])
    }};
    ($($cond:expr),+ $(,)?) => {{
        $crate::expr::Expr::Conjunction(vec![$($cond),+])
    }};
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
/// ```
/// use rorm_sql::or;
/// use rorm_sql::expr::Expr;
/// use rorm_sql::expr::BinaryExpr;
/// use rorm_sql::expr::BinaryOperator;
/// use rorm_sql::value::Value;
///
/// let condition = or!(
///     Expr::Binary(
///         BinaryExpr {
///             operator: BinaryOperator::Equals,
///             values: Box::new([
///                 Expr::Column { column_name: "id", table_name: None },
///                 Expr::Value(Value::I64(23)),
///             ])
///         }
///     ),
///     Expr::Binary(
///         BinaryExpr {
///             operator: BinaryOperator::Like,
///             values: Box::new([
///                 Expr::Column { column_name: "foo", table_name: None },
///                 Expr::Value(Value::String("%bar")),
///             ])
///         }
///     ),
/// );
/// ```
#[macro_export]
macro_rules! or {
    () => {{
        $crate::expr::Expr::Disjunction(vec![])
    }};
    ($($cond:expr),+ $(,)?) => {{
        $crate::expr::Expr::Disjunction(vec![$($cond),+])
    }};
}

#[cfg(test)]
mod test {
    use crate::expr::Expr;
    use crate::value::Value;

    #[test]
    fn empty_and() {
        assert_eq!(and!(), Expr::Conjunction(vec![]))
    }

    #[test]
    fn empty_or() {
        assert_eq!(or!(), Expr::Disjunction(vec![]))
    }

    #[test]
    fn and_01() {
        assert_eq!(
            and!(Expr::Value(Value::String("foo"))),
            Expr::Conjunction(vec![Expr::Value(Value::String("foo"))])
        );
    }
    #[test]
    fn and_02() {
        assert_eq!(
            and!(
                Expr::Value(Value::String("foo")),
                Expr::Value(Value::String("foo"))
            ),
            Expr::Conjunction(vec![
                Expr::Value(Value::String("foo")),
                Expr::Value(Value::String("foo"))
            ])
        );
    }

    #[test]
    fn or_01() {
        assert_eq!(
            or!(Expr::Value(Value::String("foo"))),
            Expr::Disjunction(vec![Expr::Value(Value::String("foo"))])
        );
    }
    #[test]
    fn or_02() {
        assert_eq!(
            or!(
                Expr::Value(Value::String("foo")),
                Expr::Value(Value::String("foo"))
            ),
            Expr::Disjunction(vec![
                Expr::Value(Value::String("foo")),
                Expr::Value(Value::String("foo"))
            ])
        );
    }
}
