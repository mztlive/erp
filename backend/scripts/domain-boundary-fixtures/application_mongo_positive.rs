fn build(db: mongodb::Database) {
    DomainService::new(db);
    let hint = "db.collection::<Document>(name).aggregate(pipeline)";
}

#[cfg(test)]
mod tests {
    use mongodb::bson::doc;

    fn sample() {
        let filter = doc! { "status": "active" };
    }
}
