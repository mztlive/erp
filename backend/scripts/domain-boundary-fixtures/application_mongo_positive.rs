fn build(db: mongodb::Database) {
    DomainService::new(db);
    let hint = "db.collection::<Document>(name).aggregate(pipeline)";
    let chosen = [1, 2, 3].into_iter().find(|value| *value > 1);
}

fn local_collection(db: &domain::Database) {
    let choices = domain::Database::collection(db);
    let _ = choices.into_iter().find(|value| value.enabled());
}

fn config_present(config: &std::path::Path, directory: std::path::PathBuf) -> bool {
    config.exists() && directory.join("config.toml").exists(/* no arguments */)
}

#[cfg(test)]
mod tests {
    use mongodb::bson::doc;

    fn sample() {
        let filter = doc! { "status": "active" };
    }
}
