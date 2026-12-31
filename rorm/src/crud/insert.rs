//! Insert builder and macro

use std::marker::PhantomData;

use rorm_db::database;
use rorm_db::error::Error;
use rorm_db::executor::Executor;
use rorm_db::sql::insert::Insert;
use rorm_db::sql::on_conflict::OnConflict;

use crate::crud::decoder::Decoder;
use crate::crud::selector::Selector;
use crate::fields::proxy;
use crate::fields::proxy::FieldProxy;
use crate::fields::utils::column_name::ColumnName;
use crate::internal::patch::IntoPatchCow;
use crate::internal::patch::PatchCow;
use crate::internal::query_context::QueryContext;
use crate::model::Model;
use crate::model::Patch;
use crate::value::Value;

/// Create an INSERT query.
///
/// # Basic usage
/// ```no_run
/// # use rorm::{Model, Patch, Database, insert};
/// # #[derive(Model)] pub struct User { #[rorm(id)] id: i64, name: String, }
/// # #[derive(Patch)] #[rorm(model = "User")] pub struct NewUser { name: String, }
/// pub async fn create_single_user(db: &Database, user: &NewUser) {
///     insert(db, User)
///         .single(user)
///         .await
///         .unwrap();
/// }
/// pub async fn create_many_users(db: &Database, users: &[NewUser]) {
///     insert(db, User)
///         .bulk(users)
///         .await
///         .unwrap();
/// }
///```
///
/// Like every crud macro `insert!` starts a [builder](InsertBuilder) which is consumed to execute the query.
///
/// `insert!`'s first argument is a reference to the [`Database`](crate::Database).
/// Its second is the [`Patch`] type you want to insert instances of.
///
/// Since your [`Model`] type will probably contain a primary key which is set by the database,
/// you'll rarely insert your actual model instances.
///
/// To specify the patch instances use the method [`single`](InsertBuilder::single) or
/// [`bulk`](InsertBuilder::bulk), which will consume the builder and execute the query.
///
/// # Return value
/// ```no_run
/// # use rorm::{Model, Patch, Database, insert, Error};
/// # #[derive(Model)] pub struct User { #[rorm(id)] id: i64, name: String, }
/// # #[derive(Patch)] #[rorm(model = "User")] pub struct NewUser { name: String, }
/// # pub type UserPatch = NewUser;
/// pub async fn show_various_returns(db: &Database, user: &NewUser) -> Result<(), Error> {
///     // Return model instance by default
///     let _: User = insert(db, User)
///         .single(user)
///         .await?;
///
///     // Return any patch instance (including the one used to insert and the model itself)
///     let _: UserPatch = insert(db, User)
///         .return_patch::<UserPatch>() // turbo fish not necessarily required but more readable
///         .single(user)
///         .await?;
///
///     // Return a tuple of fields
///     let _: (i64, String) = insert(db, User)
///         .return_tuple((User.id, User.name))
///         .single(user)
///         .await?;
///
///     // Return the model's primary key
///     let _: i64 = insert(db, User)
///         .return_primary_key()
///         .single(user)
///         .await?;
///
///     // Return nothing
///     let _: () = insert(db, User)
///         .return_nothing()
///         .single(user)
///         .await?;
///
///     Ok(())
/// }
///```
pub fn insert<'ex, E, S>(executor: E, selector: S) -> InsertBuilder<E, S::Model, S>
where
    E: Executor<'ex>,
    S: Selector<Model: Patch<ValueSpaceImpl = S>>,
{
    InsertBuilder {
        executor,
        selector,
        model: PhantomData,
    }
}

/// Builder for insert queries
///
/// To create a builder use [`insert`]
///
/// ## Generics
/// - `E`: [`Executor`]
///
///     The executor to query with.
///
/// - `M`: [`Model`]
///
///     The model into whose table to insert rows.
///
/// - `S`: [`Selector`]
///
///     What to return after the insert.
///
#[must_use]
pub struct InsertBuilder<E, M, S> {
    executor: E,
    selector: S,
    model: PhantomData<M>,
}

impl<'ex, E, M> InsertBuilder<E, M, M::ValueSpaceImpl>
where
    E: Executor<'ex>,
    M: Model,
{
    fn set_return<S>(self, selector: S) -> InsertBuilder<E, M, S>
    where
        S: Selector<Model = M>,
    {
        InsertBuilder {
            executor: self.executor,
            selector,
            model: PhantomData,
        }
    }

    /// Remove the return value from the insert query reducing query time.
    pub fn return_nothing(self) -> InsertReturningNothing<E, M> {
        InsertReturningNothing {
            executor: self.executor,
            model: PhantomData,
        }
    }

    /// Return the tables primary key after performing the insert
    pub fn return_primary_key(self) -> InsertBuilder<E, M, FieldProxy<(M::Primary, M)>> {
        self.set_return(proxy::new())
    }

    /// Set a tuple of fields to be returned after performing the insert
    pub fn return_tuple<Return>(self, tuple: Return) -> InsertBuilder<E, M, Return>
    where
        Return: Selector<Model = M>,
    {
        self.set_return(tuple)
    }

    /// Set a patch to be returned after performing the insert
    pub fn return_patch<Return>(self) -> InsertBuilder<E, M, Return::ValueSpaceImpl>
    where
        Return: Patch<Model = M>,
    {
        self.set_return(Default::default())
    }
}

