use customer_query::detail::AccessPort as QueryPort;
use order_flow::expense::Provider as Upper;
struct Expenses;
impl QueryPort for Expenses {
    fn load(&self) { Upper::load(); }
}
