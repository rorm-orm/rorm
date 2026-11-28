//! [`Database`] struct and several common operations

use std::borrow::Cow;
use std::sync::Arc;

use rorm_declaration::config::DatabaseDriver;
use rorm_sql::conditional;
use rorm_sql::delete::Delete;
use rorm_sql::insert::Insert;
use rorm_sql::join_table::{JoinTableData, JoinTableImpl};
use rorm_sql::ordering::OrderByEntry;
#[cfg(feature = "postgres-only")]
use rorm_sql::select::LockingClause;
use rorm_sql::select_column::SelectColumnData;
use rorm_sql::update::Update;
use rorm_sql::value::Value;
use rorm_sql::DBImpl;
use tracing::warn;

use crate::error::Error;
use crate::executor::{Executor, FetchGeneric};
use crate::internal::any::AnyPool;
pub use crate::query_type::QueryType;
use crate::row::Row;
use crate::transaction::Transaction;
use crate::transaction::TransactionError;

/**
Type alias for [`SelectColumnData`].

As all databases use currently the same fields, a type alias is sufficient.
*/
pub type ColumnSelector<'a> = SelectColumnData<'a>;

/**
Type alias for [`JoinTableData`].

As all databases use currently the same fields, a type alias is sufficient.
*/
pub type JoinTable<'until_build, 'post_build> = JoinTableData<'until_build, 'post_build>;

/// Tables to join in a [`delete`] or [`update`] bundled with the target table's primary key.
///
/// The join conditions and the statement's condition reference the target table
/// by its plain name, like in [`query`].
#[derive(Copy, Clone, Debug)]
pub struct Joins<'a> {
    /// Name of the target table's primary key column
    ///
    /// It is only used if a table is joined with another type than [`JoinType::Join`](rorm_sql::join_table::JoinType::Join).
    pub primary_key: &'a str,

    /// Tables to join
    ///
    /// An empty slice is the same as passing no `Joins` at all.
    pub tables: &'a [JoinTable<'a, 'a>],
}

/// Maps the tables of an optional [`Joins`] onto `dialect`
///
/// The conditions are borrowed, not cloned.
fn dialect_join_tables<'a: 'p, 'p>(
    dialect: DBImpl,
    joins: Option<Joins<'a>>,
) -> Vec<JoinTableImpl<'p, 'p>> {
    joins
        .iter()
        .flat_map(|joins| joins.tables)
        .map(|j| {
            dialect.join_table(
                j.join_type,
                j.table_name,
                j.join_alias,
                Cow::Borrowed(&*j.join_condition),
            )
        })
        .collect()
}

/// Configuration use in [`Database::connect`].
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DatabaseConfiguration {
    /// The driver and its corresponding settings
    pub driver: DatabaseDriver,

    /// Minimal connections to initialize upfront.
    ///
    /// Must be greater than `0` and can't be larger than `max_connections`.
    pub min_connections: u32,

    /// Maximum connections that allowed to be created.
    ///
    /// Must be greater than `0`.
    pub max_connections: u32,
}

impl DatabaseConfiguration {
    /**
    Create a new database configuration with some defaults set.

    **Defaults**:
    - `min_connections`: 1
    - `max_connections`: 10

    **Parameter**:
    - `driver`: [`DatabaseDriver`]: Configuration of the database driver.
    */
    pub fn new(driver: DatabaseDriver) -> Self {
        DatabaseConfiguration {
            driver,
            min_connections: 1,
            max_connections: 10,
        }
    }
}

/// Handle to a pool of database connections
///
/// Executing sql statements is done through the [`Executor`] trait
/// which is implemented on `&Database`.
///
/// Common operations are implemented as functions in the [`database`](self) module.
///
/// Cloning is cheap i.e. two `Arc`s.
#[derive(Clone)]
pub struct Database(pub(crate) AnyPool, Arc<()>);

impl Database {
    /// Connects to the database using `configuration`
    pub async fn connect(configuration: DatabaseConfiguration) -> Result<Self, Error> {
        Ok(Self(AnyPool::connect(configuration).await?, Arc::new(())))
    }

    /// Starts a new transaction
    ///
    /// `&mut Transaction` implements [`Executor`] like `&Database` does
    /// but its database operations can be reverted using [`Transaction::rollback`]
    /// or simply dropping the transaction without calling [`Transaction::commit`].
    pub async fn start_transaction(&self) -> Result<Transaction, Error> {
        Ok(Transaction::new(self.0.begin().await?))
    }

    /// Closes the database connection
    ///
    /// While calling this method is not strictly necessary,
    /// terminating your program without it
    /// might result in some final queries not being flushed properly.
    ///
    /// This method consumes the database handle,
    /// but actually all handles created using `clone` will become invalid after this call.
    /// This means any further operation would result in an `Err`
    pub async fn close(self) {
        self.0.close().await;
    }
}

