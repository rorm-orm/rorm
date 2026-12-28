use std::fmt::Write;

use crate::expr::BuildCondition;
use crate::expr::Expr;
use crate::expr::ExprLeaf;
use crate::join_table::Join;
use crate::select_column::SelectExpr;
use crate::DBImpl;
use crate::Value;

/// AST of a `SELECT` statement
#[derive(Debug)]
pub struct Select<ExprLeaf> {
    /// Deduplicates rows
    pub distinct: bool,

    /// What to select
    pub exprs: Vec<SelectExpr>,

    /// Table name to select from
    pub from: String,

    /// Table joins
    pub joins: Vec<Join<ExprLeaf>>,

    /// Condition which rows to select
    pub condition: Option<Expr<ExprLeaf>>,

    /// Columns by which to order the select rows
    pub order_by: Vec<OrderBy>,

    /// Limits the number of to select
    pub limit: Option<u64>,

    /// Skips the first `n` rows
    pub offset: Option<u64>,

    #[cfg(feature = "postgres-only")]
    pub locking_clause: Option<LockingClause>,
}

/**
Representation of an entry in a ORDER BY expression
*/
#[derive(Debug, Clone)]
pub struct OrderBy {
    /// Ordering to apply
    pub ordering: Ordering,

    /// Optional table name
    pub table: Option<String>,

    /// Column to apply the ordering to
    pub column: String,
}

/**
All supported orderings
 */
#[derive(Debug, Copy, Clone)]
pub enum Ordering {
    /// Ascending ordering
    Asc,
    /// Descending ordering
    Desc,
}

/// A `SELECT` statement's locking clause
#[cfg(feature = "postgres-only")]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub struct LockingClause {
    /// Strength of the row lock
    pub strength: LockStrength,

    /// How to acquire the row lock
    pub acquire: LockAcquire,
}

#[cfg(feature = "postgres-only")]
/// Strength of a `SELECT` statement's row lock
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum LockStrength {
    /// `SELECT ... FOR UPDATE;`
    Update,
    /// `SELECT ... FOR NO KEY UPDATE;`
    NoKeyUpdate,
    /// `SELECT ... FOR SHARE;`
    Share,
    /// `SELECT ... FOR KEY SHARE;`
    KeyShare,
}

#[cfg(feature = "postgres-only")]
/// How to acquire a `SELECT` statement's row lock
#[derive(Default, Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum LockAcquire {
    /// `SELECT ... FOR <strength>;`
    #[default]
    Wait,
    /// `SELECT ... FOR <strength> NOWAIT;`
    NoWait,
    /// `SELECT ... FOR <strength> SKIP LOCKED;`
    SkipLocked,
}

impl<Leaf: ExprLeaf> Select<Leaf> {
    /// Constructs the sql string for `dialect`
    pub fn build(&self, dialect: DBImpl) -> (String, Vec<Value<'_>>) {
        let mut sql;
        let mut values = Vec::new();

        match dialect {
            #[cfg(feature = "sqlite")]
            DBImpl::SQLite => {
                sql = format!("SELECT{} ", if self.distinct { " DISTINCT" } else { "" });

                for (idx, column) in self.exprs.iter().enumerate() {
                    column.build(dialect, &mut sql);

                    if idx != self.exprs.len() - 1 {
                        write!(sql, ", ").unwrap();
                    }
                }

                write!(sql, " FROM \"{}\"", self.from).unwrap();

                for x in &self.joins {
                    write!(sql, " ").unwrap();
                    x.build(dialect, &mut sql, &mut values);
                }

                if let Some(c) = &self.condition {
                    write!(sql, " WHERE {}", c.build(DBImpl::SQLite, &mut values)).unwrap()
                };

                if !self.order_by.is_empty() {
                    write!(sql, " ORDER BY ").unwrap();

                    for (idx, entry) in self.order_by.iter().enumerate() {
                        if let Some(table_name) = &entry.table {
                            write!(sql, "\"{table_name}\".").unwrap();
                        };
                        write!(
                            sql,
                            "{}{}",
                            entry.column,
                            match entry.ordering {
                                Ordering::Asc => "",
                                Ordering::Desc => " DESC",
                            }
                        )
                        .unwrap();

                        if idx != self.order_by.len() - 1 {
                            write!(sql, ", ").unwrap();
                        }
                    }
                };

                if let Some(limit) = self.limit {
                    write!(sql, " LIMIT {limit}").unwrap();
                    if let Some(offset) = self.offset {
                        write!(sql, " OFFSET {offset}").unwrap();
                    }
                };

                write!(sql, ";").unwrap();
            }
            #[cfg(feature = "postgres")]
            DBImpl::Postgres => {
                sql = format!("SELECT{} ", if self.distinct { " DISTINCT" } else { "" });

                for (idx, column) in self.exprs.iter().enumerate() {
                    column.build(dialect, &mut sql);

                    if idx != self.exprs.len() - 1 {
                        write!(sql, ", ").unwrap();
                    }
                }

                write!(sql, " FROM \"{}\"", self.from).unwrap();

                for x in &self.joins {
                    write!(sql, " ").unwrap();
                    x.build(dialect, &mut sql, &mut values);
                }

                if let Some(c) = &self.condition {
                    write!(sql, " WHERE {}", c.build(DBImpl::Postgres, &mut values)).unwrap()
                };

                if !self.order_by.is_empty() {
                    write!(sql, " ORDER BY ").unwrap();

                    for (idx, entry) in self.order_by.iter().enumerate() {
                        if let Some(table_name) = &entry.table {
                            write!(sql, "\"{table_name}\".").unwrap();
                        };
                        write!(
                            sql,
                            "\"{}\"{}",
                            entry.column,
                            match entry.ordering {
                                Ordering::Asc => "",
                                Ordering::Desc => " DESC",
                            }
                        )
                        .unwrap();

                        if idx != self.order_by.len() - 1 {
                            write!(sql, ", ").unwrap();
                        }
                    }
                };

                if let Some(limit) = self.limit {
                    write!(sql, " LIMIT {limit}").unwrap();
                    if let Some(offset) = self.offset {
                        write!(sql, " OFFSET {offset}").unwrap();
                    }
                };

                #[cfg(feature = "postgres-only")]
                if let Some(locking) = self.locking_clause {
                    write!(
                        sql,
                        " FOR {}{}",
                        match locking.strength {
                            LockStrength::Update => "UPDATE",
                            LockStrength::NoKeyUpdate => "NO KEY UPDATE",
                            LockStrength::Share => "SHARE",
                            LockStrength::KeyShare => "KEY SHARE",
                        },
                        match locking.acquire {
                            LockAcquire::Wait => "",
                            LockAcquire::NoWait => " NOWAIT",
                            LockAcquire::SkipLocked => " SKIP LOCKED",
                        }
                    )
                    .unwrap();
                }

                write!(sql, ";").unwrap();
            }
        }

        (sql, values)
    }
}
