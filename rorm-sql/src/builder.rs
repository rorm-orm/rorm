//! Builder and trait for all pieces of an SQL AST

use std::fmt;
use std::fmt::Write;

#[cfg(feature = "postgres")]
use crate::db_specific::postgres;
#[cfg(feature = "sqlite")]
use crate::db_specific::sqlite;
use crate::value::NullType;
use crate::value::Value;
use crate::DBImpl;

/// A piece of an SQL AST
pub trait BuildSql {
    /// Pushes this part of an SQL AST to an `SqlBuilder`
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>);
}

/// A single SQL statement being built.
pub struct SqlBuilder<'v> {
    dialect: DBImpl,
    sql: String,
    values: Vec<Value<'v>>,
}
impl<'v> SqlBuilder<'v> {
    /// Constructs a new sql builder for `dialect`
    pub fn new(dialect: DBImpl) -> Self {
        Self {
            dialect,
            sql: "".to_string(),
            values: vec![],
        }
    }

    /// Returns the builder's `dialect`
    pub fn dialect(&self) -> DBImpl {
        self.dialect
    }

    /// Is the builder's `dialect` Postgres?
    pub fn is_postgres(&self) -> bool {
        match self.dialect {
            #[cfg(feature = "sqlite")]
            DBImpl::SQLite => false,
            #[cfg(feature = "postgres")]
            DBImpl::Postgres => true,
        }
    }

    /// Is the builder's `dialect` SQLite?
    pub fn is_sqlite(&self) -> bool {
        match self.dialect {
            #[cfg(feature = "sqlite")]
            DBImpl::SQLite => true,
            #[cfg(feature = "postgres")]
            DBImpl::Postgres => false,
        }
    }

    /// Pushes a value with the appropriate placeholder
    pub fn push_value(&mut self, value: Value<'v>) {
        match value {
            Value::Choice(c) => match self.dialect {
                #[cfg(feature = "sqlite")]
                DBImpl::SQLite => self.push_fmt(format_args!("{}", sqlite::fmt(&c))),
                #[cfg(feature = "postgres")]
                DBImpl::Postgres => self.push_fmt(format_args!("{}", postgres::fmt(&c))),
            },
            Value::Null(NullType::Choice) => self.push_str("NULL"),
            _ => {
                self.values.push(value.clone());
                match self.dialect {
                    #[cfg(feature = "sqlite")]
                    DBImpl::SQLite => self.push_str("?"),
                    #[cfg(feature = "postgres")]
                    DBImpl::Postgres => self.push_fmt(format_args!("${}", self.values.len())),
                }
            }
        }
    }

    /// Pushes a `str` to the sql
    pub fn push_str(&mut self, sql: &str) {
        self.sql.push_str(sql)
    }

    /// Pushes a `format_args!` to the sql
    pub fn push_fmt(&mut self, args: fmt::Arguments) {
        self.sql.write_fmt(args).unwrap()
    }

    /// Finished the builder returning the built sql and its bind params
    pub fn finish(self) -> (String, Vec<Value<'v>>) {
        (self.sql, self.values)
    }
}
