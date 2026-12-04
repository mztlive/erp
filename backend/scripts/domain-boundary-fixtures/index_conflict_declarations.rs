fn indexes() {
    unique_index("uk_builtin", doc! { "id": 1 });
    partial_unique_index("uk_partial", doc! { "code": 1 }, doc! { "active": true });
    IndexOptions::builder().unique(true).name("uk_options".to_owned()).build();
    IndexOptions::builder().name("uk_renamed".to_owned()).unique(false).build();
    // unique_index("uk_renamed", doc! { "number": 1 });
}

#[cfg(test)]
mod tests {
    fn unused() {
        unique_index("uk_renamed", doc! { "number": 1 });
    }
}
