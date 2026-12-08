use std::fmt::Write;

use crate::conditional::BuildCondition;
use crate::conditional::Condition;
use crate::join_table::JoinTableImpl;
use crate::join_table::JoinedTarget;
use crate::join_table::Joins;
use crate::DBImpl;
use crate::Value;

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

    If every join is a [`JoinType::Join`](crate::join_table::JoinType::Join) (INNER),
    the joins are rendered in the "comma form":
    - Postgres: `DELETE FROM "<t>" USING "<j1>" AS <a1>, … WHERE (<jc1> AND … AND (<cond>));`
    - SQLite: `DELETE FROM "<t>" WHERE EXISTS (SELECT 1 FROM "<j1>" AS <a1>, … WHERE (<jc1> AND … AND (<cond>)));`

    Otherwise, they are rendered in the "self-join form":
    The target table gets an alias, a copy of it under its plain name is joined
    like in [`Select`](crate::select::Select) and correlated to the target by `primary_key`:
    - Postgres: `DELETE FROM "<t>" AS "<alias>" USING "<t>" <type1> "<j1>" AS <a1> ON <jc1> … WHERE "<alias>"."<pk>" = "<t>"."<pk>" AND (<cond>);`
    - SQLite: `DELETE FROM "<t>" AS "<alias>" WHERE EXISTS (SELECT 1 FROM "<t>" <type1> "<j1>" AS <a1> ON <jc1> … WHERE "<alias>"."<pk>" = "<t>"."<pk>" AND (<cond>));`

    The `primary_key` is only rendered in the self-join form.
    Because of the correlation, rows whose copy of the target is `NULL` are dropped.
    So relative to the target, a `RIGHT JOIN` behaves like an INNER `JOIN`
    and a `FULL JOIN` like a `LEFT JOIN`.

    The target's alias is the first of `__target`, `__target_1`, `__target_2`, …
    which collides neither with a join alias nor with the target table's name, ignoring ASCII case.

    Bind parameters are numbered and ordered as they appear in the text:
    first the join conditions, then the `where_clause`.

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
    /// `None` if `join_tables` wasn't called or was called with an empty slice
    pub(crate) joins: Option<Joins<'until_build, 'post_query>>,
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
        primary_key: &'until_build str,
        joins: &'until_build [JoinTableImpl<'until_build, 'post_query>],
    ) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            DeleteImpl::SQLite(ref mut data) => data.joins = Joins::new(primary_key, joins),
            #[cfg(feature = "postgres")]
            DeleteImpl::Postgres(ref mut data) => data.joins = Joins::new(primary_key, joins),
        };
        self
    }

    fn build(self) -> (String, Vec<Value<'post_query>>) {
        match self {
            #[cfg(feature = "sqlite")]
            DeleteImpl::SQLite(mut d) => {
                let target = JoinedTarget::new(d.model, d.joins);
                let mut s = String::from("DELETE FROM ");
                target.write_target(&mut s);

                // SQLite has no `DELETE … USING`
                if target.has_joins() {
                    write!(s, " WHERE EXISTS (SELECT 1 FROM ").unwrap();
                    target.write_tables_and_where(
                        &mut s,
                        DBImpl::SQLite,
                        d.where_clause,
                        &mut d.lookup,
                    );
                    write!(s, ");").unwrap();
                    return (s, d.lookup);
                }

                write!(s, " ").unwrap();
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
                let target = JoinedTarget::new(d.model, d.joins);
                let mut s = String::from("DELETE FROM ");
                target.write_target(&mut s);

                if target.has_joins() {
                    write!(s, " USING ").unwrap();
                    target.write_tables_and_where(
                        &mut s,
                        DBImpl::Postgres,
                        d.where_clause,
                        &mut d.lookup,
                    );
                    write!(s, ";").unwrap();
                    return (s, d.lookup);
                }

                write!(s, " ").unwrap();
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
    use crate::conditional::Condition;
    use crate::delete::Delete;
    use crate::join_table::JoinTableData;
    use crate::test_util::column;
    use crate::test_util::cross_join;
    use crate::test_util::equals;
    use crate::test_util::inner_and_left_joins;
    use crate::test_util::join_tables;
    use crate::test_util::left_join_editor;
    use crate::test_util::left_join_editor_as;
    use crate::test_util::right_and_full_joins;
    use crate::test_util::value;
    use crate::test_util::values_in_join_conditions;
    use crate::value::Value;
    use crate::DBImpl;

    fn empty_joins_are_no_joins(dialect: DBImpl) {
        let condition = equals(column("post", "id"), value(Value::I64(1)));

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

    /// Builds `DELETE FROM <table>` joining `joins` with primary key `id`
    fn delete<'a, 'post_query>(
        dialect: DBImpl,
        table_name: &'a str,
        joins: &'a [JoinTableData<'a, 'post_query>],
        where_clause: Option<&'a Condition<'post_query>>,
    ) -> (String, Vec<Value<'post_query>>) {
        let joins = join_tables(dialect, joins);
        let mut delete = dialect.delete(table_name).join_tables("id", &joins);
        if let Some(where_clause) = where_clause {
            delete = delete.where_clause(where_clause);
        }
        delete.build()
    }

    #[test]
    fn self_join_form_with_left_join() {
        let (joins, condition) = left_join_editor();

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "post", &joins, Some(&condition)),
            (
                r#"DELETE FROM "post" AS "__target" USING "post" LEFT JOIN "user" AS a ON ("a".id = "post".editor) WHERE "__target"."id" = "post"."id" AND ((("a".name = $1) OR ("post".id = $2)));"#
                    .to_string(),
                vec![Value::String("bob"), Value::I64(3)],
            ),
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "post", &joins, Some(&condition)),
            (
                r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" LEFT JOIN "user" AS a ON ("a".id = "post".editor) WHERE "__target"."id" = "post"."id" AND ((("a".name = ?) OR ("post".id = ?))));"#
                    .to_string(),
                vec![Value::String("bob"), Value::I64(3)],
            ),
        );
    }

    #[test]
    fn self_join_form_with_right_and_full_joins() {
        let joins = right_and_full_joins();

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "post", &joins, None),
            (
                r#"DELETE FROM "post" AS "__target" USING "post" RIGHT JOIN "thread" AS a ON ("a".id = "post".thread) FULL JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id";"#
                    .to_string(),
                vec![],
            ),
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "post", &joins, None),
            (
                r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" RIGHT JOIN "thread" AS a ON ("a".id = "post".thread) FULL JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id");"#
                    .to_string(),
                vec![],
            ),
        );
    }

    /// A single join other than INNER is enough for the self-join form
    #[test]
    fn self_join_form_with_inner_and_left_joins() {
        let joins = inner_and_left_joins();

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "post", &joins, None).0,
            r#"DELETE FROM "post" AS "__target" USING "post" JOIN "thread" AS a ON ("a".id = "post".thread) LEFT JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "post", &joins, None).0,
            r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" JOIN "thread" AS a ON ("a".id = "post".thread) LEFT JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id");"#,
        );
    }

    /// Rendered like in `Select`, even though Postgres rejects `CROSS JOIN … ON`
    #[test]
    fn self_join_form_with_cross_join() {
        let joins = cross_join();

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "post", &joins, None).0,
            r#"DELETE FROM "post" AS "__target" USING "post" CROSS JOIN "thread" AS a ON ("a".id = "post".thread) WHERE "__target"."id" = "post"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "post", &joins, None).0,
            r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" CROSS JOIN "thread" AS a ON ("a".id = "post".thread) WHERE "__target"."id" = "post"."id");"#,
        );
    }

    #[test]
    fn self_join_form_binds_in_text_order() {
        let (joins, condition) = values_in_join_conditions();
        let values = vec![Value::String("bob"), Value::String("rust"), Value::I64(3)];

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "post", &joins, Some(&condition)),
            (
                r#"DELETE FROM "post" AS "__target" USING "post" LEFT JOIN "user" AS a ON (("a".id = "post".editor) AND ("a".name = $1)) JOIN "thread" AS b ON (("b".id = "post".thread) AND ("b".name = $2)) WHERE "__target"."id" = "post"."id" AND (("post".id = $3));"#
                    .to_string(),
                values.clone(),
            ),
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "post", &joins, Some(&condition)),
            (
                r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" LEFT JOIN "user" AS a ON (("a".id = "post".editor) AND ("a".name = ?)) JOIN "thread" AS b ON (("b".id = "post".thread) AND ("b".name = ?)) WHERE "__target"."id" = "post"."id" AND (("post".id = ?)));"#
                    .to_string(),
                values.clone(),
            ),
        );
    }

    #[test]
    fn target_alias_avoids_join_alias() {
        let joins = [left_join_editor_as("post", "__target")];

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "post", &joins, None).0,
            r#"DELETE FROM "post" AS "__target_1" USING "post" LEFT JOIN "user" AS __target ON ("__target".id = "post".editor) WHERE "__target_1"."id" = "post"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "post", &joins, None).0,
            r#"DELETE FROM "post" AS "__target_1" WHERE EXISTS (SELECT 1 FROM "post" LEFT JOIN "user" AS __target ON ("__target".id = "post".editor) WHERE "__target_1"."id" = "post"."id");"#,
        );
    }

    #[test]
    fn target_alias_avoids_table_name() {
        let joins = [left_join_editor_as("__target", "a")];

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "__target", &joins, None).0,
            r#"DELETE FROM "__target" AS "__target_1" USING "__target" LEFT JOIN "user" AS a ON ("a".id = "__target".editor) WHERE "__target_1"."id" = "__target"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "__target", &joins, None).0,
            r#"DELETE FROM "__target" AS "__target_1" WHERE EXISTS (SELECT 1 FROM "__target" LEFT JOIN "user" AS a ON ("a".id = "__target".editor) WHERE "__target_1"."id" = "__target"."id");"#,
        );
    }

    /// Prepared-statement caches rely on the same input producing the same statement
    #[test]
    fn self_join_form_is_deterministic() {
        let joins = [left_join_editor_as("post", "__target")];
        let (_, condition) = left_join_editor();

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "post", &joins, Some(&condition)),
            delete(DBImpl::Postgres, "post", &joins, Some(&condition)),
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "post", &joins, Some(&condition)),
            delete(DBImpl::SQLite, "post", &joins, Some(&condition)),
        );
    }

    /// Unquoted aliases are folded to lowercase by Postgres
    #[test]
    fn target_alias_ignores_ascii_case() {
        let joins = [left_join_editor_as("__Target_1", "__TARGET")];

        #[cfg(feature = "postgres")]
        assert_eq!(
            delete(DBImpl::Postgres, "__Target_1", &joins, None).0,
            r#"DELETE FROM "__Target_1" AS "__target_2" USING "__Target_1" LEFT JOIN "user" AS __TARGET ON ("__TARGET".id = "__Target_1".editor) WHERE "__target_2"."id" = "__Target_1"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            delete(DBImpl::SQLite, "__Target_1", &joins, None).0,
            r#"DELETE FROM "__Target_1" AS "__target_2" WHERE EXISTS (SELECT 1 FROM "__Target_1" LEFT JOIN "user" AS __TARGET ON ("__TARGET".id = "__Target_1".editor) WHERE "__target_2"."id" = "__Target_1"."id");"#,
        );
    }
}
