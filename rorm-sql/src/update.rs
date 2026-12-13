use std::fmt::Write;

use crate::conditional::BuildCondition;
use crate::conditional::Condition;
#[cfg(feature = "postgres")]
use crate::db_specific::postgres;
#[cfg(feature = "sqlite")]
use crate::db_specific::sqlite;
use crate::error::Error;
use crate::join_table::JoinedTarget;
use crate::join_table::Joins;
use crate::value::NullType;
use crate::DBImpl;
use crate::OnConflict;
use crate::Value;

/// AST of an `UPDATE` statement
#[derive(Debug)]
pub struct Update {
    /// Table name
    pub table: String,

    /// What to do if the updated rows conflict with other rows?
    pub on_conflict: OnConflict,

    /// Column names and values to set for each column
    pub updates: Vec<(String, Value<'static>)>,

    /// Condition which rows to update
    ///
    /// `None` will update all rows.
    pub condition: Option<Condition<'static>>,

    /// Table joins used in `condition`
    pub joins: Option<Joins>,
}

impl Update {
    /// Constructs the sql string for `dialect`
    pub fn build(self, dialect: DBImpl) -> Result<(String, Vec<Value<'static>>), Error> {
        let mut lookup = Vec::new();
        match dialect {
            #[cfg(feature = "sqlite")]
            DBImpl::SQLite => {
                if self.updates.is_empty() {
                    return Err(Error::SQLBuildError(String::from(
                        "There must be at least one update in an UPDATE statement",
                    )));
                }
                let target = JoinedTarget::new(self.table, self.joins);
                let mut s = format!(
                    "UPDATE {}",
                    match self.on_conflict {
                        OnConflict::ABORT => "OR ABORT ",
                        OnConflict::ROLLBACK => "OR ROLLBACK ",
                    },
                );
                target.write_target(&mut s);
                write!(s, " SET ").unwrap();

                let update_index = self.updates.len() - 1;
                for (idx, (name, value)) in self.updates.into_iter().enumerate() {
                    if let Value::Choice(c) = value {
                        write!(s, "\"{name}\" = {}", sqlite::fmt(c)).unwrap();
                    } else if let Value::Null(NullType::Choice) = value {
                        write!(s, "\"{name}\" = NULL").unwrap();
                    } else {
                        write!(s, "\"{name}\" = ?").unwrap();
                        lookup.push(value);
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
                        self.condition.as_ref(),
                        &mut lookup,
                    );
                    write!(s, ";").unwrap();
                    return Ok((s, lookup));
                }

                if let Some(condition) = self.condition {
                    write!(s, " WHERE {}", condition.build(DBImpl::SQLite, &mut lookup)).unwrap();
                }

                write!(s, ";").unwrap();

                Ok((s, lookup))
            }
            #[cfg(feature = "postgres")]
            DBImpl::Postgres => {
                if self.updates.is_empty() {
                    return Err(Error::SQLBuildError(String::from(
                        "There must be at least one update in an UPDATE statement",
                    )));
                }
                let target = JoinedTarget::new(self.table, self.joins);
                let mut s = String::from("UPDATE ");
                target.write_target(&mut s);
                write!(s, " SET ").unwrap();

                let update_index = self.updates.len() - 1;
                for (idx, (name, value)) in self.updates.into_iter().enumerate() {
                    if let Value::Choice(c) = value {
                        write!(s, "\"{name}\" = {}", postgres::fmt(c)).unwrap();
                    } else if let Value::Null(NullType::Choice) = value {
                        write!(s, "\"{name}\" = NULL").unwrap();
                    } else {
                        lookup.push(value);
                        write!(s, "\"{name}\" = ${}", lookup.len()).unwrap();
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
                        self.condition.as_ref(),
                        &mut lookup,
                    );
                    write!(s, ";").unwrap();
                    return Ok((s, lookup));
                }

                if let Some(condition) = self.condition {
                    write!(
                        s,
                        " WHERE {}",
                        condition.build(DBImpl::Postgres, &mut lookup)
                    )
                    .unwrap();
                }

                write!(s, ";").unwrap();

                Ok((s, lookup))
            }
        }
    }
}

#[cfg(test)]
mod test {
    use crate::conditional::Condition;
    #[cfg(feature = "sqlite")]
    use crate::join_table::Join;
    #[cfg(feature = "sqlite")]
    use crate::join_table::JoinType;
    use crate::join_table::Joins;
    use crate::on_conflict::OnConflict;
    use crate::test_util::column;
    use crate::test_util::cross_join;
    use crate::test_util::equals;
    use crate::test_util::inner_and_left_joins;
    use crate::test_util::left_join_editor;
    use crate::test_util::left_join_editor_as;
    use crate::test_util::right_and_full_joins;
    use crate::test_util::value;
    use crate::test_util::values_in_join_conditions;
    use crate::update::Update;
    use crate::value::Value;
    use crate::DBImpl;

    macro_rules! assert_build_eq {
        ($dialect:expr, $left:expr, $right:expr $(, $($tt:tt)*)?) => {
            assert_eq!(
                Update::build($left, $dialect).unwrap(),
                Update::build($right, $dialect).unwrap()
                $(, $($tt)*)?
            )
        };
    }

    fn empty_joins_are_no_joins(dialect: DBImpl) {
        let condition = equals(column("post", "id"), value(Value::I64(1)));

        assert_build_eq!(
            dialect,
            Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ABORT,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: None,
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
            },
            Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ABORT,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: None,
                joins: None,
            },
        );
        assert_build_eq!(
            dialect,
            Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ABORT,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: Some(condition.clone()),
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
            },
            Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ABORT,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: Some(condition.clone()),
                joins: None,
            },
        );
        assert_build_eq!(
            dialect,
            Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ROLLBACK,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: Some(condition.clone()),
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
            },
            Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ROLLBACK,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: Some(condition.clone()),
                joins: None,
            },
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
    fn update(
        dialect: DBImpl,
        table_name: &str,
        joins: &[Join],
        condition: Option<&Condition<'static>>,
    ) -> (String, Vec<Value<'static>>) {
        Update {
            table: table_name.to_string(),
            on_conflict: OnConflict::ABORT,
            joins: Some(Joins {
                primary_key: "id".to_string(),
                tables: joins.to_vec(),
            }),
            condition: condition.cloned(),
            updates: vec![("title".to_string(), Value::String("new"))],
        }
        .build(dialect)
        .unwrap()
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
        assert_eq!(
            Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ROLLBACK,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: None,
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![Join {
                        join_type: JoinType::Join,
                        table: "thread".to_string(),
                        alias: "a".to_string(),
                        condition: equals(column("a", "id"), column("post", "thread")),
                    }]
                }),
            }
            .build(DBImpl::SQLite)
            .unwrap()
            .0,
            r#"UPDATE OR ROLLBACK "post" SET "title" = ? FROM "thread" AS a WHERE (("a".id = "post".thread));"#,
        );

        let (joins, _) = left_join_editor();
        assert_eq!(
            Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ROLLBACK,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: None,
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: joins
                }),
            }
            .build(DBImpl::SQLite)
            .unwrap()
            .0,
            r#"UPDATE OR ROLLBACK "post" AS "__target" SET "title" = ? FROM "post" LEFT JOIN "user" AS a ON ("a".id = "post".editor) WHERE "__target"."id" = "post"."id";"#,
        );
    }
}
