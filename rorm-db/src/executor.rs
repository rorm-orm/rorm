//! This module defines a wrapper for sqlx's Executor

use std::future::Future;
use std::mem;
use std::pin::Pin;
use std::task::Context;
use std::task::Poll;

use futures_core::Stream;
use rorm_sql::delete::Delete;
use rorm_sql::expr::ExprLeaf;
use rorm_sql::insert::Insert;
use rorm_sql::select::Select;
use rorm_sql::update::Update;
use rorm_sql::value::Value;
use rorm_sql::DBImpl;

use crate::futures_util::BoxFuture;
use crate::internal;
use crate::internal::any::AnyFetchMany;
use crate::internal::any::AnyFetchOptional;
use crate::transaction::MaybeOwnedTransaction;
use crate::transaction::Transaction;
use crate::Database;
use crate::Error;
use crate::Row;

/// Some kind of database connection which can execute queries
///
/// This trait is implemented by the database connection itself as well as transactions.
///
/// # Usage
/// - `impl Executable` is a string, a tuple of string and `Vec<Value>` or a borrowed `rorm-sql` type.
/// - Use the most fitting `fetch_*`
/// - [`fetch_generic`](Executor::fetch_generic) if you write a library and want to leave the choice to your caller
/// - `Fetch...` are nameable futures / streams returned by the associated methods
///
/// ## Placeholder
/// Every query is executed as prepared statement.
/// To bind parameter, use ? as placeholder in SQLite
/// and $1, $2, $n in Postgres.
///
/// # dyn compatible
/// This trait is **not** dyn compatible.
/// However, there only exist two implementors,
/// which were combined into the [`DynamicExecutor`] enum.
pub trait Executor<'exe>: Sized {
    /// Executes a raw SQL query **without returning anything**
    fn fetch_nothing<'val>(self, query: impl Executable<'val>) -> FetchNothing<'exe> {
        self.fetch_generic(query).into()
    }

    /// Executes a raw SQL query **and returns the number of rows affected**
    #[doc(alias = "execute")]
    fn fetch_affected_rows<'val>(self, query: impl Executable<'val>) -> FetchAffectedRows<'exe> {
        self.fetch_generic(query).into()
    }

    /// Executes a raw SQL query **and returns at most one row**
    ///
    /// Additional rows produced by the query will be discarded.
    fn fetch_optional<'val>(self, query: impl Executable<'val>) -> FetchOptional<'exe> {
        self.fetch_generic(query).into()
    }

    /// Executes a raw SQL query **and returns exactly one row**
    ///
    /// Additional rows produced by the query will be discarded.
    fn fetch_one<'val>(self, query: impl Executable<'val>) -> FetchOne<'exe> {
        self.fetch_generic(query).into()
    }

    /// Executes a raw SQL query **and returns all rows in a vec**
    fn fetch_all<'val>(self, query: impl Executable<'val>) -> FetchAll<'exe> {
        self.fetch_generic(query).into()
    }

    /// Executes a raw SQL query **and returns all rows in a stream**
    fn fetch_stream<'val>(self, query: impl Executable<'val>) -> FetchStream<'exe> {
        self.fetch_generic(query).into()
    }

    /// Executes a raw SQL query **and returns TODO**
    fn fetch_raw<'val>(self, query: impl Executable<'val>) -> FetchRaw<'exe> {
        self.fetch_generic(query).into()
    }

    /// Prepares to execute a raw SQL query without specifying what the query should return
    ///
    /// This allows code to build the query
    /// and let the caller decide what should be returned (and how):
    ///
    /// ```rust,no_run
    /// # use rorm_db::executor::{Executor, FetchGeneric};
    /// #
    /// fn complex_query<'exe>(db: impl Executor<'exe>) -> FetchGeneric<'exe> {
    ///     let query: String = todo!("Construct a very complex query");
    ///     db.fetch_generic(query)
    /// }
    ///
    /// async fn caller(db: rorm_db::Database) -> Result<(), rorm_db::Error>  {
    ///     // Caller chooses "all rows" as vec or stream
    ///     let rows = complex_query(&db).all().await?;
    ///     let stream = complex_query(&db).stream();
    ///     Ok(())
    /// }
    /// ```
    ///
    /// Alternatively, all `Fetch...` types implement `From<FetchGeneric<'_>>`.
    /// This allows actual generic code:
    ///
    /// ```rust,no_run
    /// # use rorm_db::executor::{Executor, FetchAll, FetchStream, FetchGeneric};
    /// #
    /// fn complex_query<'exe, Q: From<FetchGeneric<'exe>>>(db: impl Executor<'exe>) -> Q {
    ///     let query: String = todo!("Construct a very complex query");
    ///     db.fetch_generic(query).into()
    /// }
    ///
    /// async fn caller(db: rorm_db::Database) -> Result<(), rorm_db::Error>  {
    ///     // Caller chooses "all rows" as vec or stream
    ///     let rows = complex_query::<FetchAll>(&db).await?;
    ///     let stream = complex_query::<FetchStream>(&db);
    ///     Ok(())
    /// }
    /// ```
    fn fetch_generic<'val>(self, query: impl Executable<'val>) -> FetchGeneric<'exe>;

    /// Get the executor's sql dialect.
    fn dialect(&self) -> DBImpl;

    /// Convenience method to convert into a "`dyn Executor`"
    fn into_dyn(self) -> DynamicExecutor<'exe>;

    /// Ensure a piece of code is run inside a transaction using a [`MaybeOwnedTransaction`].
    ///
    /// In generic code an [`Executor`] might and might not be a `&mut Transaction`.
    /// But sometimes you'd want to ensure your code is run inside a transaction
    /// (for example [bulk inserts](crate::database::insert_bulk)).
    ///
    /// This method solves this by producing a type which is either an owned or borrowed Transaction
    /// depending on the [`Executor`] it is called on.
    fn ensure_transaction(self) -> BoxFuture<'exe, Result<MaybeOwnedTransaction<'exe>, Error>>;
}