#[cfg(feature = "postgres-only")]
impl Database {
    /// Accesses the raw underlying connection pool
    ///
    /// This can be used to access some postgres specific features
    /// which sqlx implements but rorm doesn't (yet).
    pub fn as_pool(&self) -> &sqlx::postgres::PgPool {
        match &self.0 {
            AnyPool::Postgres(x) => x,
        }
    }
}

impl Drop for Database {
    /// Checks whether [`Database::close`] has been called before the last instance is dropped
    fn drop(&mut self) {
        // The use of strong_count should be correct:
        // - the arc is private and we don't create WeakRefs
        // => when observing a strong_count of 1, there can't be any remaining refs
        if Arc::strong_count(&self.1) == 1 && !self.0.is_closed() {
            warn!("Database has been dropped without calling close. This might cause the last queries to not be flushed properly");
        }
    }
}

/// Executes a simple `SELECT` query.
///
/// It is generic over a [`QueryType`] which specifies how and how many rows to query.
///
/// **Parameter**:
/// - `executor`: [`Database`] or [`Transaction`] to execute the query on.
/// - `model`: Model to query.
/// - `columns`: Columns to retrieve values from.
/// - `joins`: Join tables expressions.
/// - `conditions`: Optional conditions to apply.
/// - `order_by_clause`: Columns to order the rows by.
/// - `limit`: Optional limit / offset to apply to the query.
///   Depending on the query type, this is either [`LimitClause`](rorm_sql::limit_clause::LimitClause)
///   (for [`FetchAll`](crate::executor::FetchAll) and [`FetchStream`](crate::executor::FetchStream))
///   or a simple [`u64`]
///   (for [`FetchOne`](crate::executor::FetchOne) and [`FetchOptional`](crate::executor::FetchOptional)).
#[allow(clippy::too_many_arguments)] // TODO: refactor this API, clippy is right
pub fn query<'exe, 'data, Q: QueryType<'exe>>(
    executor: impl Executor<'exe>,
    model: &str,
    columns: &[ColumnSelector<'data>],
    joins: &[JoinTable<'data, 'data>],
    conditions: Option<&conditional::Condition<'data>>,
    order_by_clause: &[OrderByEntry<'_>],
    limit: Option<Q::LimitOrOffset>,
    distinct: bool,
    #[cfg(feature = "postgres-only")] locking_clause: Option<LockingClause>,
) -> Q {
    let columns: Vec<_> = columns
        .iter()
        .map(|c| {
            executor.dialect().select_column(
                c.table_name,
                c.column_name,
                c.select_alias,
                c.aggregation,
            )
        })
        .collect();
    let joins: Vec<_> = joins
        .iter()
        .map(|j| {
            executor.dialect().join_table(
                j.join_type,
                j.table_name,
                j.join_alias,
                j.join_condition.clone(),
            )
        })
        .collect();
    let mut q = executor
        .dialect()
        .select(&columns, model, &joins, order_by_clause);

    if let Some(condition) = conditions {
        q = q.where_clause(condition);
    }

    if let Some(limit) = Q::get_limit_clause(limit) {
        q = q.limit_clause(limit);
    }

    if distinct {
        q = q.distinct();
    }

    #[cfg(feature = "postgres-only")]
    if let Some(x) = locking_clause {
        q = q.locking_clause(x);
    }

    let (query_string, bind_params) = q.build();

    executor.fetch_generic(query_string, bind_params).into()
}

/// Inserts a single row and returns columns from it.
///
/// **Parameter**:
/// - `executor`: [`Database`] or [`Transaction`] to execute the query on.
/// - `model`: Table to insert to
/// - `columns`: Columns to set `values` for.
/// - `values`: Values to bind to the corresponding columns.
/// - `returning`: Columns to query from the inserted row.
pub async fn insert_returning(
    executor: impl Executor<'_>,
    model: &str,
    columns: &[&str],
    values: &[Value<'_>],
    returning: &[&str],
) -> Result<Row, Error> {
    generic_insert(executor, model, columns, values, Some(returning))
        .one()
        .await
}

/// Inserts a single row.
///
/// **Parameter**:
/// - `executor`: [`Database`] or [`Transaction`] to execute the query on.
/// - `model`: Table to insert to
/// - `columns`: Columns to set `values` for.
/// - `values`: Values to bind to the corresponding columns.
pub async fn insert(
    executor: impl Executor<'_>,
    model: &str,
    columns: &[&str],
    values: &[Value<'_>],
) -> Result<(), Error> {
    generic_insert(executor, model, columns, values, None)
        .nothing()
        .await
}

/// Generic implementation of:
/// - [`Database::insert`]
/// - [`Database::insert_returning`]
pub(crate) fn generic_insert<'exe>(
    executor: impl Executor<'exe>,
    model: &str,
    columns: &[&str],
    values: &[Value<'_>],
    returning: Option<&[&str]>,
) -> FetchGeneric<'exe> {
    let values = &[values];
    let q = executor.dialect().insert(model, columns, values, returning);

    let (query_string, bind_params) = q.build();

    executor.fetch_generic(query_string, bind_params)
}

/// This method is used to bulk insert rows.
///
/// If one insert statement fails, the complete operation will be rolled back.
///
/// **Parameter**:
/// - `executor`: [`Database`] or [`Transaction`] to execute the query on.
/// - `model`: Table to insert to
/// - `columns`: Columns to set `rows` for.
/// - `rows`: List of values to bind to the corresponding columns.
pub async fn insert_bulk(
    executor: impl Executor<'_>,
    model: &str,
    columns: &[&str],
    rows: &[&[Value<'_>]],
) -> Result<(), Error> {
    let mut tr = executor.ensure_transaction().await?;

    for chunk in rows.chunks(25) {
        let mut insert = tr.dialect().insert(model, columns, chunk, None);
        insert = insert.rollback_transaction();
        let (insert_query, insert_params) = insert.build();

        tr.fetch_nothing(insert_query, insert_params).await?;
    }

    tr.commit_if_owned().await.map_err(|x| match x {
        TransactionError::Database(x) => x,
        TransactionError::Hook(_) => {
            unreachable!("Potentially create transaction does not use hooks")
        }
    })?;

    Ok(())
}

/// This method is used to bulk insert rows.
///
/// If one insert statement fails, the complete operation will be rolled back.
///
/// **Parameter**:
/// - `executor`: [`Database`] or [`Transaction`] to execute the query on.
/// - `model`: Table to insert to
/// - `columns`: Columns to set `rows` for.
/// - `rows`: List of values to bind to the corresponding columns.
pub async fn insert_bulk_returning(
    executor: impl Executor<'_>,
    model: &str,
    columns: &[&str],
    rows: &[&[Value<'_>]],
    returning: &[&str],
) -> Result<Vec<Row>, Error> {
    let mut tr = executor.ensure_transaction().await?;

    let mut inserted = Vec::with_capacity(rows.len());
    for chunk in rows.chunks(25) {
        let mut insert = tr.dialect().insert(model, columns, chunk, Some(returning));
        insert = insert.rollback_transaction();
        let (insert_query, insert_params) = insert.build();

        inserted.extend(tr.fetch_all(insert_query, insert_params).await?);
    }

    tr.commit_if_owned().await.map_err(|x| match x {
        TransactionError::Database(x) => x,
        TransactionError::Hook(_) => {
            unreachable!("Potentially create transaction does not use hooks")
        }
    })?;

    Ok(inserted)
}

/// This method is used to delete rows from a table.
///
/// **Parameter**:
/// - `executor`: [`Database`] or [`Transaction`] to execute the query on.
/// - `model`: Name of the model to delete rows from
/// - `joins`: Optional tables to join, which `condition` may reference.
/// - `condition`: Optional condition to apply.
///
/// **Returns** the rows affected of the delete statement. Note that this also includes
/// relations, etc.
pub async fn delete<'post_build>(
    executor: impl Executor<'_>,
    model: &str,
    joins: Option<Joins<'_>>,
    condition: Option<&conditional::Condition<'post_build>>,
) -> Result<u64, Error> {
    let join_tables = dialect_join_tables(executor.dialect(), joins);

    let mut q = executor.dialect().delete(model);
    if let Some(joins) = joins {
        q = q.join_tables(joins.primary_key, &join_tables);
    }
    if let Some(condition) = condition {
        q = q.where_clause(condition);
    }

    let (query_string, bind_params) = q.build();

    executor
        .fetch_affected_rows(query_string, bind_params)
        .await
}

/// This method is used to update rows in a table.
///
/// **Parameter**:
/// - `executor`: [`Database`] or [`Transaction`] to execute the query on.
/// - `model`: Name of the model to update rows from
/// - `updates`: A list of updates. An update is a tuple that consists of a list of columns to
///   update as well as the value to set to the columns.
/// - `joins`: Optional tables to join, which `condition` may reference.
///   The updated columns are always the ones of `model`.
/// - `condition`: Optional condition to apply.
///
/// **Returns** the rows affected from the update statement. Note that this also includes
/// relations, etc.
pub async fn update<'post_build>(
    executor: impl Executor<'_>,
    model: &str,
    updates: &[(&str, Value<'post_build>)],
    joins: Option<Joins<'_>>,
    condition: Option<&conditional::Condition<'post_build>>,
) -> Result<u64, Error> {
    let join_tables = dialect_join_tables(executor.dialect(), joins);

    let mut stmt = executor.dialect().update(model);

    for (column, value) in updates {
        stmt = stmt.add_update(column, *value);
    }

    if let Some(joins) = joins {
        stmt = stmt.join_tables(joins.primary_key, &join_tables);
    }

    if let Some(cond) = condition {
        stmt = stmt.where_clause(cond);
    }

    let (query_string, bind_params) = stmt.build()?;

    executor
        .fetch_affected_rows(query_string, bind_params)
        .await
}
