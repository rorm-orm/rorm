//! Multi-column fields executed against real databases
//!
//! Every async test runs once per database (`sqlite::<test>` and `postgres::<test>`).

use std::fmt::Debug;

use rorm::fields::proxy::FieldProxy;
use rorm::fields::proxy::FieldProxyImpl;
use rorm::fields::types::ForeignModel;
use rorm::fields::types::ForeignModelByField;
use rorm::internal::field::Field;
use rorm::model::Identifiable;
use rorm::testing::e;
use rorm::testing::TestDb;
use rorm::FieldType;
use rorm::Model;
use rorm_db::Database;
use rorm_db::Executor;

#[derive(Model, PartialEq, Debug)]
#[rorm(experimental_generics)]
struct Object<T: FieldType> {
    #[rorm(primary_key)]
    id: i64,
    field: T,
}

#[derive(FieldType, PartialEq, Debug)]
#[rorm(experimental)]
struct BasicMcf {
    int: i32,
    string: String,
    option: Option<f32>,
}

#[derive(FieldType, PartialEq, Debug)]
#[rorm(experimental)]
struct McfAllOpt {
    int: Option<i32>,
    string: Option<String>,
    float: Option<f32>,
}

#[derive(Model, PartialEq, Debug)]
struct Owner {
    #[rorm(primary_key)]
    id: i64,

    #[rorm(max_length = 255)]
    name: String,
}

#[derive(FieldType, PartialEq, Debug)]
#[rorm(experimental)]
struct McfWithForeignModel {
    #[rorm(on_delete = "Cascade")]
    owner: ForeignModel<Owner>,
    int: i32,
}

#[rorm_macro::test]
async fn round_trip_basic_mcf(db: TestDb) {
    let db = db.prepare((Object::<BasicMcf>,)).await;

    round_trip(
        &db,
        Object {
            id: 2,
            field: BasicMcf {
                int: 3,
                string: "4".to_string(),
                option: None,
            },
        },
    )
    .await;
}

#[rorm_macro::test]
async fn round_trip_opt_basic_mcf(db: TestDb) {
    let db = db.prepare((Object::<Option<BasicMcf>>,)).await;

    round_trip(
        &db,
        Object {
            id: 2,
            field: Some(BasicMcf {
                int: 3,
                string: "4".to_string(),
                option: None,
            }),
        },
    )
    .await;

    round_trip(
        &db,
        Object {
            id: 3,
            field: None::<BasicMcf>,
        },
    )
    .await;
}

#[rorm_macro::test]
async fn round_trip_mcf_all_opt(db: TestDb) {
    let db = db.prepare((Object::<McfAllOpt>,)).await;

    round_trip(
        &db,
        Object {
            id: 2,
            field: McfAllOpt {
                int: Some(3),
                string: Some("4".to_string()),
                float: Some(5.0),
            },
        },
    )
    .await;

    round_trip(
        &db,
        Object {
            id: 3,
            field: McfAllOpt {
                int: None,
                string: Some("4".to_string()),
                float: Some(5.0),
            },
        },
    )
    .await;

    round_trip(
        &db,
        Object {
            id: 4,
            field: McfAllOpt {
                int: Some(7),
                string: None,
                float: None,
            },
        },
    )
    .await;

    round_trip(
        &db,
        Object {
            id: 5,
            field: McfAllOpt {
                int: None,
                string: None,
                float: None,
            },
        },
    )
    .await;
}

#[rorm_macro::test]
async fn round_trip_opt_mcf_all_opt(db: TestDb) {
    let db = db.prepare((Object::<Option<McfAllOpt>>,)).await;

    round_trip(
        &db,
        Object {
            id: 2,
            field: Some(McfAllOpt {
                int: Some(3),
                string: Some("4".to_string()),
                float: Some(5.0),
            }),
        },
    )
    .await;

    round_trip(
        &db,
        Object {
            id: 3,
            field: Some(McfAllOpt {
                int: None,
                string: Some("4".to_string()),
                float: Some(5.0),
            }),
        },
    )
    .await;

    round_trip(
        &db,
        Object {
            id: 4,
            field: Some(McfAllOpt {
                int: Some(7),
                string: None,
                float: None,
            }),
        },
    )
    .await;

    round_trip(
        &db,
        Object {
            id: 5,
            field: None::<McfAllOpt>,
        },
    )
    .await;
}

