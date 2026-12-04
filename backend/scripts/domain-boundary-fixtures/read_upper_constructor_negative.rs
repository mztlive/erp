use order_flow::facts::Provider;
fn detail() -> customer_query::Detail {
    customer_query::Detail::new(db, Provider::shared(db))
}