/// Can be converted into an SQL string for an [`Executor`] to execute
///
/// # Implementors
///
/// ## `rorm-sql`
/// - [`Insert`]
/// - [`Select`]
/// - [`Update`]
/// - [`Delete`]
///
/// ## Raw Sql
/// - `&str`
/// - `(&str, Vec<Value>)`
/// - `String`
/// - `(String, Vec<Value>)`
pub trait Executable<'a> {
    /// Returns an SQL string and bind parameters
    fn into_sql_and_params(self, dialect: DBImpl) -> (String, Vec<Value<'a>>);
}

impl<'a> Executable<'a> for &str {
    fn into_sql_and_params(self, _dialect: DBImpl) -> (String, Vec<Value<'a>>) {
        (self.to_string(), Vec::new())
    }
}
impl<'a> Executable<'a> for (&str, Vec<Value<'a>>) {
    fn into_sql_and_params(self, _dialect: DBImpl) -> (String, Vec<Value<'a>>) {
        (self.0.to_string(), self.1)
    }
}
impl<'a> Executable<'a> for String {
    fn into_sql_and_params(self, _dialect: DBImpl) -> (String, Vec<Value<'a>>) {
        (self, Vec::new())
    }
}
impl<'a> Executable<'a> for (String, Vec<Value<'a>>) {
    fn into_sql_and_params(self, _dialect: DBImpl) -> (String, Vec<Value<'a>>) {
        self
    }
}
impl<'a> Executable<'a> for &'a Insert<'a> {
    fn into_sql_and_params(self, dialect: DBImpl) -> (String, Vec<Value<'a>>) {
        self.build(dialect)
    }
}
impl<'a, Leaf: ExprLeaf> Executable<'a> for &'a Select<Leaf> {
    fn into_sql_and_params(self, dialect: DBImpl) -> (String, Vec<Value<'a>>) {
        self.build(dialect)
    }
}
impl<'a, Leaf: ExprLeaf> Executable<'a> for &'a Update<'a, Leaf> {
    fn into_sql_and_params(self, dialect: DBImpl) -> (String, Vec<Value<'a>>) {
        self.build(dialect)
    }
}
impl<'a, Leaf: ExprLeaf> Executable<'a> for &'a Delete<Leaf> {
    fn into_sql_and_params(self, dialect: DBImpl) -> (String, Vec<Value<'a>>) {
        self.build(dialect)
    }
}

/// A query which doesn't know yet what it should return.
///
/// Choose by calling a method or through an `Into` implementation.
///
/// Returned by [`Executor::fetch_generic`].
#[must_use = "Choose what the query should return"]
pub struct FetchGeneric<'exe> {
    pub(crate) inner: internal::any::AnyQuery<'exe>,
}

