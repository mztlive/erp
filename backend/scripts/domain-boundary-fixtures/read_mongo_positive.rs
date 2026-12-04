use persistence_core::aggregate::IdVersion;
fn version(row: &IdVersion) -> u64 { row.version }
fn order(db: &Database) { db.sales_orders().find_by_id(id, executor); }
#[cfg(test)]
mod tests {
    fn seed(db: Database) { db.collection::<Document>("sales_orders"); }
}
