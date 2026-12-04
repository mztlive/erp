fn build(db: mongodb::Database) {
    DomainService::new(db);
    let hint = "db.collection::<Document>(name).aggregate(pipeline)";
    let chosen = [1, 2, 3].into_iter().find(|value| *value > 1);
}

fn local_collection(db: &domain::Database) {
    let choices = domain::Database::collection(db);
    let _ = choices.into_iter().find(|value| value.enabled());
}

#[cfg(test)]
mod tests {
    use mongodb::bson::doc;

    fn sample() {
        let filter = doc! { "status": "active" };
    }
}
