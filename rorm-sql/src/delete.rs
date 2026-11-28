use std::fmt::Write;

use crate::conditional::{BuildCondition, Condition};
use crate::join_table::{build_joined_tables_and_where, JoinTableImpl};
use crate::{DBImpl, Value};

/**
Trait representing a delete builder.
*/
pub trait Delete<'until_build, 'post_query> {
    /**
    Adds the a [Condition] to the delete query.

    **Parameter**:
    - `condition`: Condition to apply to the delete operation
     */
    fn where_clause(self, condition: &'until_build Condition<'post_query>) -> Self;

    /**
    Adds tables to join to the delete query.

    The tables' join conditions and the [`where_clause`](Delete::where_clause)
    reference the target table by its plain name, like in [`Select`](crate::select::Select).

    Calling this method with an empty slice is the same as not calling it at all.

    Currently, only joins of type [`JoinType::Join`](crate::join_table::JoinType::Join)
    are supported, any other type panics on [`build`](Delete::build).
    They are rendered as:
    - Postgres: `DELETE FROM "<t>" USING "<j1>" AS <a1>, … WHERE (<jc1> AND … AND (<cond>));`
    - SQLite: `DELETE FROM "<t>" WHERE EXISTS (SELECT 1 FROM "<j1>" AS <a1>, … WHERE (<jc1> AND … AND (<cond>)));`

    **Parameter**:
    - `primary_key`: Name of the target table's primary key column
    - `joins`: Tables to join
    */
    fn join_tables(
        self,
        primary_key: &'until_build str,
        joins: &'until_build [JoinTableImpl<'until_build, 'post_query>],
    ) -> Self;

    /**
    Build the delete operation.

    **Returns**:
    - SQL query string
    - List of [Value] parameters to bind to the query.
    */
    fn build(self) -> (String, Vec<Value<'post_query>>);
}

/**
Representation of the data of a DELETE operation.
*/
#[derive(Debug)]
pub struct DeleteData<'until_build, 'post_query> {
    pub(crate) model: &'until_build str,
    pub(crate) lookup: Vec<Value<'post_query>>,
    pub(crate) where_clause: Option<&'until_build Condition<'post_query>>,
    pub(crate) joins: &'until_build [JoinTableImpl<'until_build, 'post_query>],
}

/**
Implementation of the [Delete] trait for the different implementations

Should only be constructed via [DBImpl::delete].
*/
#[derive(Debug)]
pub enum DeleteImpl<'until_build, 'post_query> {
    /**
    SQLite representation of the DELETE operation.
     */
    #[cfg(feature = "sqlite")]
    SQLite(DeleteData<'until_build, 'post_query>),
    /**
    Postgres representation of the DELETE operation.
     */
    #[cfg(feature = "postgres")]
    Postgres(DeleteData<'until_build, 'post_query>),
}

impl<'until_build, 'post_query> Delete<'until_build, 'post_query>
    for DeleteImpl<'until_build, 'post_query>
{
    fn where_clause(mut self, condition: &'until_build Condition<'post_query>) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            DeleteImpl::SQLite(ref mut data) => data.where_clause = Some(condition),
            #[cfg(feature = "postgres")]
            DeleteImpl::Postgres(ref mut data) => data.where_clause = Some(condition),
        };
        self
    }

    fn join_tables(
        mut self,
        // Only the self-join form (for non-INNER joins) will need the primary key.
        _primary_key: &'until_build str,
        joins: &'until_build [JoinTableImpl<'until_build, 'post_query>],
    ) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            DeleteImpl::SQLite(ref mut data) => data.joins = joins,
            #[cfg(feature = "postgres")]
            DeleteImpl::Postgres(ref mut data) => data.joins = joins,
        };
        self
    }

    fn build(self) -> (String, Vec<Value<'post_query>>) {
        match self {
            #[cfg(feature = "sqlite")]
            DeleteImpl::SQLite(mut d) => {
                let mut s = format!("DELETE FROM \"{}\" ", d.model);

                // SQLite has no `DELETE … USING`
                if !d.joins.is_empty() {
                    write!(s, "WHERE EXISTS (SELECT 1 FROM ").unwrap();
                    build_joined_tables_and_where(
                        &mut s,
                        DBImpl::SQLite,
                        d.joins,
                        d.where_clause,
                        &mut d.lookup,
                    );
                    write!(s, ");").unwrap();
                    return (s, d.lookup);
                }

                if let Some(where_clause) = d.where_clause {
                    write!(
                        s,
                        "WHERE {} ",
                        where_clause.build(DBImpl::SQLite, &mut d.lookup)
                    )
                    .unwrap();
                }

                write!(s, ";").unwrap();
                (s, d.lookup)
            }
            #[cfg(feature = "postgres")]
            DeleteImpl::Postgres(mut d) => {
                let mut s = format!("DELETE FROM \"{}\" ", d.model);

                if !d.joins.is_empty() {
                    write!(s, "USING ").unwrap();
                    build_joined_tables_and_where(
                        &mut s,
                        DBImpl::Postgres,
                        d.joins,
                        d.where_clause,
                        &mut d.lookup,
                    );
                    write!(s, ";").unwrap();
                    return (s, d.lookup);
                }

                if let Some(where_clause) = d.where_clause {
                    write!(
                        s,
                        "WHERE {} ",
                        where_clause.build(DBImpl::Postgres, &mut d.lookup)
                    )
                    .unwrap();
                }

                write!(s, ";").unwrap();
                (s, d.lookup)
            }
        }
    }
}

#[cfg(test)]
mod test {
    use crate::conditional::{BinaryExpression, BinaryOperator, Condition};
    use crate::delete::Delete;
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

        assert_eq!(
            dialect.delete("post").join_tables("id", &[]).build(),
            dialect.delete("post").build(),
        );
        assert_eq!(
            dialect
                .delete("post")
                .join_tables("id", &[])
                .where_clause(&condition)
                .build(),
            dialect.delete("post").where_clause(&condition).build(),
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
}
