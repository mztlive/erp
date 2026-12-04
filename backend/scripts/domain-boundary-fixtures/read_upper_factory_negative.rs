use customer_query::detail::Query;
struct Wiring;
impl Wiring {
    fn coverage(&self) -> Arc<dyn DomainPort> { order_flow::coverage::Source::shared(&self.db) }
    fn read(&self) -> Query {
        let coverage = self.coverage();
        Query::new(db, self.authorization(), coverage)
    }
}
