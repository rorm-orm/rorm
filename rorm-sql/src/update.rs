use std::fmt::Write;

use crate::conditional::{BuildCondition, Condition};
#[cfg(feature = "postgres")]
use crate::db_specific::postgres;
#[cfg(feature = "sqlite")]
use crate::db_specific::sqlite;
use crate::error::Error;
use crate::join_table::{build_joined_tables_and_where, JoinTableImpl};
use crate::value::NullType;
use crate::{DBImpl, OnConflict, Value};

/**
Trait representing a update builder.
*/
pub trait Update<'until_build, 'post_build> {
    /**
    Turns on ROLLBACK mode.

    Only useful in case of an active transaction.

    If the insert fails, the complete transaction will be rolled back.
    The default case is to just stop the transaction, but not rollback any
    prior successful executed queries.
     */
    fn rollback_transaction(self) -> Self;

    /**
    Adds a [Condition] to the update query.
     */
    fn where_clause(self, condition: &'until_build Condition<'post_build>) -> Self;

    /**
    Add an update

    **Parameter**:
    - `column_name`: The column name to set the value to.
    - `column_value`: The value to set the column to.
     */
    fn add_update(self, column_name: &'until_build str, column_value: Value<'post_build>) -> Self;

    /**
    Adds tables to join to the update query.

    The tables' join conditions and the [`where_clause`](Update::where_clause)
    reference the target table by its plain name, like in [`Select`](crate::select::Select).
    The updated columns are always the target table's.

    Calling this method with an empty slice is the same as not calling it at all.

    Currently, only joins of type [`JoinType::Join`](crate::join_table::JoinType::Join)
    are supported, any other type panics on [`build`](Update::build).
    They are rendered as:
    - Postgres: `UPDATE "<t>" SET … FROM "<j1>" AS <a1>, … WHERE (<jc1> AND … AND (<cond>));`
    - SQLite: `UPDATE OR ABORT "<t>" SET … FROM "<j1>" AS <a1>, … WHERE (<jc1> AND … AND (<cond>));`

    Bind parameters are numbered and ordered as they appear in the text:
    first the updated values, then the join conditions, then the `where_clause`.

    **Parameter**:
    - `primary_key`: Name of the target table's primary key column
    - `joins`: Tables to join
    */
    fn join_tables(
        self,
        primary_key: &'until_build str,
        joins: &'until_build [JoinTableImpl<'until_build, 'post_build>],
    ) -> Self;

