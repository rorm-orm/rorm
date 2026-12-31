use rorm::testing::TestDb;
use rorm_macro::Model;

#[derive(Model)]
pub struct CursedModel {
    #[rorm(id)]
    pub id: i64,

    #[rorm(rename = "MixedCase")]
    pub mixed_case: i64,
}

#[derive(Model, PartialEq, Debug)]
pub struct SingleString {
    #[rorm(primary_key)]
    pub string: String,
}

#[rorm_macro::test]
async fn order_by(db: TestDb) {
    let db = db.prepare((CursedModel,)).await;

    rorm::query(&db, CursedModel)
        .order_asc(CursedModel.mixed_case)
        .all()
        .await
        .unwrap();
}

#[rorm_macro::test]
async fn like(db: TestDb) {
    let db = db.prepare((SingleString,)).await;

    rorm::insert(&db, SingleString)
        .bulk(["Hello World"].map(|x| SingleString {
            string: x.to_string(),
        }))
        .await
        .unwrap();

    let row = rorm::query(&db, SingleString)
        .condition(SingleString.string.like("o W"))
        .optional()
        .await
        .unwrap();
    assert_eq!(row, None);

    let row = rorm::query(&db, SingleString)
        .condition(SingleString.string.like("%o W%"))
        .optional()
        .await
        .unwrap();
    assert_eq!(
        row,
        Some(SingleString {
            string: "Hello World".to_string()
        })
    );

    let row = rorm::query(&db, SingleString)
        .condition(SingleString.string.like("\\%o W\\%"))
        .optional()
        .await
        .unwrap();
    assert_eq!(row, None);
}