#[rorm_macro::test]
async fn round_trip_mcf_with_foreign_model(db: TestDb) {
    let db = db.prepare((Owner, Object::<McfWithForeignModel>)).await;

    insert_owners(&db).await;

    round_trip(
        &db,
        Object {
            id: 2,
            field: McfWithForeignModel {
                owner: ForeignModelByField(1),
                int: 3,
            },
        },
    )
    .await;
}

#[rorm_macro::test]
async fn decode_mixed_null_opt_mcf(db: TestDb) {
    let db = db.prepare(()).await;

    let row = db
        .fetch_one("SELECT NULL, NULL, NULL;".to_owned(), Vec::new())
        .await
        .unwrap();
    assert_eq!(<Option<BasicMcf>>::decode(&row, 0).map_err(e), Ok(None));

    let row = db
        .fetch_one("SELECT 1337, 'hello world', NULL;".to_owned(), Vec::new())
        .await
        .unwrap();
    assert_eq!(
        <Option<BasicMcf>>::decode(&row, 0).map_err(e),
        Ok(Some(BasicMcf {
            int: 1337,
            string: "hello world".to_string(),
            option: None,
        }))
    );

    let row = db
        .fetch_one("SELECT 1337, NULL, NULL;".to_owned(), Vec::new())
        .await
        .unwrap();
    assert_eq!(
        <Option<BasicMcf>>::decode(&row, 0).map_err(e),
        Err("Couldn't decode column Position(1): Inconsistent database: Mixed NULLs in an optional MCF")
    );

    let row = db
        .fetch_one("SELECT NULL, 'hello world', NULL;".to_owned(), Vec::new())
        .await
        .unwrap();
    assert_eq!(
        <Option<BasicMcf>>::decode(&row, 0).map_err(e),
        Err("Couldn't decode column Position(0): Inconsistent database: Mixed NULLs in an optional MCF")
    );
}

#[rorm_macro::test]
async fn condition_through_foreign_model_in_mcf(db: TestDb) {
    let db = db.prepare((Owner, Object::<McfWithForeignModel>)).await;

    insert_owners(&db).await;
    insert_owned_objects(&db).await;

    let ids = rorm::query(&db, Object::<McfWithForeignModel>.id)
        .condition(
            Object::<McfWithForeignModel>
                .field
                .owner
                .name
                .equals("alice"),
        )
        .order_asc(Object::<McfWithForeignModel>.id)
        .all()
        .await
        .unwrap();
    assert_eq!(ids, [1, 3]);
}

#[rorm_macro::test]
async fn on_delete_cascade_through_mcf(db: TestDb) {
    let db = db.prepare((Owner, Object::<McfWithForeignModel>)).await;

    insert_owners(&db).await;
    insert_owned_objects(&db).await;

    let deleted = rorm::delete(&db, Owner)
        .condition(Owner.name.equals("alice"))
        .await
        .unwrap();
    assert_eq!(deleted, 1);

    let ids = rorm::query(&db, Object::<McfWithForeignModel>.id)
        .order_asc(Object::<McfWithForeignModel>.id)
        .all()
        .await
        .unwrap();
    assert_eq!(ids, [2]);
}

/// Inserts the owners `1: alice` and `2: bob`
async fn insert_owners(db: &Database) {
    let owner = |id, name: &str| Owner {
        id,
        name: name.to_string(),
    };
    rorm::insert(db, Owner)
        .return_nothing()
        .bulk([owner(1, "alice"), owner(2, "bob")])
        .await
        .unwrap();
}

