use customer_query::detail::AccessPort;
use erp_read_sales::order::OrderView;

struct CustomerAccess { domain: erp_customer::Repository }
impl AccessPort for CustomerAccess {
    fn readable(&self) { self.domain.get(); }
}

fn independent_handler() { OrderView::load(); }

fn combine_at_handler() {
    let customer = customer_query::view::Query::new(db);
    let sales = erp_read_sales::order::Reader::new(db);
    respond(customer.read(), sales.read())
}

struct Wiring;
impl Wiring {
    fn source(&self) -> Arc<dyn DomainPort> { order_flow::command::Source::shared(db) }
    fn command(&self) {
        order_flow::Command::new(customer_query::detail::Reader::new(db), self.source());
    }
    fn read(&self) {
        let _ = self.source();
        customer_query::detail::Reader::new(db);
    }
}
