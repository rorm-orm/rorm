use std::fmt::Write;

#[cfg(feature = "postgres")]
use crate::db_specific::postgres;
#[cfg(feature = "sqlite")]
use crate::db_specific::sqlite;
use crate::on_conflict::OnConflict;
use crate::value::NullType;
use crate::{DBImpl, Value};

/// AST of an `INSERT` statement
#[derive(Debug)]
pub struct Insert {
    /// Table name
    pub table: String,

    /// Column names
    pub columns: Vec<String>,

    /// List of rows to insert
    ///
    /// The outer vec stores rows where each row is an inner vec which stores the row's values.
    /// All inner vecs must have the same length as `columns`.
    pub row_values: Vec<Vec<Value<'static>>>,

    /// What to do if the inserted rows conflict with other rows?
    pub on_conflict: OnConflict,

    /// Columns to return for each inserted row
    pub returning: Option<Vec<String>>,
}

impl Insert {
    /// Constructs the sql string for `dialect`
    pub fn build(self, dialect: DBImpl) -> (String, Vec<Value<'static>>) {
        let mut lookup = Vec::new();
        match dialect {
            #[cfg(feature = "sqlite")]
            DBImpl::SQLite => {
                // Handle case, if no columns should be inserted, aka an empty insert
                if self.columns.is_empty() {
                    let mut s = format!(
                        "INSERT {}INTO \"{}\" DEFAULT VALUES",
                        match self.on_conflict {
                            OnConflict::ABORT => "OR ABORT ",
                            OnConflict::ROLLBACK => "OR ROLLBACK ",
                        },
                        self.table,
                    );

                    if let Some(ret_clause) = self.returning {
                        write!(s, " RETURNING ").unwrap();

                        for (idx, c) in ret_clause.iter().enumerate() {
                            write!(s, "\"{c}\"").unwrap();

                            if idx != ret_clause.len() - 1 {
                                write!(s, ", ").unwrap();
                            }
                        }
                    }
                    write!(s, ";").unwrap();

                    return (s, lookup);
                }

                let mut s = format!(
                    "INSERT {}INTO \"{}\" (",
                    match self.on_conflict {
                        OnConflict::ABORT => "OR ABORT ",
                        OnConflict::ROLLBACK => "OR ROLLBACK ",
                    },
                    self.table,
                );
                for (idx, x) in self.columns.iter().enumerate() {
                    write!(s, "\"{x}\"").unwrap();
                    if idx != self.columns.len() - 1 {
                        write!(s, ", ").unwrap();
                    }
                }
                write!(s, ") VALUES ").unwrap();

                for (idx, x) in self.row_values.iter().enumerate() {
                    write!(s, "(").unwrap();
                    for (idx_2, y) in x.iter().enumerate() {
                        match y {
                            #[allow(deprecated)]
                            Value::Ident(st) => write!(s, "\"{}\"", *st).unwrap(),
                            Value::Choice(c) => write!(s, "{}", sqlite::fmt(c)).unwrap(),
                            Value::Null(NullType::Choice) => write!(s, "NULL").unwrap(),
                            _ => {
                                lookup.push(*y);
                                write!(s, "?").unwrap();
                            }
                        }
                        if idx_2 != x.len() - 1 {
                            write!(s, ", ").unwrap();
                        }
                    }
                    write!(s, ")").unwrap();
                    if idx != self.row_values.len() - 1 {
                        write!(s, ", ").unwrap();
                    }
                }

                if let Some(ret_clause) = self.returning {
                    write!(s, " RETURNING ").unwrap();

                    for (idx, c) in ret_clause.iter().enumerate() {
                        write!(s, "\"{c}\"").unwrap();

                        if idx != ret_clause.len() - 1 {
                            write!(s, ", ").unwrap();
                        }
                    }
                }

                write!(s, ";").unwrap();

                (s, lookup)
            }
            #[cfg(feature = "postgres")]
            DBImpl::Postgres => {
                if self.columns.is_empty() {
                    let mut s = format!("INSERT INTO \"{}\" DEFAULT VALUES", self.table);

                    if let Some(ret_clause) = self.returning {
                        write!(s, " RETURNING ").unwrap();

                        for (idx, c) in ret_clause.iter().enumerate() {
                            write!(s, "\"{c}\"").unwrap();

                            if idx != ret_clause.len() - 1 {
                                write!(s, ", ").unwrap();
                            }
                        }
                    }
                    write!(s, ";").unwrap();

                    return (s, lookup);
                }

                let mut s = format!("INSERT INTO \"{}\" (", self.table);
                for (idx, x) in self.columns.iter().enumerate() {
                    write!(s, "\"{x}\"").unwrap();
                    if idx != self.columns.len() - 1 {
                        write!(s, ", ").unwrap();
                    }
                }
                write!(s, ") VALUES ").unwrap();

                for (idx, x) in self.row_values.iter().enumerate() {
                    write!(s, "(").unwrap();
                    for (idx_2, y) in x.iter().enumerate() {
                        match y {
                            #[allow(deprecated)]
                            Value::Ident(st) => write!(s, "\"{}\"", *st).unwrap(),
                            Value::Choice(c) => write!(s, "{}", postgres::fmt(c)).unwrap(),
                            Value::Null(NullType::Choice) => write!(s, "NULL").unwrap(),
                            _ => {
                                lookup.push(*y);
                                write!(s, "${}", lookup.len()).unwrap();
                            }
                        }
                        if idx_2 != x.len() - 1 {
                            write!(s, ", ").unwrap();
                        }
                    }
                    write!(s, ")").unwrap();
                    if idx != self.row_values.len() - 1 {
                        write!(s, ", ").unwrap();
                    }
                }

                if let Some(ret_clause) = self.returning {
                    write!(s, " RETURNING ").unwrap();

                    for (idx, c) in ret_clause.iter().enumerate() {
                        write!(s, "\"{c}\"").unwrap();

                        if idx != ret_clause.len() - 1 {
                            write!(s, ", ").unwrap();
                        }
                    }
                }

                write!(s, ";").unwrap();

                (s, lookup)
            }
        }
    }
}
