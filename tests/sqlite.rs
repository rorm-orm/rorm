#![cfg(feature = "all-drivers")]

use rorm::fields::traits::FieldType;
use rorm::testing::{e, sqlite_in_memory};
use rorm::Model;
use rorm_db::Executor;

#[tokio::test]
async fn sqlite_decode_untyped_null() {
    let db = sqlite_in_memory(()).await.unwrap();

    let row = db
        .fetch_one("SELECT NULL;".to_string(), Vec::new())
        .await
        .unwrap();
    assert_eq!(row.get::<i32>(0).map_err(e), Err(UNEXPECTED_NULL));
    assert_eq!(row.get::<Option<i32>>(0).map_err(e), Ok(None));
    assert_eq!(i32::decode(&row, 0).map_err(e), Err(UNEXPECTED_NULL));
    assert_eq!(<Option<i32>>::decode(&row, 0).map_err(e), Ok(None));
}

#[tokio::test]
async fn sqlite_decode_typed_null() {
    let db = sqlite_in_memory((Test,)).await.unwrap();

    rorm::insert(&db, Test)
        .single(&Test::default())
        .await
        .unwrap();

    let row = db
        .fetch_one("SELECT value FROM test;".to_string(), Vec::new())
        .await
        .unwrap();
    assert_eq!(row.get::<i32>(0).map_err(e), Err(UNEXPECTED_NULL));
    assert_eq!(row.get::<Option<i32>>(0).map_err(e), Ok(None));
    assert_eq!(i32::decode(&row, 0).map_err(e), Err(UNEXPECTED_NULL));
    assert_eq!(<Option<i32>>::decode(&row, 0).map_err(e), Ok(None));

    #[derive(Model, Default)]
    struct Test {
        #[rorm(primary_key)]
        id: i64,
        value: Option<i32>,
    }
}

#[tokio::test]
async fn sqlite_roundtrip() {
    let db = sqlite_in_memory((Test,)).await.unwrap();

    let original = Test { id: 0, value: None };
    let roundtrip = rorm::insert(&db, Test).single(&original).await.unwrap();
    assert_eq!(roundtrip, original);

    let roundtrip = rorm::query(&db, Test).one().await.unwrap();
    assert_eq!(roundtrip, original);

    #[derive(Model, Debug, Eq, PartialEq)]
    struct Test {
        #[rorm(primary_key)]
        id: i64,
        value: Option<i32>,
    }
}

#[tokio::test]
async fn sqlite_update_keyword_table() {
    let db = sqlite_in_memory((Group,)).await.unwrap();

    rorm::insert(&db, Group)
        .return_nothing()
        .bulk([
            Group {
                id: 1,
                name: "a".to_string(),
            },
            Group {
                id: 2,
                name: "b".to_string(),
            },
        ])
        .await
        .unwrap();

    let affected = rorm::update(&db, Group)
        .set(Group.name, "c".to_string())
        .condition(Group.id.equals(1))
        .await
        .unwrap();
    assert_eq!(affected, 1);

    let mut groups = rorm::query(&db, Group).all().await.unwrap();
    groups.sort_by_key(|group| group.id);
    assert_eq!(
        groups,
        [
            Group {
                id: 1,
                name: "c".to_string(),
            },
            Group {
                id: 2,
                name: "b".to_string(),
            },
        ]
    );

    /// Its table name `group` is an SQL keyword
    #[derive(Model, Debug, Eq, PartialEq)]
    struct Group {
        #[rorm(primary_key)]
        id: i64,
        #[rorm(max_length = 255)]
        name: String,
    }
}

const UNEXPECTED_NULL: &str = "Column Position(0) is `NULL`; try decoding as `Option`";
