use rorm::testing::TestDb;
use rorm_macro::Model;

#[derive(Model)]
pub struct CursedModel {
    #[rorm(id)]
    pub id: i64,

    #[rorm(rename = "MixedCase")]
    pub mixed_case: i64,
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