impl<'exe> FetchGeneric<'exe> {
    /// Executes the query **without returning anything**
    ///
    /// See [`Executor::fetch_nothing`]
    pub fn nothing(self) -> FetchNothing<'exe> {
        self.into()
    }

    /// Executes the query **and returns the number of rows affected**
    ///
    /// See [`Executor::fetch_affected_rows`]
    pub fn affected_rows(self) -> FetchAffectedRows<'exe> {
        self.into()
    }

    /// Executes the query **and returns at most one row**
    ///
    /// Additional rows produced by the query will be discarded.
    ///
    /// See [`Executor::fetch_optional`]
    pub fn optional(self) -> FetchOptional<'exe> {
        self.into()
    }

    /// Executes the query **and returns exactly one row**
    ///
    /// Additional rows produced by the query will be discarded.
    ///
    /// See [`Executor::fetch_one`]
    pub fn one(self) -> FetchOne<'exe> {
        self.into()
    }

    /// Executes the query **and returns all rows in a vec**
    ///
    /// See [`Executor::fetch_all`]
    pub fn all(self) -> FetchAll<'exe> {
        self.into()
    }

    /// Executes the query **and returns all rows in a stream**
    ///
    /// See [`Executor::fetch_stream`]
    pub fn stream(self) -> FetchStream<'exe> {
        self.into()
    }

    /// Executes the query **and returns TODO**
    ///
    /// See [`Executor::fetch_raw`]
    pub fn raw(self) -> FetchRaw<'exe> {
        self.into()
    }
}

/// `Future` returned by [`Executor::fetch_nothing`]
#[must_use = "Futures must be polled"]
pub struct FetchNothing<'exe> {
    stream: AnyFetchMany<'exe>,
}
impl<'exe> From<FetchGeneric<'exe>> for FetchNothing<'exe> {
    fn from(value: FetchGeneric<'exe>) -> Self {
        Self {
            stream: value.inner.fetch_many(),
        }
    }
}
impl Unpin for FetchNothing<'_> {}
impl Future for FetchNothing<'_> {
    type Output = Result<(), Error>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        loop {
            match Pin::new(&mut self.stream).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => return Poll::Ready(Ok(())),
                Poll::Ready(Some(Err(x))) => return Poll::Ready(Err(x.into())),
                Poll::Ready(Some(Ok(_))) => continue,
            }
        }
    }
}

/// `Future` returned by [`Executor::fetch_affected_rows`]
#[must_use = "Futures must be polled"]
pub struct FetchAffectedRows<'exe> {
    count: u64,
    stream: AnyFetchMany<'exe>,
}
impl<'exe> From<FetchGeneric<'exe>> for FetchAffectedRows<'exe> {
    fn from(value: FetchGeneric<'exe>) -> Self {
        Self {
            count: 0,
            stream: value.inner.fetch_many(),
        }
    }
}
impl Unpin for FetchAffectedRows<'_> {}
impl Future for FetchAffectedRows<'_> {
    type Output = Result<u64, Error>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        loop {
            match Pin::new(&mut self.stream).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => return Poll::Ready(Ok(self.count)),
                Poll::Ready(Some(Err(x))) => return Poll::Ready(Err(x.into())),
                Poll::Ready(Some(Ok(sqlx::Either::Left(result)))) => {
                    self.count = self.count.saturating_add(result.rows_affected());
                    continue;
                }
                Poll::Ready(Some(Ok(sqlx::Either::Right(_)))) => continue,
            }
        }
    }
}

/// `Future` returned by [`Executor::fetch_optional`]
#[must_use = "Futures must be polled"]
pub struct FetchOptional<'exe> {
    future: AnyFetchOptional<'exe>,
}
impl<'exe> From<FetchGeneric<'exe>> for FetchOptional<'exe> {
    fn from(value: FetchGeneric<'exe>) -> Self {
        Self {
            future: value.inner.fetch_optional(),
        }
    }
}
impl Unpin for FetchOptional<'_> {}
impl Future for FetchOptional<'_> {
    type Output = Result<Option<Row>, Error>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match Pin::new(&mut self.future).poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(x)) => Poll::Ready(Err(x.into())),
            Poll::Ready(Ok(None)) => Poll::Ready(Ok(None)),
            Poll::Ready(Ok(Some(x))) => Poll::Ready(Ok(Some(Row(x)))),
        }
    }
}

/// `Future` returned by [`Executor::fetch_one`]
#[must_use = "Futures must be polled"]
pub struct FetchOne<'exe> {
    future: AnyFetchOptional<'exe>,
}
impl<'exe> From<FetchGeneric<'exe>> for FetchOne<'exe> {
    fn from(value: FetchGeneric<'exe>) -> Self {
        Self {
            future: value.inner.fetch_optional(),
        }
    }
}
impl Unpin for FetchOne<'_> {}
impl Future for FetchOne<'_> {
    type Output = Result<Row, Error>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match Pin::new(&mut self.future).poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(x)) => Poll::Ready(Err(x.into())),
            Poll::Ready(Ok(None)) => Poll::Ready(Err(sqlx::Error::RowNotFound.into())),
            Poll::Ready(Ok(Some(x))) => Poll::Ready(Ok(Row(x))),
        }
    }
}

