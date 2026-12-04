use mongodb::Database;

async fn load(db: &Database) {
    let rows = db.collection_with_options::<Row>("records", Default::default());
    let _ = rows.find(Default::default()).await;
}
