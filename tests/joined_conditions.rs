//! Relation paths in the conditions of `delete` and `update` executed against real databases
//!
//! Every test runs once per database (`sqlite::<test>` and `postgres::<test>`)
//! on a fresh database containing the data inserted by [`insert_forum`].
//!
//! The `rorm_db_*` tests use rorm-db's `delete` and `update` directly,
//! to reach join types rorm doesn't produce.

use std::borrow::Cow;

use rorm::db::database::{JoinTable, Joins};
use rorm::db::sql::conditional::{
    BinaryExpression, BinaryOperator, Condition, UnaryExpression, UnaryOperator,
};
use rorm::db::sql::join_table::JoinType;
use rorm::db::sql::value::Value;
use rorm::prelude::*;
use rorm::testing::ModelSelection;
use rorm::{and, delete, insert, or, query, update, Database};
use rorm_db::Executor;

use crate::common::forum::{Comment, Post, Thread, User};

mod common;

/// Generates a test per database for each async function `fn(Database)`
///
/// The database is fresh and contains the data inserted by [`insert_forum`].
macro_rules! test_all_databases {
    ($($test:ident),+ $(,)?) => {
        #[cfg(feature = "all-drivers")]
        mod sqlite {
            $(
                #[tokio::test]
                async fn $test() {
                    let db = rorm::testing::sqlite_in_memory(super::forum()).await.unwrap();
                    super::insert_forum(&db).await;
                    super::$test(db.clone()).await;
                    db.close().await;
                }
            )+
        }

        mod postgres {
            $(
                #[tokio::test]
                async fn $test() {
                    rorm::testing::postgres_tmp_dir(super::forum(), |db| async move {
                        super::insert_forum(&db).await;
                        super::$test(db).await;
                    })
                    .await
                    .unwrap();
                }
            )+
        }
    };
}

test_all_databases! {
    delete_multi_step_path,
    delete_back_ref_counts_target_rows,
    delete_mixed_own_and_joined_condition,
    delete_null_foreign_key_never_matches,
    delete_in_transaction,
    update_multi_step_path,
    update_back_ref_counts_target_rows,
    update_mixed_own_and_joined_condition,
    update_null_foreign_key_never_matches,
    update_in_transaction,
    rorm_db_delete_left_join_matches_null_foreign_key,
    rorm_db_update_left_join_matches_null_foreign_key,
    rorm_db_delete_multi_step_left_join,
    rorm_db_update_multi_step_left_join,
}

async fn delete_multi_step_path(db: Database) {
    let deleted = delete(&db, Comment)
        .condition(Comment.post.thread.author.name.equals("alice"))
        .await
        .unwrap();
    assert_eq!(deleted, 3);
    assert_eq!(comment_ids(&db).await, [3]);
}

async fn delete_back_ref_counts_target_rows(db: Database) {
    // Thread 1 has two matching posts and thread 2 one,
    // so there are 3 joined rows for 2 threads.
    let deleted = delete(&db, Thread)
        .condition(Thread.posts.title.equals("match"))
        .await
        .unwrap();
    assert_eq!(deleted, 2);
    assert_eq!(thread_ids(&db).await, [3]);
}

async fn delete_mixed_own_and_joined_condition(db: Database) {
    // The title matches posts 2, 3 and 4, the thread's name posts 1, 2 and 3
    let deleted = delete(&db, Post)
        .condition(and!(
            Post.title.equals("match"),
            Post.thread.name.equals("rust")
        ))
        .await
        .unwrap();
    assert_eq!(deleted, 2);
    assert_eq!(post_ids(&db).await, [1, 4, 5]);
}

/// Relation paths are joined INNER,
/// so a row whose foreign key is `NULL` never matches a condition using that path, even inside `or!`.
async fn delete_null_foreign_key_never_matches(db: Database) {
    // Post 3 has no editor
    let deleted = delete(&db, Post)
        .condition(or!(Post.editor.name.equals("bob"), Post.id.equals(3)))
        .await
        .unwrap();
    assert_eq!(deleted, 1);
    assert_eq!(post_ids(&db).await, [1, 3, 4, 5]);
}

async fn delete_in_transaction(db: Database) {
    let mut tx = db.start_transaction().await.unwrap();
    let deleted = delete(&mut tx, Post)
        .condition(Post.thread.name.equals("rust"))
        .await
        .unwrap();
    assert_eq!(deleted, 3);
    assert_eq!(post_ids(&mut tx).await, [4, 5]);
    tx.rollback().await.unwrap();

    assert_eq!(post_ids(&db).await, [1, 2, 3, 4, 5]);
}

async fn update_multi_step_path(db: Database) {
    let updated = update(&db, Comment)
        .set(Comment.text, "hidden".to_string())
        .condition(Comment.post.thread.author.name.equals("alice"))
        .await
        .unwrap();
    assert_eq!(updated, 3);
    assert_eq!(
        comment_texts(&db).await,
        ["hidden", "hidden", "comment 3", "hidden"]
    );
}

