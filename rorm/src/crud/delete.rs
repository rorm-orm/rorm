//! Delete builder and macro

use std::marker::PhantomData;

use rorm_db::error::Error;
use rorm_db::executor::Executor;
use rorm_db::sql::builder::BuildSql;
use rorm_db::sql::builder::SqlBuilder;
use rorm_db::sql::delete::Delete;

use crate::crud::selector::Selector;
use crate::expr::Expr;
use crate::expr::Joins;
use crate::fields::utils::column_name::ColumnName;
use crate::internal::field::SingleColumnField;
use crate::internal::patch::IntoPatchCow;
use crate::internal::patch::PatchCow;
use crate::internal::query_context::QueryContext;
use crate::model::Identifiable;
use crate::model::Model;
use crate::Patch;

/// Create a DELETE query.
///
/// # Usage
/// ```no_run
/// # use rorm::{Model, Patch, Database, delete};
/// # #[derive(Model)] pub struct User { #[rorm(id)] id: i64, age: i32, }
/// # #[derive(Patch)] #[rorm(model = "User")] pub struct UserPatch { id: i64, }
/// pub async fn delete_single_user(db: &Database, user: &UserPatch) {
///     delete(db, User)
///         .single(user)
///         .await
///         .unwrap();
/// }
/// pub async fn delete_many_users(db: &Database, users: &[UserPatch]) {
///     delete(db, User)
///         .bulk(users)
///         .await
///         .unwrap();
/// }
/// pub async fn delete_underage(db: &Database) {
///     let num_deleted: u64 = delete(db, User)
///         .condition(User.age.less_equals(18))
///         .await
///         .unwrap();
/// }
///```
///
/// Like every crud macro `delete!` starts a [builder](DeleteBuilder) which is consumed to execute the query.
///
/// `delete!`'s first argument is a reference to the [`Database`](crate::Database).
/// Its second is the [`Model`] type of whose table you want to delete columns from.
///
/// To specify what rows to delete use the following methods,
/// which will consume the builder and execute the query:
/// - [`single`](DeleteBuilder::single): Delete a single row identified by a patch instance
/// - [`bulk`](DeleteBuilder::bulk): Delete a bulk of rows identified by patch instances
/// - [`condition`](DeleteBuilder::condition): Delete all rows matching a condition
/// - [`all`](DeleteBuilder::all): Unconditionally delete all rows
pub fn delete<'ex, E, S>(executor: E, _: S) -> DeleteBuilder<E, S::Model>
where
    E: Executor<'ex>,
    S: Selector<Model: Patch<ValueSpaceImpl = S>>,
{
    DeleteBuilder {
        executor,

        _phantom: PhantomData,
    }
}

/// Builder for delete queries
///
/// To create a builder use [`delete`]
///
/// ## Generics
/// - `E`: [`Executor`]
///
///     The executor to query with.
///
/// - `M`: [`Model`]
///
///     The model from whose table to delete rows.
///
#[must_use]
pub struct DeleteBuilder<E, M> {
    executor: E,

    _phantom: PhantomData<M>,
}

impl<'ex, E, M> DeleteBuilder<E, M>
where
    E: Executor<'ex>,
    M: Model,
{
    /// Delete a single row identified by a patch instance
    ///
    /// Note: The patch only provides the primary key, its other values will be ignored.
    pub async fn single<P>(self, patch: &P) -> Result<u64, Error>
    where
        P: Patch<Model = M> + Identifiable,
    {
        self.condition(patch.as_condition()).await
    }

    /// Delete a bulk of rows identified by patch instances
    ///
    /// Note: The patches only provide the primary key, their other values will be ignored.
    ///
    /// # Argument
    /// This method accepts anything which can be used to iterate
    /// over instances or references of your [`Patch`].
    ///
    /// **Examples**: (where `P` is your patch)
    /// - `Vec<P>`
    /// - `&[P]`
    /// - A [`map`](Iterator::map) iterator yielding `P` or `&P`
    pub async fn bulk<'p, I, P>(self, patches: I) -> Result<u64, Error>
    where
        I: IntoIterator,
        I::Item: IntoPatchCow<'p, Patch = P>,
        P: Patch<Model = M> + Identifiable,
    {
        let mut owned = Vec::new();
        let mut conditions = Vec::new();
        for patch in patches {
            match patch.into_patch_cow() {
                PatchCow::Borrowed(patch) => conditions.push(patch.as_condition()),
                PatchCow::Owned(patch) => owned.push(patch),
            }
        }
        for patch in &owned {
            conditions.push(patch.as_condition());
        }
        if let Some(condition) = Expr::or(conditions) {
            self.condition(condition).await
        } else {
            Ok(0)
        }
    }

    /// Delete all rows matching a condition
    ///
    /// The condition may use relation paths through `ForeignModel`, `Option<ForeignModel>`
    /// and `BackRef` fields over any number of steps, the same as in [`query`](crate::query).
    /// A path through a `BackRef` means "there exists a related row matching".
    /// The returned number counts the deleted rows, not the joined ones.
    ///
    /// Like in `query`, the related tables are joined INNER.
    /// Therefore, **a row whose foreign key is `NULL` never matches a condition using that path,
    /// even inside `or!`**:
    ///
    /// ```no_run
    /// # use rorm::{Database, delete, or};
    /// # use rorm::prelude::*;
    /// # #[derive(Model)] pub struct User { #[rorm(id)] id: i64, #[rorm(max_length = 255)] name: String, }
    /// # #[derive(Model)] pub struct Post { #[rorm(id)] id: i64, editor: Option<ForeignModel<User>>, }
    /// pub async fn delete_bobs_posts_and_post_5(db: &Database) {
    ///     // Doesn't delete post 5 if it has no editor!
    ///     delete(db, Post)
    ///         .condition(or!(Post.editor.name.equals("bob"), Post.id.equals(5)))
    ///         .await
    ///         .unwrap();
    /// }
    /// ```
    pub async fn condition(self, condition: Expr<'_>) -> Result<u64, Error> {
        delete_impl(
            self.executor,
            M::TABLE,
            M::Primary::EFFECTIVE_NAME,
            Some(condition),
        )
        .await
    }

    /// Delete all rows
    pub async fn all(self) -> Result<u64, Error> {
        delete_impl(self.executor, M::TABLE, M::Primary::EFFECTIVE_NAME, None).await
    }
}
async fn delete_impl<'a>(
    db: impl Executor<'_>,
    model: &str,
    primary_key: ColumnName,
    condition: Option<Expr<'a>>,
) -> Result<u64, Error> {
    let mut ctx = QueryContext::new();
    let condition = condition.map(|x| x.prepare(&mut ctx));
    let joins = ctx.take_joins();

    let ast = Delete {
        table: model.to_string(),
        joins: (!joins.is_empty()).then(|| Joins {
            primary_key: primary_key.to_string(),
            tables: joins,
        }),
        condition,
    };

    let mut builder = SqlBuilder::new(db.dialect());
    ast.push_to(&mut builder);
    let (string, params) = builder.finish();

    db.fetch_affected_rows(string, params).await
}
