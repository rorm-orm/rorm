#![allow(clippy::incompatible_msrv)]

use std::future::Future;
use std::panic;
use std::panic::catch_unwind;
use std::panic::resume_unwind;
use std::panic::AssertUnwindSafe;
use std::pin::pin;
use std::sync::Once;
use std::task::Context;
use std::task::Waker;

use futures_core::future::BoxFuture;
use rorm::fields::types::ForeignModel;
use rorm_db::executor::DynamicExecutor;
use rorm_db::executor::Executable;
use rorm_db::executor::FetchGeneric;
use rorm_db::sql::value::Value;
use rorm_db::sql::DBImpl;
use rorm_db::transaction::MaybeOwnedTransaction;
use rorm_db::Error;
use rorm_db::Executor;
use rorm_macro::FieldType;
use rorm_macro::Model;

use crate::common::forum::Comment;
use crate::common::forum::Post;
use crate::common::forum::Thread;
use crate::common::forum::User;

mod common;

#[derive(Model, Default)] // Default has no meaning and is for easier insert test
#[rorm(rename = "px")]
struct Pixel {
    #[rorm(id)]
    id: i64,
    pos: Position,
    color: Color,
}

/// Combines multi-column fields with a relation
#[derive(Model)]
#[rorm(rename = "placed_px")]
struct PlacedPixel {
    #[rorm(id)]
    id: i64,
    pos: Position,
    color: Color,
    #[rorm(on_delete = "Cascade")]
    placed_by: ForeignModel<User>,
}

#[derive(FieldType, Default)] // Default has no meaning and is for easier insert test
#[rorm(experimental)]
struct Position {
    x: i16,
    y: i16,
}

#[derive(FieldType, Default)] // Default has no meaning and is for easier insert test
#[rorm(experimental)]
struct Color {
    r: i16,
    g: i16,
    b: i16,
}

