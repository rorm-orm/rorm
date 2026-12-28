use std::fmt::Write;

use crate::expr::BuildCondition;
use crate::expr::Expr;
use crate::expr::ExprLeaf;
use crate::join_table::JoinedTarget;
use crate::join_table::Joins;
use crate::DBImpl;
use crate::Value;

/// AST of a `DELETE` statement
#[derive(Debug)]
pub struct Delete<ExprLeaf> {
    /// Table name
    pub table: String,

    /// Table joins used in `condition`
    pub joins: Option<Joins<ExprLeaf>>,

    /// Condition which rows to delete
    ///
    /// `None` will delete all rows.
    pub condition: Option<Expr<ExprLeaf>>,
}

impl<Leaf: ExprLeaf> Delete<Leaf> {
    /// Constructs the sql string for `dialect`
    pub fn build(&self, dialect: DBImpl) -> (String, Vec<Value<'_>>) {
        let mut lookup = Vec::new();
        match dialect {
            #[cfg(feature = "sqlite")]
            DBImpl::SQLite => {
                let target = JoinedTarget::new(&self.table, self.joins.as_ref());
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
                if let Some(where_clause) = &self.condition {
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
                let target = JoinedTarget::new(&self.table, self.joins.as_ref());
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
                if let Some(where_clause) = &self.condition {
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
    use crate::delete::Delete;
    use crate::expr::ColumnOrValue;
    use crate::expr::Expr;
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

    macro_rules! assert_delete_eq {
        (delete=$delete:expr, sqlite=$sqlite:literal, postgres=$postgres:literal, values=$values:expr $(, $($rest:tt)*)?) => {
            #[cfg(feature = "sqlite")]
            assert_eq!(
                Delete::<ColumnOrValue<'static>>::build(&$delete, DBImpl::SQLite),
                ($sqlite.to_string(), $values)
                $(, $($rest)*)?
            );
            #[cfg(feature = "postgres")]
            assert_eq!(
                Delete::<ColumnOrValue<'static>>::build(&$delete, DBImpl::Postgres),
                ($postgres.to_string(), $values)
                $(, $($rest)*)?
            );
        };
        (delete=$delete:expr, sqlite=$sqlite:literal, postgres=$postgres:literal $(, $($rest:tt)*)?) => {
            #[cfg(feature = "sqlite")]
            assert_eq!(
                Delete::<ColumnOrValue<'static>>::build(&$delete, DBImpl::SQLite).0,
                $sqlite
                $(, $($rest)*)?
            );
            #[cfg(feature = "postgres")]
            assert_eq!(
                Delete::<ColumnOrValue<'static>>::build(&$delete, DBImpl::Postgres).0,
                $postgres
                $(, $($rest)*)?
            );
        };
        (delete=$delete:expr, delete=$other:expr $(, $($rest:tt)*)?) => {
            #[cfg(feature = "sqlite")]
            assert_eq!(
                Delete::<ColumnOrValue<'static>>::build(&$delete, DBImpl::SQLite),
                Delete::<ColumnOrValue<'static>>::build(&$other, DBImpl::SQLite)
                $(, $($rest)*)?
            );
            #[cfg(feature = "postgres")]
            assert_eq!(
                Delete::<ColumnOrValue<'static>>::build(&$delete, DBImpl::Postgres),
                Delete::<ColumnOrValue<'static>>::build(&$other, DBImpl::Postgres)
                $(, $($rest)*)?
            );
        };
    }

    /// Builds `DELETE FROM <table>` joining `joins` with primary key `id`
    fn delete(
        table_name: &str,
        joins: &[Join<ColumnOrValue<'static>>],
        where_clause: Option<&Expr<ColumnOrValue<'static>>>,
    ) -> Delete<ColumnOrValue<'static>> {
        Delete::<ColumnOrValue<'static>> {
            table: table_name.to_string(),
            joins: Some(Joins {
                primary_key: "id".to_string(),
                tables: joins.to_vec(),
            }),
            condition: where_clause.cloned(),
        }
    }

    #[test]
    fn empty_joins_are_no_joins() {
        let condition = equals(column("post", "id"), value(Value::I64(1)));

        assert_delete_eq!(
            delete = Delete::<ColumnOrValue<'static>> {
                table: "post".to_string(),
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
                condition: None,
            },
            delete = Delete::<ColumnOrValue<'static>> {
                table: "post".to_string(),
                joins: None,
                condition: None,
            },
        );
        assert_delete_eq!(
            delete = Delete {
                table: "post".to_string(),
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
                condition: Some(condition.clone()),
            },
            delete = Delete {
                table: "post".to_string(),
                joins: None,
                condition: Some(condition.clone()),
            },
        );
    }

    #[test]
    fn self_join_form_with_left_join() {
        let (joins, condition) = left_join_editor();

        assert_delete_eq!(
            delete = delete("post", &joins, Some(&condition)),
            sqlite = r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" LEFT JOIN "user" AS a ON ("a".id = "post".editor) WHERE "__target"."id" = "post"."id" AND ((("a".name = ?) OR ("post".id = ?))));"#,
            postgres = r#"DELETE FROM "post" AS "__target" USING "post" LEFT JOIN "user" AS a ON ("a".id = "post".editor) WHERE "__target"."id" = "post"."id" AND ((("a".name = $1) OR ("post".id = $2)));"#,
            values = vec![Value::String("bob"), Value::I64(3)],
        );
    }

    #[test]
    fn self_join_form_with_right_and_full_joins() {
        let joins = right_and_full_joins();

        assert_delete_eq!(
            delete = delete("post", &joins, None),
            sqlite = r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" RIGHT JOIN "thread" AS a ON ("a".id = "post".thread) FULL JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id");"#,
            postgres = r#"DELETE FROM "post" AS "__target" USING "post" RIGHT JOIN "thread" AS a ON ("a".id = "post".thread) FULL JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id";"#,
            values = vec![],
        );
    }

    /// A single join other than INNER is enough for the self-join form
    #[test]
    fn self_join_form_with_inner_and_left_joins() {
        let joins = inner_and_left_joins();

        assert_delete_eq!(
            delete = delete("post", &joins, None),
            sqlite = r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" JOIN "thread" AS a ON ("a".id = "post".thread) LEFT JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id");"#,
            postgres = r#"DELETE FROM "post" AS "__target" USING "post" JOIN "thread" AS a ON ("a".id = "post".thread) LEFT JOIN "user" AS b ON ("b".id = "post".editor) WHERE "__target"."id" = "post"."id";"#,
        );
    }

