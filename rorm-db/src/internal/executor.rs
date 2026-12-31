use std::future::ready;

use rorm_sql::DBImpl;
use sqlx::AssertSqlSafe;
use sqlx::SqlSafeStr;

use crate::executor::DynamicExecutor;
use crate::executor::Executable;
use crate::executor::Executor;
use crate::executor::FetchGeneric;
use crate::futures_util::BoxFuture;
use crate::internal::any::AnyExecutor;
use crate::internal::any::AnyPool;
use crate::internal::bind_params::bind_param;
use crate::transaction::MaybeOwnedTransaction;
use crate::transaction::Transaction;
use crate::Database;
use crate::Error;

impl<'exe> Executor<'exe> for &'exe mut Transaction {
    fn fetch_generic<'val>(self, query: impl Executable<'val>) -> FetchGeneric<'exe> {
        let (query, values) = query.into_sql_and_params(self.dialect());
        let mut query = self.sqlx.query(AssertSqlSafe(query).into_sql_str());
        for value in values {
            bind_param(&mut query, value);
        }
        FetchGeneric { inner: query }
    }

    fn into_dyn(self) -> DynamicExecutor<'exe> {
        DynamicExecutor::Transaction(self)
    }

    fn dialect(&self) -> DBImpl {
        Transaction::dialect(self)
    }

    fn ensure_transaction(self) -> BoxFuture<'exe, Result<MaybeOwnedTransaction<'exe>, Error>> {
        Box::pin(ready(Ok(MaybeOwnedTransaction::Borrowed(self))))
    }
}

impl<'exe> Executor<'exe> for &'exe Database {
    fn fetch_generic<'val>(self, query: impl Executable<'val>) -> FetchGeneric<'exe> {
        let (query, values) = query.into_sql_and_params(self.dialect());
        let mut query = self.0.query(AssertSqlSafe(query).into_sql_str());
        for value in values {
            bind_param(&mut query, value);
        }
        FetchGeneric { inner: query }
    }

    fn into_dyn(self) -> DynamicExecutor<'exe> {
        DynamicExecutor::Database(self)
    }

    fn dialect(&self) -> DBImpl {
        match self.0 {
            #[cfg(feature = "postgres")]
            AnyPool::Postgres(_) => DBImpl::Postgres,
            #[cfg(feature = "sqlite")]
            AnyPool::Sqlite(_) => DBImpl::SQLite,
        }
    }

    fn ensure_transaction(self) -> BoxFuture<'exe, Result<MaybeOwnedTransaction<'exe>, Error>> {
        Box::pin(async move {
            self.start_transaction()
                .await
                .map(MaybeOwnedTransaction::Owned)
        })
    }
}
