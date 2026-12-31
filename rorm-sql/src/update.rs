use crate::builder::BuildSql;
use crate::builder::SqlBuilder;
use crate::expr::Expr;
use crate::expr::ExprLeaf;
use crate::join_table::JoinedTarget;
use crate::join_table::Joins;
use crate::DBImpl;
use crate::OnConflict;
use crate::Value;

/// AST of an `UPDATE` statement
#[derive(Debug)]
pub struct Update<'a, ExprLeaf> {
    /// Table name
    pub table: String,

    /// What to do if the updated rows conflict with other rows?
    pub on_conflict: OnConflict,

    /// Column names and values to set for each column
    pub updates: Vec<(String, Value<'a>)>,

    /// Condition which rows to update
    ///
    /// `None` will update all rows.
    pub condition: Option<Expr<ExprLeaf>>,

    /// Table joins used in `condition`
    pub joins: Option<Joins<ExprLeaf>>,
}

impl<Leaf: ExprLeaf> Update<'_, Leaf> {
    /// Constructs the sql string for `dialect`
    pub fn build(&self, dialect: DBImpl) -> (String, Vec<Value<'_>>) {
        let mut builder = SqlBuilder::new(dialect);
        self.push_to(&mut builder);
        builder.finish()
    }
}

impl<Leaf: ExprLeaf> BuildSql for Update<'_, Leaf> {
    fn push_to<'a>(&'a self, builder: &mut SqlBuilder<'a>) {
        assert!(
            !self.updates.is_empty(),
            "There must be at least one update in an UPDATE statement"
        );

        let target = JoinedTarget::new(&self.table, self.joins.as_ref());

        builder.push_str("UPDATE ");
        if builder.is_sqlite() {
            builder.push_str(match self.on_conflict {
                OnConflict::ABORT => "OR ABORT ",
                OnConflict::ROLLBACK => "OR ROLLBACK ",
            })
        }
        target.push_target_to(builder);

        builder.push_str(" SET ");
        let update_index = self.updates.len() - 1;
        for (idx, (name, value)) in self.updates.iter().enumerate() {
            builder.push_fmt(format_args!("\"{name}\" = "));
            builder.push_value(*value);
            if idx != update_index {
                builder.push_str(", ");
            }
        }

        if target.has_joins() {
            builder.push_str(" FROM ");
            target.push_tables_and_where_to(self.condition.as_ref(), builder);
        } else {
            if let Some(condition) = &self.condition {
                builder.push_str(" WHERE ");
                condition.push_to(builder);
            }
        }

        builder.push_str(";");
    }
}

#[cfg(test)]
mod test {
    use crate::expr::ColumnOrValue;
    use crate::expr::Expr;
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

    macro_rules! assert_update_eq {
        (update=$update:expr, sqlite=$sqlite:literal, postgres=$postgres:literal, values=$values:expr $(, $($rest:tt)*)?) => {
            #[cfg(feature = "sqlite")]
            assert_eq!(
                Update::<ColumnOrValue<'static>>::build(&$update, DBImpl::SQLite),
                ($sqlite.to_string(), $values)
                $(, $($rest)*)?
            );
            #[cfg(feature = "postgres")]
            assert_eq!(
                Update::<ColumnOrValue<'static>>::build(&$update, DBImpl::Postgres),
                ($postgres.to_string(), $values)
                $(, $($rest)*)?
            );
        };
        (update=$update:expr, sqlite=$sqlite:literal, postgres=$postgres:literal $(, $($rest:tt)*)?) => {
            #[cfg(feature = "sqlite")]
            assert_eq!(
                Update::<ColumnOrValue<'static>>::build(&$update, DBImpl::SQLite).0,
                $sqlite
                $(, $($rest)*)?
            );
            #[cfg(feature = "postgres")]
            assert_eq!(
                Update::<ColumnOrValue<'static>>::build(&$update, DBImpl::Postgres).0,
                $postgres
                $(, $($rest)*)?
            );
        };
        (update=$update:expr, update=$other:expr $(, $($rest:tt)*)?) => {
            #[cfg(feature = "sqlite")]
            assert_eq!(
                Update::<ColumnOrValue<'static>>::build(&$update, DBImpl::SQLite),
                Update::<ColumnOrValue<'static>>::build(&$other, DBImpl::SQLite)
                $(, $($rest)*)?
            );
            #[cfg(feature = "postgres")]
            assert_eq!(
                Update::<ColumnOrValue<'static>>::build(&$update, DBImpl::Postgres),
                Update::<ColumnOrValue<'static>>::build(&$other, DBImpl::Postgres)
                $(, $($rest)*)?
            );
        };
    }

