use customer_query::detail::{AccessPort as Port, AccessResult};
use erp_read_sales::order::{Reader as OtherQuery};

struct CustomerAccess;
impl Port for CustomerAccess {
    fn readable(&self) -> AccessResult { self.sales() }
}
impl CustomerAccess {
    fn sales(&self) -> AccessResult { OtherQuery::load() }
}
