use std::fmt::Write;

use crate::conditional::BuildCondition;
use crate::conditional::Condition;
use crate::join_table::JoinedTarget;
use crate::join_table::Joins;
use crate::DBImpl;
use crate::Value;

/// AST of a `DELETE` statement
#[derive(Debug)]
pub struct Delete {
    /// Table name
    pub table: String,

    /// Table joins used in `condition`
    pub joins: Option<Joins>,

    /// Condition which rows to delete
    ///
    /// `None` will delete all rows.
    pub condition: Option<Condition<'static>>,
}

impl Delete {
    /// Constructs the sql string for `dialect`
    pub fn build(self, dialect: DBImpl) -> (String, Vec<Value<'static>>) {
        let mut lookup = Vec::new();
        match dialect {
            #[cfg(feature = "sqlite")]
            DBImpl::SQLite => {
                let target = JoinedTarget::new(self.table, self.joins);
                let mut s = String::from("DELETE FROM ");
                target.write_target(&mut s);

                // SQLite has no `DELETE … USING`
                if target.has_joins() {
                    write!(s, " WHERE EXISTS (SELECT 1 FROM ").unwrap();
                    target.write_tables_and_where(
                        &mut s,
                        DBImpl::SQLite,
                        self.condition.as_ref(),
                        &mut lookup,
                    );
                    write!(s, ");").unwrap();
                    return (s, lookup);
                }

                write!(s, " ").unwrap();
                if let Some(where_clause) = self.condition {
                    write!(
                        s,
                        "WHERE {} ",
                        where_clause.build(DBImpl::SQLite, &mut lookup)
                    )
                    .unwrap();
                }

                write!(s, ";").unwrap();
                (s, lookup)
            }
            #[cfg(feature = "postgres")]
            DBImpl::Postgres => {
                let target = JoinedTarget::new(self.table, self.joins);
                let mut s = String::from("DELETE FROM ");
                target.write_target(&mut s);

                if target.has_joins() {
                    write!(s, " USING ").unwrap();
                    target.write_tables_and_where(
                        &mut s,
                        DBImpl::Postgres,
                        self.condition.as_ref(),
                        &mut lookup,
                    );
                    write!(s, ";").unwrap();
                    return (s, lookup);
                }

                write!(s, " ").unwrap();
                if let Some(where_clause) = self.condition {
                    write!(
                        s,
                        "WHERE {} ",
                        where_clause.build(DBImpl::Postgres, &mut lookup)
                    )
                    .unwrap();
                }

                write!(s, ";").unwrap();
                (s, lookup)
            }
        }
    }
}

#[cfg(test)]
mod test {
    use crate::conditional::Condition;
    use crate::delete::Delete;
    use crate::join_table::Join;
    use crate::join_table::Joins;
    use crate::test_util::column;
    use crate::test_util::cross_join;
    use crate::test_util::equals;
    use crate::test_util::inner_and_left_joins;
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
            Delete {
                table: "post".to_string(),
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
                condition: None,
            }
            .build(dialect),
            Delete {
                table: "post".to_string(),
                joins: None,
                condition: None,
            }
            .build(dialect),
        );
        assert_eq!(
            Delete {
                table: "post".to_string(),
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
                condition: Some(condition.clone()),
            }
            .build(dialect),
            Delete {
                table: "post".to_string(),
                joins: None,
                condition: Some(condition.clone()),
            }
            .build(dialect),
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
    fn delete(
        dialect: DBImpl,
        table_name: &str,
        joins: &[Join],
        where_clause: Option<&Condition<'static>>,
    ) -> (String, Vec<Value<'static>>) {
        Delete {
            table: table_name.to_string(),
            joins: Some(Joins {
                primary_key: "id".to_string(),
                tables: joins.to_vec(),
            }),
            condition: where_clause.cloned(),
        }
        .build(dialect)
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