    /// Builds `UPDATE <table> SET "title" = 'new'` joining `joins` with primary key `id`
    fn update(
        table_name: &str,
        joins: &[Join<ColumnOrValue<'static>>],
        condition: Option<&Expr<ColumnOrValue<'static>>>,
    ) -> Update<'static, ColumnOrValue<'static>> {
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
    }

    #[test]
    fn empty_joins_are_no_joins() {
        let condition = equals(column("post", "id"), value(Value::I64(1)));

        assert_update_eq!(
            update = Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ABORT,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: None,
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
            },
            update = Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ABORT,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: None,
                joins: None,
            },
        );
        assert_update_eq!(
            update = Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ABORT,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: Some(condition.clone()),
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
            },
            update = Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ABORT,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: Some(condition.clone()),
                joins: None,
            },
        );
        assert_update_eq!(
            update = Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ROLLBACK,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: Some(condition.clone()),
                joins: Some(Joins {
                    primary_key: "id".to_string(),
                    tables: vec![]
                }),
            },
            update = Update {
                table: "post".to_string(),
                on_conflict: OnConflict::ROLLBACK,
                updates: vec![("title".to_string(), Value::String("new"))],
                condition: Some(condition.clone()),
                joins: None,
            },
        );
    }

    #[test]
    fn self_join_form_with_left_join() {
        let (joins, condition) = left_join_editor();
        let values = vec![Value::String("new"), Value::String("bob"), Value::I64(3)];

        assert_update_eq!(
            update = update("post", &joins, Some(&condition)),
            sqlite = r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" LEFT JOIN "user" AS a ON ("a"."id" = "post"."editor") WHERE "__target"."id" = "post"."id" AND ((("a"."name" = ?) OR ("post"."id" = ?)));"#,
            postgres = r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" LEFT JOIN "user" AS a ON ("a"."id" = "post"."editor") WHERE "__target"."id" = "post"."id" AND ((("a"."name" = $2) OR ("post"."id" = $3)));"#,
            values = values.clone(),
        );
    }

    #[test]
    fn self_join_form_with_right_and_full_joins() {
        let joins = right_and_full_joins();

        assert_update_eq!(
            update = update("post", &joins, None),
            sqlite = r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" RIGHT JOIN "thread" AS a ON ("a"."id" = "post"."thread") FULL JOIN "user" AS b ON ("b"."id" = "post"."editor") WHERE "__target"."id" = "post"."id";"#,
            postgres = r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" RIGHT JOIN "thread" AS a ON ("a"."id" = "post"."thread") FULL JOIN "user" AS b ON ("b"."id" = "post"."editor") WHERE "__target"."id" = "post"."id";"#,
            values = vec![Value::String("new")],
        );
    }

    /// A single join other than INNER is enough for the self-join form
    #[test]
    fn self_join_form_with_inner_and_left_joins() {
        let joins = inner_and_left_joins();

        assert_update_eq!(
            update = update("post", &joins, None),
            sqlite = r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" JOIN "thread" AS a ON ("a"."id" = "post"."thread") LEFT JOIN "user" AS b ON ("b"."id" = "post"."editor") WHERE "__target"."id" = "post"."id";"#,
            postgres = r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" JOIN "thread" AS a ON ("a"."id" = "post"."thread") LEFT JOIN "user" AS b ON ("b"."id" = "post"."editor") WHERE "__target"."id" = "post"."id";"#,
        );
    }

    /// Rendered like in `Select`, even though Postgres rejects `CROSS JOIN … ON`
    #[test]
    fn self_join_form_with_cross_join() {
        let joins = cross_join();

        assert_update_eq!(
            update = update("post", &joins, None),
            sqlite = r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" CROSS JOIN "thread" AS a ON ("a"."id" = "post"."thread") WHERE "__target"."id" = "post"."id";"#,
            postgres = r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" CROSS JOIN "thread" AS a ON ("a"."id" = "post"."thread") WHERE "__target"."id" = "post"."id";"#,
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

        assert_update_eq!(
            update = update("post", &joins, Some(&condition)),
            sqlite = r#"UPDATE OR ABORT "post" AS "__target" SET "title" = ? FROM "post" LEFT JOIN "user" AS a ON (("a"."id" = "post"."editor") AND ("a"."name" = ?)) JOIN "thread" AS b ON (("b"."id" = "post"."thread") AND ("b"."name" = ?)) WHERE "__target"."id" = "post"."id" AND (("post"."id" = ?));"#,
            postgres = r#"UPDATE "post" AS "__target" SET "title" = $1 FROM "post" LEFT JOIN "user" AS a ON (("a"."id" = "post"."editor") AND ("a"."name" = $2)) JOIN "thread" AS b ON (("b"."id" = "post"."thread") AND ("b"."name" = $3)) WHERE "__target"."id" = "post"."id" AND (("post"."id" = $4));"#,
            values = values.clone(),
        );
    }

    #[test]
    fn target_alias_avoids_join_alias() {
        let joins = [left_join_editor_as("post", "__target")];

        assert_update_eq!(
            update = update("post", &joins, None),
            sqlite = r#"UPDATE OR ABORT "post" AS "__target_1" SET "title" = ? FROM "post" LEFT JOIN "user" AS __target ON ("__target"."id" = "post"."editor") WHERE "__target_1"."id" = "post"."id";"#,
            postgres = r#"UPDATE "post" AS "__target_1" SET "title" = $1 FROM "post" LEFT JOIN "user" AS __target ON ("__target"."id" = "post"."editor") WHERE "__target_1"."id" = "post"."id";"#,
        );
    }

    #[test]
    fn target_alias_avoids_table_name() {
        let joins = [left_join_editor_as("__target", "a")];

        assert_update_eq!(
            update = update("__target", &joins, None),
            sqlite = r#"UPDATE OR ABORT "__target" AS "__target_1" SET "title" = ? FROM "__target" LEFT JOIN "user" AS a ON ("a"."id" = "__target"."editor") WHERE "__target_1"."id" = "__target"."id";"#,
            postgres = r#"UPDATE "__target" AS "__target_1" SET "title" = $1 FROM "__target" LEFT JOIN "user" AS a ON ("a"."id" = "__target"."editor") WHERE "__target_1"."id" = "__target"."id";"#,
        );
    }

    /// Prepared-statement caches rely on the same input producing the same statement
    #[test]
    fn self_join_form_is_deterministic() {
        let joins = [left_join_editor_as("post", "__target")];
        let (_, condition) = left_join_editor();

        assert_update_eq!(
            update = update("post", &joins, Some(&condition)),
            update = update("post", &joins, Some(&condition)),
        );
    }

    /// Unquoted aliases are folded to lowercase by Postgres
    #[test]
    fn target_alias_ignores_ascii_case() {
        let joins = [left_join_editor_as("__Target_1", "__TARGET")];

        assert_update_eq!(
            update = update("__Target_1", &joins, None),
            sqlite = r#"UPDATE OR ABORT "__Target_1" AS "__target_2" SET "title" = ? FROM "__Target_1" LEFT JOIN "user" AS __TARGET ON ("__TARGET"."id" = "__Target_1"."editor") WHERE "__target_2"."id" = "__Target_1"."id";"#,
            postgres = r#"UPDATE "__Target_1" AS "__target_2" SET "title" = $1 FROM "__Target_1" LEFT JOIN "user" AS __TARGET ON ("__TARGET"."id" = "__Target_1"."editor") WHERE "__target_2"."id" = "__Target_1"."id";"#,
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
            .0,
            r#"UPDATE OR ROLLBACK "post" SET "title" = ? FROM "thread" AS a WHERE (("a"."id" = "post"."thread"));"#,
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
            .0,
            r#"UPDATE OR ROLLBACK "post" AS "__target" SET "title" = ? FROM "post" LEFT JOIN "user" AS a ON ("a"."id" = "post"."editor") WHERE "__target"."id" = "post"."id";"#,
        );
    }
}
