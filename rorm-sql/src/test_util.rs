//! Shorthands for building conditions and joins in unit tests

use std::borrow::Cow;

use crate::conditional::BinaryExpression;
use crate::conditional::BinaryOperator;
use crate::conditional::Condition;
use crate::join_table::JoinTableData;
use crate::join_table::JoinTableImpl;
use crate::join_table::JoinType;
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

/// `<join_type> "<table_name>" AS <join_alias> ON <join_condition>`
pub(crate) fn join<'a>(
    join_type: JoinType,
    table_name: &'a str,
    join_alias: &'a str,
    join_condition: Condition<'a>,
) -> JoinTableData<'a, 'a> {
    JoinTableData {
        join_type,
        table_name,
        join_alias,
        join_condition: Cow::Owned(join_condition),
    }
}

/// `LEFT JOIN "user" AS <alias> ON ("<alias>".id = "<table_name>".editor)`
pub(crate) fn left_join_editor_as<'a>(
    table_name: &'a str,
    alias: &'a str,
) -> JoinTableData<'a, 'a> {
    join(
        JoinType::LeftJoin,
        "user",
        alias,
        equals(column(alias, "id"), column(table_name, "editor")),
    )
}

/// `"post" LEFT JOIN "user" AS a` (the post's editor) and `a.name = 'bob' OR post.id = 3`
pub(crate) fn left_join_editor() -> ([JoinTableData<'static, 'static>; 1], Condition<'static>) {
    (
        [left_join_editor_as("post", "a")],
        Condition::Disjunction(vec![
            equals(column("a", "name"), value(Value::String("bob"))),
            equals(column("post", "id"), value(Value::I64(3))),
        ]),
    )
}

/// `"post" RIGHT JOIN "thread" AS a FULL JOIN "user" AS b` (the post's thread and editor)
pub(crate) fn right_and_full_joins() -> [JoinTableData<'static, 'static>; 2] {
    [
        join(
            JoinType::RightJoin,
            "thread",
            "a",
            equals(column("a", "id"), column("post", "thread")),
        ),
        join(
            JoinType::FullJoin,
            "user",
            "b",
            equals(column("b", "id"), column("post", "editor")),
        ),
    ]
}

/// `"post" JOIN "thread" AS a LEFT JOIN "user" AS b` (the post's thread and editor)
pub(crate) fn inner_and_left_joins() -> [JoinTableData<'static, 'static>; 2] {
    [
        join(
            JoinType::Join,
            "thread",
            "a",
            equals(column("a", "id"), column("post", "thread")),
        ),
        left_join_editor_as("post", "b"),
    ]
}

/// `"post" CROSS JOIN "thread" AS a` with a join condition
pub(crate) fn cross_join() -> [JoinTableData<'static, 'static>; 1] {
    [join(
        JoinType::CrossJoin,
        "thread",
        "a",
        equals(column("a", "id"), column("post", "thread")),
    )]
}

/// `"post" LEFT JOIN "user" AS a JOIN "thread" AS b` (the post's editor and thread)
/// with the values `'bob'` and `'rust'` in their join conditions and `post.id = 3`
pub(crate) fn values_in_join_conditions(
) -> ([JoinTableData<'static, 'static>; 2], Condition<'static>) {
    (
        [
            join(
                JoinType::LeftJoin,
                "user",
                "a",
                Condition::Conjunction(vec![
                    equals(column("a", "id"), column("post", "editor")),
                    equals(column("a", "name"), value(Value::String("bob"))),
                ]),
            ),
            join(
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
pub(crate) fn join_tables<'a, 'post_query>(
    dialect: DBImpl,
    joins: &'a [JoinTableData<'a, 'post_query>],
) -> Vec<JoinTableImpl<'a, 'post_query>> {
    joins
        .iter()
        .map(|join| {
            dialect.join_table(
                join.join_type,
                join.table_name,
                join.join_alias,
                Cow::Borrowed(&*join.join_condition),
            )
        })
        .collect()
}