/// Inserts the objects `1` and `3` owned by alice and `2` owned by bob
async fn insert_owned_objects(db: &Database) {
    let object = |id, owner| Object {
        id,
        field: McfWithForeignModel {
            owner: ForeignModelByField(owner),
            int: 0,
        },
    };
    rorm::insert(db, Object::<McfWithForeignModel>)
        .return_nothing()
        .bulk([object(1, 1), object(2, 2), object(3, 1)])
        .await
        .unwrap();
}

async fn round_trip<T>(db: &Database, original: Object<T>)
where
    T: FieldType,
    T: Debug + PartialEq,
{
    assert_eq!(
        Ok(&original),
        rorm::insert(db, Object::<T>)
            .single(&original)
            .await
            .map_err(e)
            .as_ref(),
        "INSERT RETURNING did not yield the original model"
    );

    assert_eq!(
        Ok(&original),
        rorm::query(db, Object::<T>)
            .condition(original.as_condition())
            .one()
            .await
            .map_err(e)
            .as_ref(),
        "SELECT with primary key did not yield the original model"
    );
}

#[test]
fn naming() {
    #[derive(Model)]
    struct M {
        #[rorm(id)]
        id: i64,
        f1: F1,
        i1: i32,
    }
    #[derive(FieldType)]
    #[rorm(experimental)]
    struct F1 {
        f2: F2,
        i2: i32,
    }
    #[derive(FieldType)]
    #[rorm(experimental)]
    struct F2 {
        f3: F3,
        i3: i32,
    }
    #[derive(FieldType)]
    #[rorm(experimental)]
    struct F3 {
        f4: F4,
        i4: i32,
    }
    #[derive(FieldType)]
    #[rorm(experimental)]
    struct F4 {
        f5: i32,
        i5: i32,
    }

    assert_eq!(column(M.f1), "f1_f2_f3_f4_f5");
    assert_eq!(column(M.f1.f2), "f1_f2_f3_f4_f5");
    assert_eq!(column(M.f1.f2.f3), "f1_f2_f3_f4_f5");
    assert_eq!(column(M.f1.f2.f3.f4), "f1_f2_f3_f4_f5");
    assert_eq!(column(M.f1.f2.f3.f4.f5), "f1_f2_f3_f4_f5");

    assert_eq!(name(M.f1), "f1");
    assert_eq!(name(M.f1.f2), "f1_f2");
    assert_eq!(name(M.f1.f2.f3), "f1_f2_f3");
    assert_eq!(name(M.f1.f2.f3.f4), "f1_f2_f3_f4");
    assert_eq!(name(M.f1.f2.f3.f4.f5), "f1_f2_f3_f4_f5");

    assert_eq!(
        columns(M.f1),
        &[
            "f1_f2_f3_f4_f5",
            "f1_f2_f3_f4_i5",
            "f1_f2_f3_i4",
            "f1_f2_i3",
            "f1_i2"
        ]
    );
    assert_eq!(
        columns(M.f1.f2),
        &[
            "f1_f2_f3_f4_f5",
            "f1_f2_f3_f4_i5",
            "f1_f2_f3_i4",
            "f1_f2_i3"
        ]
    );
    assert_eq!(
        columns(M.f1.f2.f3),
        &["f1_f2_f3_f4_f5", "f1_f2_f3_f4_i5", "f1_f2_f3_i4"]
    );
    assert_eq!(
        columns(M.f1.f2.f3.f4),
        &["f1_f2_f3_f4_f5", "f1_f2_f3_f4_i5"]
    );
    assert_eq!(columns(M.f1.f2.f3.f4.f5), &["f1_f2_f3_f4_f5"]);

    fn name<T: FieldProxyImpl>(_: FieldProxy<T>) -> String {
        <T::Field as Field>::NAME.to_string()
    }
    fn column<T: FieldProxyImpl>(_: FieldProxy<T>) -> String {
        <T::Field as Field>::EFFECTIVE_NAMES
            .into_iter()
            .next()
            .unwrap()
            .to_string()
    }
    fn columns<T: FieldProxyImpl>(_: FieldProxy<T>) -> Vec<&'static str> {
        <T::Field as Field>::EFFECTIVE_NAMES
            .into_iter()
            .map(|x| &*x.to_string().leak())
            .collect()
    }
}
