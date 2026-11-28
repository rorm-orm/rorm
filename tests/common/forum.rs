//! Models of a small forum with every kind of relation
//!
//! - `ForeignModel`: [`Thread::author`], [`Post::thread`], [`Comment::post`]
//! - `Option<ForeignModel>`: [`Post::editor`]
//! - `BackRef`: [`Thread::posts`]
//!
//! The primary keys are set explicitly (no `#[rorm(id)]`) to make test data predictable.

use rorm::prelude::*;

#[derive(Model)]
pub struct User {
    #[rorm(primary_key)]
    pub id: i64,

    #[rorm(max_length = 255)]
    pub name: String,
}

#[derive(Model)]
pub struct Thread {
    #[rorm(primary_key)]
    pub id: i64,

    #[rorm(max_length = 255)]
    pub name: String,

    #[rorm(on_delete = "Cascade")]
    pub author: ForeignModel<User>,

    pub posts: BackRef<field!(Post.thread)>,
}

#[derive(Model)]
pub struct Post {
    #[rorm(primary_key)]
    pub id: i64,

    #[rorm(max_length = 255)]
    pub title: String,

    #[rorm(on_delete = "Cascade")]
    pub thread: ForeignModel<Thread>,

    /// The only nullable relation
    #[rorm(on_delete = "SetNull")]
    pub editor: Option<ForeignModel<User>>,
}

#[derive(Model)]
pub struct Comment {
    #[rorm(primary_key)]
    pub id: i64,

    #[rorm(max_length = 255)]
    pub text: String,

    #[rorm(on_delete = "Cascade")]
    pub post: ForeignModel<Post>,
}