    /**
    Builds the given statement.

    The query_string as well a list of values to bind are returned.

    This function returns an error, if no update statements are given previously.
     */
    fn build(self) -> Result<(String, Vec<Value<'post_build>>), Error>;
}

/**
Implementation of SQLs UPDATE statement.
 */
#[derive(Debug)]
pub struct UpdateData<'until_build, 'post_build> {
    pub(crate) model: &'until_build str,
    pub(crate) on_conflict: OnConflict,
    pub(crate) updates: Vec<(&'until_build str, Value<'post_build>)>,
    pub(crate) where_clause: Option<&'until_build Condition<'post_build>>,
    pub(crate) joins: &'until_build [JoinTableImpl<'until_build, 'post_build>],
    pub(crate) lookup: Vec<Value<'post_build>>,
}

/**
Implementation of the [Update] trait for the different implementations.

Should only be constructed via [DBImpl::update].
 */
#[derive(Debug)]
pub enum UpdateImpl<'until_build, 'post_build> {
    /**
    SQLite representation of the UPDATE operation.
     */
    #[cfg(feature = "sqlite")]
    SQLite(UpdateData<'until_build, 'post_build>),
    /**
    Postgres representation of the UPDATE operation.
     */
    #[cfg(feature = "postgres")]
    Postgres(UpdateData<'until_build, 'post_build>),
}

impl<'until_build, 'post_build> Update<'until_build, 'post_build>
    for UpdateImpl<'until_build, 'post_build>
{
    fn rollback_transaction(mut self) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            UpdateImpl::SQLite(ref mut d) => d.on_conflict = OnConflict::ROLLBACK,
            #[cfg(feature = "postgres")]
            UpdateImpl::Postgres(ref mut d) => d.on_conflict = OnConflict::ROLLBACK,
        };
        self
    }

    fn where_clause(mut self, condition: &'until_build Condition<'post_build>) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            UpdateImpl::SQLite(ref mut d) => d.where_clause = Some(condition),
            #[cfg(feature = "postgres")]
            UpdateImpl::Postgres(ref mut d) => d.where_clause = Some(condition),
        };
        self
    }

    fn add_update(
        mut self,
        column_name: &'until_build str,
        column_value: Value<'post_build>,
    ) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            UpdateImpl::SQLite(ref mut d) => d.updates.push((column_name, column_value)),
            #[cfg(feature = "postgres")]
            UpdateImpl::Postgres(ref mut d) => d.updates.push((column_name, column_value)),
        };
        self
    }

    fn join_tables(
        mut self,
        // Only the self-join form (for non-INNER joins) will need the primary key.
        _primary_key: &'until_build str,
        joins: &'until_build [JoinTableImpl<'until_build, 'post_build>],
    ) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            UpdateImpl::SQLite(ref mut d) => d.joins = joins,
            #[cfg(feature = "postgres")]
            UpdateImpl::Postgres(ref mut d) => d.joins = joins,
        };
        self
    }

    fn build(self) -> Result<(String, Vec<Value<'post_build>>), Error> {
        match self {
            #[cfg(feature = "sqlite")]
            UpdateImpl::SQLite(mut d) => {
                if d.updates.is_empty() {
                    return Err(Error::SQLBuildError(String::from(
                        "There must be at least one update in an UPDATE statement",
                    )));
                }
                let mut s = format!(
                    "UPDATE {}\"{}\" SET ",
                    match d.on_conflict {
                        OnConflict::ABORT => "OR ABORT ",
                        OnConflict::ROLLBACK => "OR ROLLBACK ",
                    },
                    d.model,
                );

                let update_index = d.updates.len() - 1;
                for (idx, (name, value)) in d.updates.into_iter().enumerate() {
                    if let Value::Choice(c) = value {
                        write!(s, "\"{name}\" = {}", sqlite::fmt(c)).unwrap();
                    } else if let Value::Null(NullType::Choice) = value {
                        write!(s, "\"{name}\" = NULL").unwrap();
                    } else {
                        write!(s, "\"{name}\" = ?").unwrap();
                        d.lookup.push(value);
                    }
                    if idx != update_index {
                        write!(s, ", ").unwrap();
                    }
                }

                if !d.joins.is_empty() {
                    write!(s, " FROM ").unwrap();
                    build_joined_tables_and_where(
                        &mut s,
                        DBImpl::SQLite,
                        d.joins,
                        d.where_clause,
                        &mut d.lookup,
                    );
                    write!(s, ";").unwrap();
                    return Ok((s, d.lookup));
                }

                if let Some(condition) = d.where_clause {
                    write!(
                        s,
                        " WHERE {}",
                        condition.build(DBImpl::SQLite, &mut d.lookup)
                    )
                    .unwrap();
                }

                write!(s, ";").unwrap();

                Ok((s, d.lookup))
            }
            #[cfg(feature = "postgres")]
            UpdateImpl::Postgres(mut d) => {
                if d.updates.is_empty() {
                    return Err(Error::SQLBuildError(String::from(
                        "There must be at least one update in an UPDATE statement",
                    )));
                }
                let mut s = format!("UPDATE \"{}\" SET ", d.model);

                let update_index = d.updates.len() - 1;
                for (idx, (name, value)) in d.updates.into_iter().enumerate() {
                    if let Value::Choice(c) = value {
                        write!(s, "\"{name}\" = {}", postgres::fmt(c)).unwrap();
                    } else if let Value::Null(NullType::Choice) = value {
                        write!(s, "\"{name}\" = NULL").unwrap();
                    } else {
                        d.lookup.push(value);
                        write!(s, "\"{name}\" = ${}", d.lookup.len()).unwrap();
                    }
                    if idx != update_index {
                        write!(s, ", ").unwrap();
                    }
                }

                if !d.joins.is_empty() {
                    write!(s, " FROM ").unwrap();
                    build_joined_tables_and_where(
                        &mut s,
                        DBImpl::Postgres,
                        d.joins,
                        d.where_clause,
                        &mut d.lookup,
                    );
                    write!(s, ";").unwrap();
                    return Ok((s, d.lookup));
                }

                if let Some(condition) = d.where_clause {
                    write!(
                        s,
                        " WHERE {}",
                        condition.build(DBImpl::Postgres, &mut d.lookup)
                    )
                    .unwrap();
                }

                write!(s, ";").unwrap();

                Ok((s, d.lookup))
            }
        }
    }
}

