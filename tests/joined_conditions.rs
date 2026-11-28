//! Relation paths in the conditions of `delete` and `update` executed against real databases
//!
//! Every test runs once per database (`sqlite::<test>` and `postgres::<test>`)
//! on a fresh database containing the data inserted by [`insert_forum`].

use rorm::prelude::*;
use rorm::testing::ModelSelection;
use rorm::{delete, insert, or, query, update, Database};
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
    delete_null_foreign_key_never_matches,
    delete_in_transaction,
    update_multi_step_path,
    update_back_ref_counts_target_rows,
    update_null_foreign_key_never_matches,
    update_in_transaction,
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
