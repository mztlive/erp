# erp-http-trade

采购单、采购付款申请、退货、应收应付、成本和财务附件的 HTTP handler 与路由由本库提供。`erp-server` 负责挂载路由。

成本台账、成本分配与销售单附加费用查询由 [erp-read-finance](../../../crates/read-models/erp-read-finance/README.md) 提供。手工成本登记、附加费用登记和冲减由 [erp-finance-posting](../../../crates/orchestration/erp-finance-posting/README.md) 执行。