#[cfg(test)]
mod test {
    #[cfg(feature = "sqlite")]
    use std::borrow::Cow;

    use crate::conditional::{BinaryExpression, BinaryOperator, Condition};
    #[cfg(feature = "sqlite")]
    use crate::join_table::JoinType;
    use crate::update::Update;
    use crate::value::Value;
    use crate::DBImpl;

    fn empty_joins_are_no_joins(dialect: DBImpl) {
        let condition = Condition::BinaryCondition(BinaryExpression {
            operator: BinaryOperator::Equals,
            values: Box::new([
                Condition::Value(Value::Column {
                    table_name: Some("post"),
                    column_name: "id",
                }),
                Condition::Value(Value::I64(1)),
            ]),
        });
        let update = || {
            dialect
                .update("post")
                .add_update("title", Value::String("new"))
        };

        assert_eq!(
            update().join_tables("id", &[]).build().unwrap(),
            update().build().unwrap(),
        );
        assert_eq!(
            update()
                .join_tables("id", &[])
                .where_clause(&condition)
                .build()
                .unwrap(),
            update().where_clause(&condition).build().unwrap(),
        );
        assert_eq!(
            update()
                .rollback_transaction()
                .join_tables("id", &[])
                .where_clause(&condition)
                .build()
                .unwrap(),
            update()
                .rollback_transaction()
                .where_clause(&condition)
                .build()
                .unwrap(),
        );
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn empty_joins_are_no_joins_sqlite() {
        empty_joins_are_no_joins(DBImpl::SQLite);
    }

    #[cfg(feature = "postgres")]
    #[test]
    fn empty_joins_are_no_joins_postgres() {
        empty_joins_are_no_joins(DBImpl::Postgres);
    }

    /// rorm never rolls back, so this is only reachable through rorm-sql
    #[cfg(feature = "sqlite")]
    #[test]
    fn joins_keep_rollback_sqlite() {
        let column = |table_name, column_name| {
            Condition::Value(Value::Column {
                table_name: Some(table_name),
                column_name,
            })
        };
        let join_condition = Condition::BinaryCondition(BinaryExpression {
            operator: BinaryOperator::Equals,
            values: Box::new([column("a", "id"), column("post", "thread")]),
        });
        let joins = [DBImpl::SQLite.join_table(
            JoinType::Join,
            "thread",
            "a",
            Cow::Borrowed(&join_condition),
        )];

        assert_eq!(
            DBImpl::SQLite
                .update("post")
                .rollback_transaction()
                .add_update("title", Value::String("new"))
                .join_tables("id", &joins)
                .build()
                .unwrap(),
            (
                r#"UPDATE OR ROLLBACK "post" SET "title" = ? FROM "thread" AS a WHERE (("a".id = "post".thread));"#
                    .to_string(),
                vec![Value::String("new")]
            ),
        );
    }
}
