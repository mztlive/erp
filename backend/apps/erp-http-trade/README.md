# erp-http-trade

销售、采购、履约、财务与主数据商品相关的 HTTP handler。与其他 `erp-http-*` crate 并行编译，路由仍由 `erp-server` 组装。

成本台账、成本分配与销售单附加费用查询由 [erp-read-finance](../../crates/read-models/erp-read-finance/README.md) 提供。手工成本登记、附加费用登记和冲减由 [erp-finance-posting](../../crates/orchestration/erp-finance-posting/README.md) 执行。