impl<'ex, E, M, S> InsertBuilder<E, M, S>
where
    E: Executor<'ex>,
    M: Model,
    S: Selector<Model = M>,
{
    // Until rust supports checking constants in type bounds, this ugly check is necessary
    const CHECK: () = {
        if !S::INSERT_COMPATIBLE {
            panic!("An invalid selector was passed to an InsertBuilder! Please check you're insert!(..).return_tuple(..) calls!");
        }
    };

    /// Insert a single patch into the db
    pub async fn single<P: Patch<Model = M>>(self, patch: &P) -> Result<S::Result, Error> {
        // it is intentional to force the compile to evaluate the CHECK expression
        #[allow(clippy::let_unit_value)]
        let _check = Self::CHECK;

        let columns = P::columns();
        let columns = columns
            .iter()
            .map(ColumnName::to_string)
            .collect::<Vec<_>>();
        let values = patch.references();
        let values: Vec<_> = values.iter().map(Value::as_sql).collect();

        let mut ctx = QueryContext::new();
        let decoder = self.selector.select(&mut ctx);
        let returning = ctx
            .get_returning()
            .expect("Should have been checked in set_select");

        let ast = Insert {
            table: M::TABLE.to_string(),
            columns,
            row_values: vec![values],
            on_conflict: OnConflict::ABORT,
            returning: Some(returning),
        };

        let row = self.executor.fetch_one(&ast).await?;
        Ok(decoder.decode(&row)?)
    }

    /// Insert a bulk of patches into the db
    ///
    /// # Argument
    /// This method accepts anything which can be used to iterate
    /// over instances or references of your [`Patch`].
    ///
    /// **Examples**: (where `P` is your patch)
    /// - `Vec<P>`
    /// - `&[P]`
    /// - A [`map`](Iterator::map) iterator yielding `P` or `&P`
    pub async fn bulk<'p, I, P>(self, patches: I) -> Result<Vec<S::Result>, Error>
    where
        I: IntoIterator,
        I::Item: IntoPatchCow<'p, Patch = P>,
        P: Patch<Model = M>,
    {
        // it is intentional to force the compile to evaluate the CHECK expression
        #[allow(clippy::let_unit_value)]
        let _check = Self::CHECK;

        let mut values: Vec<Value<'p>> = Vec::new();
        for patch in patches {
            match patch.into_patch_cow() {
                PatchCow::Borrowed(patch) => patch.push_references(&mut values),
                PatchCow::Owned(patch) => patch.push_values(&mut values),
            }
        }

        let columns = P::columns();
        let columns = columns
            .iter()
            .map(ColumnName::to_string)
            .collect::<Vec<_>>();
        let values: Vec<_> = values.iter().map(Value::as_sql).collect();
        let values_slices: Vec<_> = values.chunks(columns.len()).map(|x| x.to_vec()).collect();

        let mut ctx = QueryContext::new();
        let decoder = self.selector.select(&mut ctx);
        let returning = ctx
            .get_returning()
            .expect("Should have been checked in set_select");

        let rows = database::insert_bulk_returning(
            self.executor,
            M::TABLE,
            columns,
            values_slices,
            returning,
        )
        .await?;
        rows.iter()
            .map(|row| decoder.decode(row).map_err(Into::into))
            .collect()
    }
}

/// Variation of [`InsertBuilder`] which performs an insert without returning anything
#[must_use]
pub struct InsertReturningNothing<E, M> {
    executor: E,
    model: PhantomData<M>,
}
impl<'ex, E, M> InsertReturningNothing<E, M>
where
    E: Executor<'ex>,
    M: Model,
{
    /// See [`InsertBuilder::single`]
    pub async fn single<P: Patch<Model = M>>(self, patch: &P) -> Result<(), Error> {
        let columns = P::columns();
        let columns = columns
            .iter()
            .map(ColumnName::to_string)
            .collect::<Vec<_>>();
        let values = patch.references();
        let values: Vec<_> = values.iter().map(Value::as_sql).collect();

        let ast = Insert {
            table: M::TABLE.to_string(),
            columns,
            row_values: vec![values],
            on_conflict: OnConflict::ABORT,
            returning: None,
        };

        self.executor.fetch_nothing(&ast).await
    }

    /// See [`InsertBuilder::bulk`]
    pub async fn bulk<'p, I, P>(self, patches: I) -> Result<(), Error>
    where
        I: IntoIterator,
        I::Item: IntoPatchCow<'p, Patch = P>,
        P: Patch<Model = M>,
    {
        let mut values: Vec<Value<'p>> = Vec::new();
        for patch in patches {
            match patch.into_patch_cow() {
                PatchCow::Borrowed(patch) => patch.push_references(&mut values),
                PatchCow::Owned(patch) => patch.push_values(&mut values),
            }
        }

        let columns = P::columns();
        let columns = columns
            .iter()
            .map(ColumnName::to_string)
            .collect::<Vec<_>>();
        let values: Vec<_> = values.iter().map(Value::as_sql).collect();
        let values_slices: Vec<_> = values.chunks(columns.len()).map(|x| x.to_vec()).collect();

        database::insert_bulk(self.executor, M::TABLE, columns, values_slices).await
    }
}