/// `Future` returned by [`Executor::fetch_all`]
#[must_use = "Futures must be polled"]
pub struct FetchAll<'exe> {
    vec: Vec<Row>,
    stream: AnyFetchMany<'exe>,
}
impl<'exe> From<FetchGeneric<'exe>> for FetchAll<'exe> {
    fn from(value: FetchGeneric<'exe>) -> Self {
        Self {
            vec: Vec::new(),
            stream: value.inner.fetch_many(),
        }
    }
}
impl Unpin for FetchAll<'_> {}
impl Future for FetchAll<'_> {
    type Output = Result<Vec<Row>, Error>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        loop {
            match Pin::new(&mut self.stream).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => return Poll::Ready(Ok(mem::take(&mut self.vec))),
                Poll::Ready(Some(Err(x))) => return Poll::Ready(Err(x.into())),
                Poll::Ready(Some(Ok(sqlx::Either::Left(_)))) => continue,
                Poll::Ready(Some(Ok(sqlx::Either::Right(row)))) => {
                    self.vec.push(Row(row));
                    continue;
                }
            }
        }
    }
}

/// `Stream` returned by [`Executor::fetch_stream`]
#[must_use = "Streams must be polled"]
pub struct FetchStream<'exe> {
    stream: AnyFetchMany<'exe>,
}
impl<'exe> From<FetchGeneric<'exe>> for FetchStream<'exe> {
    fn from(value: FetchGeneric<'exe>) -> Self {
        Self {
            stream: value.inner.fetch_many(),
        }
    }
}
impl Unpin for FetchStream<'_> {}
impl Stream for FetchStream<'_> {
    type Item = Result<Row, Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            match Pin::new(&mut self.stream).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => return Poll::Ready(None),
                Poll::Ready(Some(Err(x))) => return Poll::Ready(Some(Err(x.into()))),
                Poll::Ready(Some(Ok(sqlx::Either::Right(row)))) => {
                    return Poll::Ready(Some(Ok(Row(row))))
                }
                Poll::Ready(Some(Ok(sqlx::Either::Left(_)))) => continue,
            }
        }
    }
}

/// `Stream` returned by [`Executor::fetch_raw`]
#[must_use = "Streams must be polled"]
pub struct FetchRaw<'exe> {
    stream: AnyFetchMany<'exe>,
}
impl<'exe> From<FetchGeneric<'exe>> for FetchRaw<'exe> {
    fn from(value: FetchGeneric<'exe>) -> Self {
        Self {
            stream: value.inner.fetch_many(),
        }
    }
}
impl Unpin for FetchRaw<'_> {}
impl Stream for FetchRaw<'_> {
    type Item = Result<std::convert::Infallible, Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            match Pin::new(&mut self.stream).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => return Poll::Ready(None),
                Poll::Ready(Some(Err(x))) => return Poll::Ready(Some(Err(x.into()))),
                Poll::Ready(Some(Ok(_))) => todo!(),
            }
        }
    }
}

/// Choose whether to use transactions or not at runtime
///
/// Like a `Box<dyn Executor<'executor>>`
pub enum DynamicExecutor<'exe> {
    /// Use a default database connection
    Database(&'exe Database),
    /// Use a transaction
    Transaction(&'exe mut Transaction),
}

impl<'exe> Executor<'exe> for DynamicExecutor<'exe> {
    fn fetch_generic<'val>(self, query: impl Executable<'val>) -> FetchGeneric<'exe> {
        match self {
            DynamicExecutor::Database(db) => db.fetch_generic(query),
            DynamicExecutor::Transaction(tr) => tr.fetch_generic(query),
        }
    }

    fn dialect(&self) -> DBImpl {
        match self {
            DynamicExecutor::Database(db) => db.dialect(),
            DynamicExecutor::Transaction(tr) => tr.dialect(),
        }
    }

    fn into_dyn(self) -> DynamicExecutor<'exe> {
        self
    }

    fn ensure_transaction(self) -> BoxFuture<'exe, Result<MaybeOwnedTransaction<'exe>, Error>> {
        match self {
            DynamicExecutor::Database(db) => db.ensure_transaction(),
            DynamicExecutor::Transaction(tr) => Box::pin(tr.ensure_transaction()),
        }
    }
}