    /// Rendered like in `Select`, even though Postgres rejects `CROSS JOIN … ON`
    #[test]
    fn self_join_form_with_cross_join() {
        let joins = cross_join();

        assert_delete_eq!(
            delete = delete("post", &joins, None),
            sqlite = r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" CROSS JOIN "thread" AS a ON ("a".id = "post".thread) WHERE "__target"."id" = "post"."id");"#,
            postgres = r#"DELETE FROM "post" AS "__target" USING "post" CROSS JOIN "thread" AS a ON ("a".id = "post".thread) WHERE "__target"."id" = "post"."id";"#,
        );
    }

    #[test]
    fn self_join_form_binds_in_text_order() {
        let (joins, condition) = values_in_join_conditions();
        let values = vec![Value::String("bob"), Value::String("rust"), Value::I64(3)];

        assert_delete_eq!(
            delete = delete("post", &joins, Some(&condition)),
            sqlite = r#"DELETE FROM "post" AS "__target" WHERE EXISTS (SELECT 1 FROM "post" LEFT JOIN "user" AS a ON (("a".id = "post".editor) AND ("a".name = ?)) JOIN "thread" AS b ON (("b".id = "post".thread) AND ("b".name = ?)) WHERE "__target"."id" = "post"."id" AND (("post".id = ?)));"#,
            postgres = r#"DELETE FROM "post" AS "__target" USING "post" LEFT JOIN "user" AS a ON (("a".id = "post".editor) AND ("a".name = $1)) JOIN "thread" AS b ON (("b".id = "post".thread) AND ("b".name = $2)) WHERE "__target"."id" = "post"."id" AND (("post".id = $3));"#,
            values = values.clone(),
        );
    }

    #[test]
    fn target_alias_avoids_join_alias() {
        let joins = [left_join_editor_as("post", "__target")];

        assert_delete_eq!(
            delete = delete("post", &joins, None),
            sqlite = r#"DELETE FROM "post" AS "__target_1" WHERE EXISTS (SELECT 1 FROM "post" LEFT JOIN "user" AS __target ON ("__target".id = "post".editor) WHERE "__target_1"."id" = "post"."id");"#,
            postgres = r#"DELETE FROM "post" AS "__target_1" USING "post" LEFT JOIN "user" AS __target ON ("__target".id = "post".editor) WHERE "__target_1"."id" = "post"."id";"#,
        );
    }

    #[test]
    fn target_alias_avoids_table_name() {
        let joins = [left_join_editor_as("__target", "a")];

        assert_delete_eq!(
            delete = delete("__target", &joins, None),
            sqlite = r#"DELETE FROM "__target" AS "__target_1" WHERE EXISTS (SELECT 1 FROM "__target" LEFT JOIN "user" AS a ON ("a".id = "__target".editor) WHERE "__target_1"."id" = "__target"."id");"#,
            postgres = r#"DELETE FROM "__target" AS "__target_1" USING "__target" LEFT JOIN "user" AS a ON ("a".id = "__target".editor) WHERE "__target_1"."id" = "__target"."id";"#,
        );
    }

    /// Prepared-statement caches rely on the same input producing the same statement
    #[test]
    fn self_join_form_is_deterministic() {
        let joins = [left_join_editor_as("post", "__target")];
        let (_, condition) = left_join_editor();

        assert_delete_eq!(
            delete = delete("post", &joins, Some(&condition)),
            delete = delete("post", &joins, Some(&condition)),
        );
    }

    /// Unquoted aliases are folded to lowercase by Postgres
    #[test]
    fn target_alias_ignores_ascii_case() {
        let joins = [left_join_editor_as("__Target_1", "__TARGET")];

        assert_delete_eq!(
            delete = delete("__Target_1", &joins, None),
            sqlite = r#"DELETE FROM "__Target_1" AS "__target_2" WHERE EXISTS (SELECT 1 FROM "__Target_1" LEFT JOIN "user" AS __TARGET ON ("__TARGET".id = "__Target_1".editor) WHERE "__target_2"."id" = "__Target_1"."id");"#,
            postgres = r#"DELETE FROM "__Target_1" AS "__target_2" USING "__Target_1" LEFT JOIN "user" AS __TARGET ON ("__TARGET".id = "__Target_1".editor) WHERE "__target_2"."id" = "__Target_1"."id";"#,
        );
    }
}