#[test]
fn main() {
    custom_panic_hook();

    let sql = get_sql(DBImpl::Postgres, |db| rorm::query(db, Pixel).all());
    assert_eq!(
        sql,
        r#"SELECT "px"."id", "px"."pos_x", "px"."pos_y", "px"."color_r", "px"."color_g", "px"."color_b" FROM "px";"#
    );

    let sql = get_sql(DBImpl::Postgres, |db| rorm::query(db, Pixel.color).all());
    assert_eq!(
        sql,
        r#"SELECT "px"."color_r", "px"."color_g", "px"."color_b" FROM "px";"#
    );

    let sql = get_sql(DBImpl::Postgres, |db| rorm::query(db, Pixel.pos.x).all());
    assert_eq!(sql, r#"SELECT "px"."pos_x" FROM "px";"#);

    let sql = get_sql(DBImpl::Postgres, |db| {
        rorm::query(db, Pixel.id)
            .condition(Pixel.id.equals(0))
            .all()
    });
    assert_eq!(sql, r#"SELECT "px"."id" FROM "px" WHERE ("px"."id" = $1);"#);

    let sql = get_sql(DBImpl::Postgres, |db| {
        rorm::query(db, Pixel.id)
            .condition(Pixel.color.r.equals(0))
            .all()
    });
    assert_eq!(
        sql,
        r#"SELECT "px"."id" FROM "px" WHERE ("px"."color_r" = $1);"#
    );

    let sql = get_sql(DBImpl::Postgres, |db| {
        rorm::query(db, Pixel.id)
            .order_asc(Pixel.pos)
            .order_asc(Pixel.id)
            .order_desc(Pixel.color)
            .all()
    });
    assert_eq!(
        sql,
        r#"SELECT "px"."id" FROM "px" ORDER BY "px"."pos_x", "px"."pos_y", "px"."id", "px"."color_r" DESC, "px"."color_g" DESC, "px"."color_b" DESC;"#
    );

    let sql = get_sql(DBImpl::Postgres, |db| async move {
        let px = Pixel::default();
        rorm::insert(db, Pixel)
            .return_tuple((Pixel.id, Pixel.pos, Pixel.color.r))
            .single(&px)
            .await
    });
    assert_eq!(
        sql,
        r#"INSERT INTO "px" ("id", "pos_x", "pos_y", "color_r", "color_g", "color_b") VALUES ($1, $2, $3, $4, $5, $6) RETURNING "id", "pos_x", "pos_y", "color_r";"#
    );

    let sql = get_sql(DBImpl::Postgres, |db| {
        rorm::update(db, Pixel)
            .set(Pixel.pos.x, 0)
            .set(Pixel.color, Color::default())
            .all()
    });
    assert_eq!(
        sql,
        r#"UPDATE "px" SET "pos_x" = $1, "color_r" = $2, "color_g" = $3, "color_b" = $4;"#
    );
}

#[test]
#[cfg(feature = "all-drivers")]
fn sqlite_update() {
    custom_panic_hook();

    let sql = get_sql(DBImpl::SQLite, |db| {
        rorm::update(db, Pixel)
            .set(Pixel.pos.x, 0)
            .set(Pixel.color, Color::default())
            .condition(Pixel.id.equals(0))
    });
    assert_eq!(
        sql,
        r#"UPDATE OR ABORT "px" SET "pos_x" = ?, "color_r" = ?, "color_g" = ?, "color_b" = ? WHERE ("px"."id" = ?);"#
    );
}

#[test]
#[cfg(feature = "all-drivers")]
fn sqlite_order_by() {
    custom_panic_hook();

    let sql = get_sql(DBImpl::SQLite, |db| {
        rorm::query(db, Pixel.id)
            .order_asc(Pixel.pos)
            .order_asc(Pixel.id)
            .order_desc(Pixel.color)
            .all()
    });
    assert_eq!(
        sql,
        r#"SELECT "px"."id" FROM "px" ORDER BY "px"."pos_x", "px"."pos_y", "px"."id", "px"."color_r" DESC, "px"."color_g" DESC, "px"."color_b" DESC;"#
    );
}

#[test]
#[cfg(feature = "all-drivers")]
fn sqlite_like() {
    custom_panic_hook();

    let sql = get_sql(DBImpl::SQLite, |db| {
        rorm::query(db, User.id)
            .condition(User.name.like("bob"))
            .all()
    });
    assert_eq!(
        sql,
        r#"SELECT "user"."id" FROM "user" WHERE ("user"."name" LIKE ? ESCAPE '\');"#
    );
}

#[test]
fn count_all() {
    assert_sql(
        |db| rorm::query(db, Post.count()).one(),
        r#"SELECT COUNT(*) FROM "post" LIMIT 1;"#,
        r#"SELECT COUNT(*) FROM "post" LIMIT 1;"#,
    );
}

#[test]
fn count_all_with_condition() {
    assert_sql(
        |db| {
            rorm::query(db, Post.count())
                .condition(Post.thread.name.equals("rust"))
                .one()
        },
        r#"SELECT COUNT(*) FROM "post" JOIN "thread" AS b ON ("b"."id" = "post"."thread") WHERE ("b"."name" = $1) LIMIT 1;"#,
        r#"SELECT COUNT(*) FROM "post" JOIN "thread" AS b ON ("b"."id" = "post"."thread") WHERE ("b"."name" = ?) LIMIT 1;"#,
    );
}

#[test]
fn count_all_in_tuple() {
    assert_sql(
        |db| rorm::query(db, (Post.count(), Post.editor.count())).one(),
        r#"SELECT COUNT(*), COUNT("post"."editor") FROM "post" LIMIT 1;"#,
        r#"SELECT COUNT(*), COUNT("post"."editor") FROM "post" LIMIT 1;"#,
    );
}

#[test]
fn delete_one_step_path() {
    assert_sql(
        |db| rorm::delete(db, Post).condition(Post.thread.name.equals("rust")),
        r#"DELETE FROM "post" USING "thread" AS b WHERE (("b"."id" = "post"."thread") AND (("b"."name" = $1)));"#,
        r#"DELETE FROM "post" WHERE EXISTS (SELECT 1 FROM "thread" AS b WHERE (("b"."id" = "post"."thread") AND (("b"."name" = ?))));"#,
    );
}

#[test]
fn delete_multi_step_path() {
    assert_sql(
        |db| rorm::delete(db, Comment).condition(Comment.post.thread.author.name.equals("alice")),
        r#"DELETE FROM "comment" USING "post" AS b, "thread" AS c, "user" AS d WHERE (("b"."id" = "comment"."post") AND ("c"."id" = "b"."thread") AND ("d"."id" = "c"."author") AND (("d"."name" = $1)));"#,
        r#"DELETE FROM "comment" WHERE EXISTS (SELECT 1 FROM "post" AS b, "thread" AS c, "user" AS d WHERE (("b"."id" = "comment"."post") AND ("c"."id" = "b"."thread") AND ("d"."id" = "c"."author") AND (("d"."name" = ?))));"#,
    );
}

#[test]
fn delete_back_ref_path() {
    assert_sql(
        |db| rorm::delete(db, Thread).condition(Thread.posts.title.equals("match")),
        r#"DELETE FROM "thread" USING "post" AS b WHERE (("b"."thread" = "thread"."id") AND (("b"."title" = $1)));"#,
        r#"DELETE FROM "thread" WHERE EXISTS (SELECT 1 FROM "post" AS b WHERE (("b"."thread" = "thread"."id") AND (("b"."title" = ?))));"#,
    );
}

#[test]
fn delete_mixed_own_and_joined_condition() {
    assert_sql(
        |db| {
            rorm::delete(db, Post).condition(rorm::and!(
                Post.title.equals("match"),
                rorm::or!(
                    Post.editor.name.equals("bob"),
                    Post.thread.author.name.equals("alice"),
                ),
            ))
        },
        r#"DELETE FROM "post" USING "thread" AS b, "user" AS c, "user" AS d WHERE (("b"."id" = "post"."thread") AND ("c"."id" = "b"."author") AND ("d"."id" = "post"."editor") AND ((("post"."title" = $1) AND (("d"."name" = $2) OR ("c"."name" = $3)))));"#,
        r#"DELETE FROM "post" WHERE EXISTS (SELECT 1 FROM "thread" AS b, "user" AS c, "user" AS d WHERE (("b"."id" = "post"."thread") AND ("c"."id" = "b"."author") AND ("d"."id" = "post"."editor") AND ((("post"."title" = ?) AND (("d"."name" = ?) OR ("c"."name" = ?))))));"#,
    );
}

#[test]
fn delete_without_joins_is_unchanged() {
    assert_sql(
        |db| rorm::delete(db, Post).condition(Post.id.equals(1)),
        r#"DELETE FROM "post" WHERE ("post"."id" = $1);"#,
        r#"DELETE FROM "post" WHERE ("post"."id" = ?);"#,
    );
    assert_sql(
        |db| rorm::delete(db, Post).all(),
        r#"DELETE FROM "post" ;"#,
        r#"DELETE FROM "post" ;"#,
    );
}

#[test]
fn update_one_step_path() {
    assert_sql(
        |db| {
            rorm::update(db, Post)
                .set(Post.title, "new".to_string())
                .condition(Post.thread.name.equals("rust"))
        },
        r#"UPDATE "post" SET "title" = $1 FROM "thread" AS b WHERE (("b"."id" = "post"."thread") AND (("b"."name" = $2)));"#,
        r#"UPDATE OR ABORT "post" SET "title" = ? FROM "thread" AS b WHERE (("b"."id" = "post"."thread") AND (("b"."name" = ?)));"#,
    );
}

#[test]
fn update_multi_step_path() {
    assert_sql(
        |db| {
            rorm::update(db, Comment)
                .set(Comment.text, "hidden".to_string())
                .condition(Comment.post.thread.author.name.equals("alice"))
        },
        r#"UPDATE "comment" SET "text" = $1 FROM "post" AS b, "thread" AS c, "user" AS d WHERE (("b"."id" = "comment"."post") AND ("c"."id" = "b"."thread") AND ("d"."id" = "c"."author") AND (("d"."name" = $2)));"#,
        r#"UPDATE OR ABORT "comment" SET "text" = ? FROM "post" AS b, "thread" AS c, "user" AS d WHERE (("b"."id" = "comment"."post") AND ("c"."id" = "b"."thread") AND ("d"."id" = "c"."author") AND (("d"."name" = ?)));"#,
    );
}

#[test]
fn update_back_ref_path() {
    assert_sql(
        |db| {
            rorm::update(db, Thread)
                .set(Thread.name, "matched".to_string())
                .condition(Thread.posts.title.equals("match"))
        },
        r#"UPDATE "thread" SET "name" = $1 FROM "post" AS b WHERE (("b"."thread" = "thread"."id") AND (("b"."title" = $2)));"#,
        r#"UPDATE OR ABORT "thread" SET "name" = ? FROM "post" AS b WHERE (("b"."thread" = "thread"."id") AND (("b"."title" = ?)));"#,
    );
}

#[test]
fn update_without_joins_is_unchanged() {
    assert_sql(
        |db| {
            rorm::update(db, Post)
                .set(Post.title, "new".to_string())
                .condition(Post.id.equals(1))
        },
        r#"UPDATE "post" SET "title" = $1 WHERE ("post"."id" = $2);"#,
        r#"UPDATE OR ABORT "post" SET "title" = ? WHERE ("post"."id" = ?);"#,
    );
    assert_sql(
        |db| {
            rorm::update(db, Post)
                .set(Post.title, "new".to_string())
                .all()
        },
        r#"UPDATE "post" SET "title" = $1;"#,
        r#"UPDATE OR ABORT "post" SET "title" = ?;"#,
    );
}

#[test]
fn update_bind_parameters_in_text_order() {
    custom_panic_hook();

    let query = |db| {
        rorm::update(db, PlacedPixel)
            .set(PlacedPixel.pos, Position { x: 1, y: 2 })
            .set(PlacedPixel.color, Color { r: 3, g: 4, b: 5 })
            .condition(rorm::and!(
                PlacedPixel.placed_by.name.equals("alice"),
                PlacedPixel.pos.x.equals(6),
            ))
    };
    // SET values first, then the condition's
    let values = [
        "I16(1)",
        "I16(2)",
        "I16(3)",
        "I16(4)",
        "I16(5)",
        "String(\"alice\")",
        "I16(6)",
    ];

    let postgres = get_statement(DBImpl::Postgres, query);
    assert_eq!(
        postgres.query,
        r#"UPDATE "placed_px" SET "pos_x" = $1, "pos_y" = $2, "color_r" = $3, "color_g" = $4, "color_b" = $5 FROM "user" AS b WHERE (("b"."id" = "placed_px"."placed_by") AND ((("b"."name" = $6) AND ("placed_px"."pos_x" = $7))));"#
    );
    assert_eq!(postgres.values, values);

    #[cfg(feature = "all-drivers")]
    {
        let sqlite = get_statement(DBImpl::SQLite, query);
        assert_eq!(
            sqlite.query,
            r#"UPDATE OR ABORT "placed_px" SET "pos_x" = ?, "pos_y" = ?, "color_r" = ?, "color_g" = ?, "color_b" = ? FROM "user" AS b WHERE (("b"."id" = "placed_px"."placed_by") AND ((("b"."name" = ?) AND ("placed_px"."pos_x" = ?))));"#
        );
        assert_eq!(sqlite.values, values);
    }
}

/// Asserts the SQL `query` hands to the executor for each dialect
///
/// The SQLite variant is only checked, if the SQLite driver is enabled.
#[track_caller]
fn assert_sql<F: Future>(query: impl Fn(MockDb) -> F, postgres: &str, sqlite: &str) {
    custom_panic_hook();

    assert_eq!(get_sql(DBImpl::Postgres, &query), postgres, "Postgres");

    #[cfg(feature = "all-drivers")]
    assert_eq!(get_sql(DBImpl::SQLite, &query), sqlite, "SQLite");
    #[cfg(not(feature = "all-drivers"))]
    let _ = sqlite;
}

fn custom_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let old_hook = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !info.payload().is::<Sql>() {
                old_hook(info);
            }
        }));
    });
}