async fn update_back_ref_counts_target_rows(db: Database) {
    // Thread 1 has two matching posts and thread 2 one,
    // so there are 3 joined rows for 2 threads.
    let updated = update(&db, Thread)
        .set(Thread.name, "matched".to_string())
        .condition(Thread.posts.title.equals("match"))
        .await
        .unwrap();
    assert_eq!(updated, 2);
    assert_eq!(thread_names(&db).await, ["matched", "matched", "music"]);
}

async fn update_mixed_own_and_joined_condition(db: Database) {
    // The title matches posts 2, 3 and 4, the thread's name posts 1, 2 and 3
    let updated = update(&db, Post)
        .set(Post.title, "updated".to_string())
        .condition(and!(
            Post.title.equals("match"),
            Post.thread.name.equals("rust")
        ))
        .await
        .unwrap();
    assert_eq!(updated, 2);
    assert_eq!(
        post_titles(&db).await,
        ["hello", "updated", "updated", "match", "other"]
    );
}

/// Relation paths are joined INNER,
/// so a row whose foreign key is `NULL` never matches a condition using that path, even inside `or!`.
async fn update_null_foreign_key_never_matches(db: Database) {
    // Post 3 has no editor
    let updated = update(&db, Post)
        .set(Post.title, "updated".to_string())
        .condition(or!(Post.editor.name.equals("bob"), Post.id.equals(3)))
        .await
        .unwrap();
    assert_eq!(updated, 1);
    assert_eq!(
        post_titles(&db).await,
        ["hello", "updated", "match", "match", "other"]
    );
}

async fn update_in_transaction(db: Database) {
    let mut tx = db.start_transaction().await.unwrap();
    let updated = update(&mut tx, Post)
        .set(Post.title, "rusty".to_string())
        .condition(Post.thread.name.equals("rust"))
        .await
        .unwrap();
    assert_eq!(updated, 3);
    assert_eq!(
        post_titles(&mut tx).await,
        ["rusty", "rusty", "rusty", "match", "other"]
    );
    tx.rollback().await.unwrap();

    assert_eq!(
        post_titles(&db).await,
        ["hello", "match", "match", "match", "other"]
    );
}

/// `"post" LEFT JOIN "user" AS a` (the editor), so posts without an editor are kept
fn left_join_editor<'a>() -> [JoinTable<'a, 'a>; 1] {
    [left_join(
        "user",
        "a",
        equals(column("a", "id"), column("post", "editor")),
    )]
}

/// `a.name = 'bob' OR post.id = 3` (post 3 has no editor)
fn editor_is_bob_or_post_3() -> Condition<'static> {
    Condition::Disjunction(vec![
        equals(column("a", "name"), Condition::Value(Value::String("bob"))),
        equals(column("post", "id"), Condition::Value(Value::I64(3))),
    ])
}

async fn rorm_db_delete_left_join_matches_null_foreign_key(db: Database) {
    let joins = left_join_editor();
    let deleted = rorm::db::database::delete(
        &db,
        "post",
        Some(Joins {
            primary_key: "id",
            tables: &joins,
        }),
        Some(&editor_is_bob_or_post_3()),
    )
    .await
    .unwrap();
    assert_eq!(deleted, 2);
    assert_eq!(post_ids(&db).await, [1, 4, 5]);
}

async fn rorm_db_update_left_join_matches_null_foreign_key(db: Database) {
    let joins = left_join_editor();
    let updated = rorm::db::database::update(
        &db,
        "post",
        &[("title", Value::String("updated"))],
        Some(Joins {
            primary_key: "id",
            tables: &joins,
        }),
        Some(&editor_is_bob_or_post_3()),
    )
    .await
    .unwrap();
    assert_eq!(updated, 2);
    assert_eq!(
        post_titles(&db).await,
        ["hello", "updated", "updated", "match", "other"]
    );
}

/// `"thread" LEFT JOIN "post" AS a LEFT JOIN "user" AS b` (the posts' editors)
/// and `b.id IS NULL`, i.e. threads with a post without editor or without any post
///
/// Thread 1 has two posts without editor and thread 3 one,
/// so there are 3 joined rows for 2 threads.
fn multi_step_left_join<'a>() -> ([JoinTable<'a, 'a>; 2], Condition<'a>) {
    (
        [
            left_join(
                "post",
                "a",
                equals(column("a", "thread"), column("thread", "id")),
            ),
            left_join(
                "user",
                "b",
                equals(column("b", "id"), column("a", "editor")),
            ),
        ],
        Condition::UnaryCondition(UnaryExpression {
            operator: UnaryOperator::IsNull,
            value: Box::new(column("b", "id")),
        }),
    )
}

async fn rorm_db_delete_multi_step_left_join(db: Database) {
    let (joins, condition) = multi_step_left_join();
    let deleted = rorm::db::database::delete(
        &db,
        "thread",
        Some(Joins {
            primary_key: "id",
            tables: &joins,
        }),
        Some(&condition),
    )
    .await
    .unwrap();
    assert_eq!(deleted, 2);
    assert_eq!(thread_ids(&db).await, [2]);
}

