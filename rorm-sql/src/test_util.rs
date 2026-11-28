//! Shorthands for building conditions and joins in unit tests

use std::borrow::Cow;

use crate::conditional::{BinaryExpression, BinaryOperator, Condition};
use crate::join_table::{JoinTableImpl, JoinType};
use crate::value::Value;
use crate::DBImpl;

/// `"<table_name>".<column_name>`
pub(crate) fn column<'a>(table_name: &'a str, column_name: &'a str) -> Condition<'a> {
    Condition::Value(Value::Column {
        table_name: Some(table_name),
        column_name,
    })
}

/// A bind parameter
pub(crate) fn value(value: Value<'_>) -> Condition<'_> {
    Condition::Value(value)
}

/// `(<lhs> = <rhs>)`
pub(crate) fn equals<'a>(lhs: Condition<'a>, rhs: Condition<'a>) -> Condition<'a> {
    Condition::BinaryCondition(BinaryExpression {
        operator: BinaryOperator::Equals,
        values: Box::new([lhs, rhs]),
    })
}

/// Dialect independent description of a join: type, table name, alias and condition
pub(crate) type Join<'a> = (JoinType, &'a str, &'a str, Condition<'a>);

/// `LEFT JOIN "user" AS <alias> ON ("<alias>".id = "<table_name>".editor)`
pub(crate) fn left_join_editor_as<'a>(table_name: &'a str, alias: &'a str) -> Join<'a> {
    (
        JoinType::LeftJoin,
        "user",
        alias,
        equals(column(alias, "id"), column(table_name, "editor")),
    )
}

/// `"post" LEFT JOIN "user" AS a` (the post's editor) and `a.name = 'bob' OR post.id = 3`
pub(crate) fn left_join_editor() -> ([Join<'static>; 1], Condition<'static>) {
    (
        [left_join_editor_as("post", "a")],
        Condition::Disjunction(vec![
            equals(column("a", "name"), value(Value::String("bob"))),
            equals(column("post", "id"), value(Value::I64(3))),
        ]),
    )
}

/// `"post" RIGHT JOIN "thread" AS a FULL JOIN "user" AS b` (the post's thread and editor)
pub(crate) fn right_and_full_joins() -> [Join<'static>; 2] {
    [
        (
            JoinType::RightJoin,
            "thread",
            "a",
            equals(column("a", "id"), column("post", "thread")),
        ),
        (
            JoinType::FullJoin,
            "user",
            "b",
            equals(column("b", "id"), column("post", "editor")),
        ),
    ]
}

/// `"post" JOIN "thread" AS a LEFT JOIN "user" AS b` (the post's thread and editor)
pub(crate) fn inner_and_left_joins() -> [Join<'static>; 2] {
    [
        (
            JoinType::Join,
            "thread",
            "a",
            equals(column("a", "id"), column("post", "thread")),
        ),
        left_join_editor_as("post", "b"),
    ]
}

/// `"post" CROSS JOIN "thread" AS a` with a join condition
pub(crate) fn cross_join() -> [Join<'static>; 1] {
    [(
        JoinType::CrossJoin,
        "thread",
        "a",
        equals(column("a", "id"), column("post", "thread")),
    )]
}

/// `"post" LEFT JOIN "user" AS a JOIN "thread" AS b` (the post's editor and thread)
/// with the values `'bob'` and `'rust'` in their join conditions and `post.id = 3`
pub(crate) fn values_in_join_conditions() -> ([Join<'static>; 2], Condition<'static>) {
    (
        [
            (
                JoinType::LeftJoin,
                "user",
                "a",
                Condition::Conjunction(vec![
                    equals(column("a", "id"), column("post", "editor")),
                    equals(column("a", "name"), value(Value::String("bob"))),
                ]),
            ),
            (
                JoinType::Join,
                "thread",
                "b",
                Condition::Conjunction(vec![
                    equals(column("b", "id"), column("post", "thread")),
                    equals(column("b", "name"), value(Value::String("rust"))),
                ]),
            ),
        ],
        equals(column("post", "id"), value(Value::I64(3))),
    )
}

/// Maps joins onto `dialect`
pub(crate) fn join_tables<'a>(
    dialect: DBImpl,
    joins: &'a [Join<'a>],
) -> Vec<JoinTableImpl<'a, 'a>> {
    joins
        .iter()
        .map(|(join_type, table_name, join_alias, join_condition)| {
            dialect.join_table(
                *join_type,
                table_name,
                join_alias,
                Cow::Borrowed(join_condition),
            )
        })
        .collect()
}