fn get_sql<F>(dialect: DBImpl, query: impl FnOnce(MockDb) -> F) -> String
where
    F: Future,
{
    get_statement(dialect, query).query
}

/// Gets the statement `query` hands to the executor
fn get_statement<F>(dialect: DBImpl, query: impl FnOnce(MockDb) -> F) -> Sql
where
    F: Future,
{
    let mut fut = pin!(query(MockDb(dialect)));
    let mut ctx = Context::from_waker(Waker::noop());
    match catch_unwind(AssertUnwindSafe(|| fut.as_mut().poll(&mut ctx))) {
        Ok(_) => unreachable!(),
        Err(panic) => match panic.downcast::<Sql>() {
            Ok(x) => *x,
            Err(x) => resume_unwind(x),
        },
    }
}

struct MockDb(DBImpl);

/// Statement captured by [`MockDb`]
struct Sql {
    query: String,
    /// The bind parameters formatted using `Debug`
    values: Vec<String>,
}
impl<'a> Executor<'a> for MockDb {
    fn fetch_generic<'val>(self, query: impl Executable<'val>) -> FetchGeneric<'a> {
        let (query, values) = query.into_sql_and_params(self.dialect());
        let values = values.iter().map(|value| format!("{value:?}")).collect();
        panic::panic_any(Sql { query, values })
    }

    fn dialect(&self) -> DBImpl {
        self.0
    }

    fn into_dyn(self) -> DynamicExecutor<'a> {
        unimplemented!()
    }

    fn ensure_transaction(self) -> BoxFuture<'a, Result<MaybeOwnedTransaction<'a>, Error>> {
        unimplemented!()
    }
}
