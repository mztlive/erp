use customer_query::detail::CustomerView;
use erp_read_sales::order::Reader as SalesSource;
fn detail() -> CustomerView { CustomerView::new(db, Arc::new(SalesSource::new(db))) }
