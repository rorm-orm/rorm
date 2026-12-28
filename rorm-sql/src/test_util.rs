//! Shorthands for building conditions and joins in unit tests

use crate::and;
use crate::expr::BinaryOperator;
use crate::expr::ColumnOrValue;
use crate::expr::Expr;
use crate::expr::ExprBinary;
use crate::join_table::Join;
use crate::join_table::JoinType;
use crate::or;
use crate::value::Value;

/// `"<table_name>".<column_name>`
pub(crate) fn column<'a>(
    table_name: &'static str,
    column_name: &'static str,
) -> Expr<ColumnOrValue<'static>> {
    Expr::Leaf(ColumnOrValue::Column {
        table_name: Some(table_name),
        column_name,
    })
}

/// A bind parameter
pub(crate) fn value(value: Value<'static>) -> Expr<ColumnOrValue<'static>> {
    Expr::Leaf(ColumnOrValue::Value(value))
}

/// `(<lhs> = <rhs>)`
pub(crate) fn equals<Leaf>(lhs: Expr<Leaf>, rhs: Expr<Leaf>) -> Expr<Leaf> {
    Expr::Binary(ExprBinary {
        op: BinaryOperator::Equals,
        args: Box::new([lhs, rhs]),
    })
}

/// `LEFT JOIN "user" AS <alias> ON ("<alias>".id = "<table_name>".editor)`
pub(crate) fn left_join_editor_as<'a>(
    table_name: &'static str,
    alias: &'static str,
) -> Join<ColumnOrValue<'static>> {
    Join {
        join_type: JoinType::LeftJoin,
        table: "user".to_string(),
        alias: alias.to_string(),
        condition: equals(column(alias, "id"), column(table_name, "editor")),
    }
}

/// `"post" LEFT JOIN "user" AS a` (the post's editor) and `a.name = 'bob' OR post.id = 3`
pub(crate) fn left_join_editor() -> (
    Vec<Join<ColumnOrValue<'static>>>,
    Expr<ColumnOrValue<'static>>,
) {
    (
        vec![left_join_editor_as("post", "a")],
        or![
            equals(column("a", "name"), value(Value::String("bob"))),
            equals(column("post", "id"), value(Value::I64(3))),
        ],
    )
}

/// `"post" RIGHT JOIN "thread" AS a FULL JOIN "user" AS b` (the post's thread and editor)
pub(crate) fn right_and_full_joins() -> Vec<Join<ColumnOrValue<'static>>> {
    vec![
        Join {
            join_type: JoinType::RightJoin,
            table: "thread".to_string(),
            alias: "a".to_string(),
            condition: equals(column("a", "id"), column("post", "thread")),
        },
        Join {
            join_type: JoinType::FullJoin,
            table: "user".to_string(),
            alias: "b".to_string(),
            condition: equals(column("b", "id"), column("post", "editor")),
        },
    ]
}

/// `"post" JOIN "thread" AS a LEFT JOIN "user" AS b` (the post's thread and editor)
pub(crate) fn inner_and_left_joins() -> Vec<Join<ColumnOrValue<'static>>> {
    vec![
        Join {
            join_type: JoinType::Join,
            table: "thread".to_string(),
            alias: "a".to_string(),
            condition: equals(column("a", "id"), column("post", "thread")),
        },
        left_join_editor_as("post", "b"),
    ]
}

/// `"post" CROSS JOIN "thread" AS a` with a join condition
pub(crate) fn cross_join() -> Vec<Join<ColumnOrValue<'static>>> {
    vec![Join {
        join_type: JoinType::CrossJoin,
        table: "thread".to_string(),
        alias: "a".to_string(),
        condition: equals(column("a", "id"), column("post", "thread")),
    }]
}

/// `"post" LEFT JOIN "user" AS a JOIN "thread" AS b` (the post's editor and thread)
/// with the values `'bob'` and `'rust'` in their join conditions and `post.id = 3`
pub(crate) fn values_in_join_conditions() -> (
    Vec<Join<ColumnOrValue<'static>>>,
    Expr<ColumnOrValue<'static>>,
) {
    (
        vec![
            Join {
                join_type: JoinType::LeftJoin,
                table: "user".to_string(),
                alias: "a".to_string(),
                condition: and![
                    equals(column("a", "id"), column("post", "editor")),
                    equals(column("a", "name"), value(Value::String("bob"))),
                ],
            },
            Join {
                join_type: JoinType::Join,
                table: "thread".to_string(),
                alias: "b".to_string(),
                condition: and![
                    equals(column("b", "id"), column("post", "thread")),
                    equals(column("b", "name"), value(Value::String("rust"))),
                ],
            },
        ],
        equals(column("post", "id"), value(Value::I64(3))),
    )
}
