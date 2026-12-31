use rorm::and;
use rorm::testing::TestDb;
use rorm_macro::Model;

#[derive(Model)]
pub struct CursedModel {
    #[rorm(id)]
    pub id: i64,

    pub normal_field: i64,

    #[rorm(rename = "MixedCase")]
    pub mixed_case: i64,

    #[rorm(rename = "SELECT")]
    pub keyword: i64,
}

#[derive(Model, PartialEq, Debug)]
pub struct SingleString {
    #[rorm(primary_key)]
    pub string: String,
}

#[rorm_macro::test]
async fn cursed_column_names(db: TestDb) {
    let db = db.prepare((CursedModel,)).await;

    rorm::query(&db, CursedModel)
        .condition(and![
            CursedModel.normal_field.equals(1337),
            CursedModel.mixed_case.equals(1337),
            CursedModel.keyword.equals(1337)
        ])
        .order_asc(CursedModel.normal_field)
        .order_asc(CursedModel.mixed_case)
        .order_asc(CursedModel.keyword)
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
