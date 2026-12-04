fn orders(db: &Database) {
    let rows = db.sales_orders().collection().clone_with_type::<Document>();
    run(rows);
}
