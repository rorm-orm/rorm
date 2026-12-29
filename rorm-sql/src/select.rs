use crate::builder::BuildSql;
use crate::builder::SqlBuilder;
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
        let mut builder = SqlBuilder::new(dialect);
        self.push_to(&mut builder);
        builder.finish()
    }
}

impl<Leaf: ExprLeaf> BuildSql for Select<Leaf> {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        builder.push_str("SELECT ");
        if self.distinct {
            builder.push_str("DISTINCT ");
        }

        for (idx, column) in self.exprs.iter().enumerate() {
            column.push_to(builder);
            if idx != self.exprs.len() - 1 {
                builder.push_str(", ");
            }
        }

        builder.push_fmt(format_args!(" FROM \"{}\"", self.from));
        for join in &self.joins {
            builder.push_str(" ");
            join.push_to(builder);
        }

        if let Some(condition) = &self.condition {
            builder.push_str(" WHERE ");
            condition.push_to(builder);
        };

        if !self.order_by.is_empty() {
            builder.push_str(" ORDER BY ");
            for (idx, entry) in self.order_by.iter().enumerate() {
                if let Some(table_name) = &entry.table {
                    builder.push_fmt(format_args!("\"{table_name}\"."));
                };
                match builder.dialect() {
                    #[cfg(feature = "sqlite")]
                    DBImpl::SQLite => builder.push_str(&entry.column),
                    #[cfg(feature = "postgres")]
                    DBImpl::Postgres => builder.push_fmt(format_args!("\"{}\"", entry.column)),
                }
                builder.push_str(match entry.ordering {
                    Ordering::Asc => "",
                    Ordering::Desc => " DESC",
                });
                if idx != self.order_by.len() - 1 {
                    builder.push_str(", ");
                }
            }
        }

        if let Some(limit) = self.limit {
            builder.push_fmt(format_args!(" LIMIT {limit}"));
            if let Some(offset) = self.offset {
                builder.push_fmt(format_args!(" OFFSET {offset}"));
            }
        };

        #[cfg(feature = "postgres-only")]
        if let Some(locking) = self.locking_clause {
            builder.push_str(" FOR ");
            builder.push_str(match locking.strength {
                LockStrength::Update => "UPDATE",
                LockStrength::NoKeyUpdate => "NO KEY UPDATE",
                LockStrength::Share => "SHARE",
                LockStrength::KeyShare => "KEY SHARE",
            });
            builder.push_str(match locking.acquire {
                LockAcquire::Wait => "",
                LockAcquire::NoWait => " NOWAIT",
                LockAcquire::SkipLocked => " SKIP LOCKED",
            });
        }

        builder.push_str(";");
    }
}
