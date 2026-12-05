use mongodb::bson::{Document, doc};

async fn build(db: mongodb::Database) {
    db.collection::<Document>("records")
        .aggregate(vec![doc! { "$match": { "active": true } }])
        .await;
}
