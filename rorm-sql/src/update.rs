use std::fmt::Write;

use crate::conditional::BuildCondition;
use crate::conditional::Condition;
#[cfg(feature = "postgres")]
use crate::db_specific::postgres;
#[cfg(feature = "sqlite")]
use crate::db_specific::sqlite;
use crate::error::Error;
use crate::join_table::JoinTableImpl;
use crate::join_table::JoinedTarget;
use crate::join_table::Joins;
use crate::value::NullType;
use crate::DBImpl;
use crate::OnConflict;
use crate::Value;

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

    If every join is a [`JoinType::Join`](crate::join_table::JoinType::Join) (INNER),
    the joins are rendered in the "comma form":
    - Postgres: `UPDATE "<t>" SET … FROM "<j1>" AS <a1>, … WHERE (<jc1> AND … AND (<cond>));`
    - SQLite: `UPDATE OR ABORT "<t>" SET … FROM "<j1>" AS <a1>, … WHERE (<jc1> AND … AND (<cond>));`

    Otherwise, they are rendered in the "self-join form":
    The target table gets an alias, a copy of it under its plain name is joined
    like in [`Select`](crate::select::Select) and correlated to the target by `primary_key`:
    - Postgres: `UPDATE "<t>" AS "<alias>" SET … FROM "<t>" <type1> "<j1>" AS <a1> ON <jc1> … WHERE "<alias>"."<pk>" = "<t>"."<pk>" AND (<cond>);`
    - SQLite: `UPDATE OR ABORT "<t>" AS "<alias>" SET … FROM "<t>" <type1> "<j1>" AS <a1> ON <jc1> … WHERE "<alias>"."<pk>" = "<t>"."<pk>" AND (<cond>);`

    The `primary_key` is only rendered in the self-join form.
    Because of the correlation, rows whose copy of the target is `NULL` are dropped.
    So relative to the target, a `RIGHT JOIN` behaves like an INNER `JOIN`
    and a `FULL JOIN` like a `LEFT JOIN`.

    The target's alias is the first of `__target`, `__target_1`, `__target_2`, …
    which collides neither with a join alias nor with the target table's name, ignoring ASCII case.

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
    /// `None` if `join_tables` wasn't called or was called with an empty slice
    pub(crate) joins: Option<Joins<'until_build, 'post_build>>,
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
        primary_key: &'until_build str,
        joins: &'until_build [JoinTableImpl<'until_build, 'post_build>],
    ) -> Self {
        match self {
            #[cfg(feature = "sqlite")]
            UpdateImpl::SQLite(ref mut d) => d.joins = Joins::new(primary_key, joins),
            #[cfg(feature = "postgres")]
            UpdateImpl::Postgres(ref mut d) => d.joins = Joins::new(primary_key, joins),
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
                let target = JoinedTarget::new(d.model, d.joins);
                let mut s = format!(
                    "UPDATE {}",
                    match d.on_conflict {
                        OnConflict::ABORT => "OR ABORT ",
                        OnConflict::ROLLBACK => "OR ROLLBACK ",
                    },
                );
                target.write_target(&mut s);
                write!(s, " SET ").unwrap();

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

                if target.has_joins() {
                    write!(s, " FROM ").unwrap();
                    target.write_tables_and_where(
                        &mut s,
                        DBImpl::SQLite,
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
                let target = JoinedTarget::new(d.model, d.joins);
                let mut s = String::from("UPDATE ");
                target.write_target(&mut s);
                write!(s, " SET ").unwrap();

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

                if target.has_joins() {
                    write!(s, " FROM ").unwrap();
                    target.write_tables_and_where(
                        &mut s,
                        DBImpl::Postgres,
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
    use crate::conditional::Condition;
    use crate::join_table::JoinTableData;
    #[cfg(feature = "sqlite")]
    use crate::join_table::JoinType;
    use crate::test_util::column;
    use crate::test_util::cross_join;
    use crate::test_util::equals;
    use crate::test_util::inner_and_left_joins;
    #[cfg(feature = "sqlite")]
    use crate::test_util::join;
    use crate::test_util::join_tables;
    use crate::test_util::left_join_editor;
    use crate::test_util::left_join_editor_as;
    use crate::test_util::right_and_full_joins;
    use crate::test_util::value;
    use crate::test_util::values_in_join_conditions;
    use crate::update::Update;
    use crate::value::Value;
    use crate::DBImpl;

    fn empty_joins_are_no_joins(dialect: DBImpl) {
        let condition = equals(column("post", "id"), value(Value::I64(1)));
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

    /// Builds `UPDATE <table> SET "title" = 'new'` joining `joins` with primary key `id`
    fn update<'a, 'post_query>(
        dialect: DBImpl,
        table_name: &'a str,
        joins: &'a [JoinTableData<'a, 'post_query>],
        where_clause: Option<&'a Condition<'post_query>>,
    ) -> (String, Vec<Value<'post_query>>) {
        let joins = join_tables(dialect, joins);
        let mut update = dialect
            .update(table_name)
            .add_update("title", Value::String("new"))
            .join_tables("id", &joins);
        if let Some(where_clause) = where_clause {
            update = update.where_clause(where_clause);
        }
        update.build().unwrap()
    }

    #[test]
    fn self_join_form_with_left_join() {
        let (joins, condition) = left_join_editor();
        let values = vec![Value::String("new"), Value::String("bob"), Value::I64(3)];

        #[cfg(feature = "postgres")]
        assert_eq!(
            update(DBImpl::Postgres, "post", &joins, Some(&condition)),
            (
                r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" LEFT JOIN "user" AS a ON ("a".id = "post".editor) WHERE "__target"."id" = "post"."id" AND ((("a".name = $2) OR ("post".id = $3)));"#
                    .to_string(),
                values.clone(),
            ),
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "post", &joins, Some(&condition)),
            (
                r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" LEFT JOIN "user" AS a ON ("a".id = "post".editor) WHERE "__target"."id" = "post"."id" AND ((("a".name = ?) OR ("post".id = ?)));"#
                    .to_string(),
                values.clone(),
            ),
        );
    }

    #[test]
    fn self_join_form_with_right_and_full_joins() {
        let joins = right_and_full_joins();

        #[cfg(feature = "postgres")]
        assert_eq!(
            update(DBImpl::Postgres, "post", &joins, None),
            (
                r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" RIGHT JOIN "thread" AS a ON ("a".id = "post".thread) FULL JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id";"#
                    .to_string(),
                vec![Value::String("new")],
            ),
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "post", &joins, None),
            (
                r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" RIGHT JOIN "thread" AS a ON ("a".id = "post".thread) FULL JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id";"#
                    .to_string(),
                vec![Value::String("new")],
            ),
        );
    }

    /// A single join other than INNER is enough for the self-join form
    #[test]
    fn self_join_form_with_inner_and_left_joins() {
        let joins = inner_and_left_joins();

        #[cfg(feature = "postgres")]
        assert_eq!(
            update(DBImpl::Postgres, "post", &joins, None).0,
            r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" JOIN "thread" AS a ON ("a".id = "post".thread) LEFT JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "post", &joins, None).0,
            r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" JOIN "thread" AS a ON ("a".id = "post".thread) LEFT JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id";"#,
        );
    }

    /// Rendered like in `Select`, even though Postgres rejects `CROSS JOIN … ON`
    #[test]
    fn self_join_form_with_cross_join() {
        let joins = cross_join();

        #[cfg(feature = "postgres")]
        assert_eq!(
            update(DBImpl::Postgres, "post", &joins, None).0,
            r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" CROSS JOIN "thread" AS a ON ("a".id = "post".thread) WHERE "__target"."id" = "post"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "post", &joins, None).0,
            r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" CROSS JOIN "thread" AS a ON ("a".id = "post".thread) WHERE "__target"."id" = "post"."id";"#,
        );
    }

    #[test]
    fn self_join_form_binds_in_text_order() {
        let (joins, condition) = values_in_join_conditions();
        let values = vec![
            Value::String("new"),
            Value::String("bob"),
            Value::String("rust"),
            Value::I64(3),
        ];

        #[cfg(feature = "postgres")]
        assert_eq!(
            update(DBImpl::Postgres, "post", &joins, Some(&condition)),
            (
                r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" LEFT JOIN "user" AS a ON (("a".id = "post".editor) AND ("a".name = $2)) JOIN "thread" AS b ON (("b".id = "post".thread) AND ("b".name = $3)) WHERE "__target"."id" = "post"."id" AND (("post".id = $4));"#
                    .to_string(),
                values.clone(),
            ),
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "post", &joins, Some(&condition)),
            (
                r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" LEFT JOIN "user" AS a ON (("a".id = "post".editor) AND ("a".name = ?)) JOIN "thread" AS b ON (("b".id = "post".thread) AND ("b".name = ?)) WHERE "__target"."id" = "post"."id" AND (("post".id = ?));"#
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
            update(DBImpl::Postgres, "post", &joins, None).0,
            r#"UPDATE "post" AS "__target_1" SET "title" = $1 FROM "post" LEFT JOIN "user" AS __target ON ("__target".id = "post".editor) WHERE "__target_1"."id" = "post"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "post", &joins, None).0,
            r#"UPDATE OR ABORT "post" AS "__target_1" SET "title" = ? FROM "post" LEFT JOIN "user" AS __target ON ("__target".id = "post".editor) WHERE "__target_1"."id" = "post"."id";"#,
        );
    }

    #[test]
    fn target_alias_avoids_table_name() {
        let joins = [left_join_editor_as("__target", "a")];

        #[cfg(feature = "postgres")]
        assert_eq!(
            update(DBImpl::Postgres, "__target", &joins, None).0,
            r#"UPDATE "__target" AS "__target_1" SET "title" = $1 FROM "__target" LEFT JOIN "user" AS a ON ("a".id = "__target".editor) WHERE "__target_1"."id" = "__target"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "__target", &joins, None).0,
            r#"UPDATE OR ABORT "__target" AS "__target_1" SET "title" = ? FROM "__target" LEFT JOIN "user" AS a ON ("a".id = "__target".editor) WHERE "__target_1"."id" = "__target"."id";"#,
        );
    }

    /// Prepared-statement caches rely on the same input producing the same statement
    #[test]
    fn self_join_form_is_deterministic() {
        let joins = [left_join_editor_as("post", "__target")];
        let (_, condition) = left_join_editor();

        #[cfg(feature = "postgres")]
        assert_eq!(
            update(DBImpl::Postgres, "post", &joins, Some(&condition)),
            update(DBImpl::Postgres, "post", &joins, Some(&condition)),
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "post", &joins, Some(&condition)),
            update(DBImpl::SQLite, "post", &joins, Some(&condition)),
        );
    }

    /// Unquoted aliases are folded to lowercase by Postgres
    #[test]
    fn target_alias_ignores_ascii_case() {
        let joins = [left_join_editor_as("__Target_1", "__TARGET")];

        #[cfg(feature = "postgres")]
        assert_eq!(
            update(DBImpl::Postgres, "__Target_1", &joins, None).0,
            r#"UPDATE "__Target_1" AS "__target_2" SET "title" = $1 FROM "__Target_1" LEFT JOIN "user" AS __TARGET ON ("__TARGET".id = "__Target_1".editor) WHERE "__target_2"."id" = "__Target_1"."id";"#,
        );
        #[cfg(feature = "sqlite")]
        assert_eq!(
            update(DBImpl::SQLite, "__Target_1", &joins, None).0,
            r#"UPDATE OR ABORT "__Target_1" AS "__target_2" SET "title" = ? FROM "__Target_1" LEFT JOIN "user" AS __TARGET ON ("__TARGET".id = "__Target_1".editor) WHERE "__target_2"."id" = "__Target_1"."id";"#,
        );
    }

    /// rorm never rolls back, so this is only reachable through rorm-sql
    #[cfg(feature = "sqlite")]
    #[test]
    fn joins_keep_rollback_sqlite() {
        let joins = [join(
            JoinType::Join,
            "thread",
            "a",
            equals(column("a", "id"), column("post", "thread")),
        )];
        let joins = join_tables(DBImpl::SQLite, &joins);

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

        let (joins, _) = left_join_editor();
        let joins = join_tables(DBImpl::SQLite, &joins);
        assert_eq!(
            DBImpl::SQLite
                .update("post")
                .rollback_transaction()
                .add_update("title", Value::String("new"))
                .join_tables("id", &joins)
                .build()
                .unwrap()
                .0,
            r#"UPDATE OR ROLLBACK "post" AS "__target" SET "title" = ? FROM "post" LEFT JOIN "user" AS a ON ("a".id = "post".editor) WHERE "__target"."id" = "post"."id";"#,
        );
    }
}