async fn rorm_db_update_multi_step_left_join(db: Database) {
    let (joins, condition) = multi_step_left_join();
    let updated = rorm::db::database::update(
        &db,
        "thread",
        &[("name", Value::String("matched"))],
        Some(Joins {
            primary_key: "id",
            tables: &joins,
        }),
        Some(&condition),
    )
    .await
    .unwrap();
    assert_eq!(updated, 2);
    assert_eq!(thread_names(&db).await, ["matched", "cooking", "matched"]);
}

/// `"<table_name>".<column_name>`
fn column<'a>(table_name: &'a str, column_name: &'a str) -> Condition<'a> {
    Condition::Value(Value::Column {
        table_name: Some(table_name),
        column_name,
    })
}

/// `(<lhs> = <rhs>)`
fn equals<'a>(lhs: Condition<'a>, rhs: Condition<'a>) -> Condition<'a> {
    Condition::BinaryCondition(BinaryExpression {
        operator: BinaryOperator::Equals,
        values: Box::new([lhs, rhs]),
    })
}

/// `LEFT JOIN "<table_name>" AS <join_alias> ON <join_condition>`
fn left_join<'a>(
    table_name: &'a str,
    join_alias: &'a str,
    join_condition: Condition<'a>,
) -> JoinTable<'a, 'a> {
    JoinTable {
        join_type: JoinType::LeftJoin,
        table_name,
        join_alias,
        join_condition: Cow::Owned(join_condition),
    }
}

/// Inserts a small forum:
///
/// | user | name  |
/// |------|-------|
/// | 1    | alice |
/// | 2    | bob   |
///
/// | thread | name    | author |
/// |--------|---------|--------|
/// | 1      | rust    | 1      |
/// | 2      | cooking | 2      |
/// | 3      | music   | 1      |
///
/// | post | title | thread | editor |
/// |------|-------|--------|--------|
/// | 1    | hello | 1      | NULL   |
/// | 2    | match | 1      | 2      |
/// | 3    | match | 1      | NULL   |
/// | 4    | match | 2      | 1      |
/// | 5    | other | 3      | NULL   |
///
/// | comment | post |
/// |---------|------|
/// | 1       | 1    |
/// | 2       | 2    |
/// | 3       | 4    |
/// | 4       | 5    |
async fn insert_forum(db: &Database) {
    let user = |id, name: &str| User {
        id,
        name: name.to_string(),
    };
    insert(db, User)
        .return_nothing()
        .bulk([user(1, "alice"), user(2, "bob")])
        .await
        .unwrap();

    let thread = |id, name: &str, author| Thread {
        id,
        name: name.to_string(),
        author: ForeignModelByField(author),
        posts: BackRef { cached: None },
    };
    insert(db, Thread)
        .return_nothing()
        .bulk([
            thread(1, "rust", 1),
            thread(2, "cooking", 2),
            thread(3, "music", 1),
        ])
        .await
        .unwrap();

    let post = |id, title: &str, thread, editor: Option<i64>| Post {
        id,
        title: title.to_string(),
        thread: ForeignModelByField(thread),
        editor: editor.map(ForeignModelByField),
    };
    insert(db, Post)
        .return_nothing()
        .bulk([
            post(1, "hello", 1, None),
            post(2, "match", 1, Some(2)),
            post(3, "match", 1, None),
            post(4, "match", 2, Some(1)),
            post(5, "other", 3, None),
        ])
        .await
        .unwrap();

    let comment = |id, post| Comment {
        id,
        text: format!("comment {id}"),
        post: ForeignModelByField(post),
    };
    insert(db, Comment)
        .return_nothing()
        .bulk([comment(1, 1), comment(2, 2), comment(3, 4), comment(4, 5)])
        .await
        .unwrap();
}

fn forum() -> impl ModelSelection {
    (User, Thread, Post, Comment)
}

async fn thread_ids(executor: impl Executor<'_>) -> Vec<i64> {
    query(executor, Thread.id)
        .order_asc(Thread.id)
        .all()
        .await
        .unwrap()
}

async fn post_ids(executor: impl Executor<'_>) -> Vec<i64> {
    query(executor, Post.id)
        .order_asc(Post.id)
        .all()
        .await
        .unwrap()
}

async fn comment_ids(executor: impl Executor<'_>) -> Vec<i64> {
    query(executor, Comment.id)
        .order_asc(Comment.id)
        .all()
        .await
        .unwrap()
}

/// The threads' names ordered by id
async fn thread_names(executor: impl Executor<'_>) -> Vec<String> {
    query(executor, Thread.name)
        .order_asc(Thread.id)
        .all()
        .await
        .unwrap()
}

/// The posts' titles ordered by id
async fn post_titles(executor: impl Executor<'_>) -> Vec<String> {
    query(executor, Post.title)
        .order_asc(Post.id)
        .all()
        .await
        .unwrap()
}

/// The comments' texts ordered by id
async fn comment_texts(executor: impl Executor<'_>) -> Vec<String> {
    query(executor, Comment.text)
        .order_asc(Comment.id)
        .all()
        .await
        .unwrap()
}
