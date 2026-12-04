# erp-import-wiring

HTTP 和 Worker 通过本包的工厂装配商品、客户、供应商、合同、询价与历史数据导入流程，以及文件任务和个人任务中心。工厂从 [erp-app](../core/README.md) 取得授权、存储和领域服务，注入 [erp-data-import](../../crates/orchestration/erp-data-import/README.md)。

导入流程工厂位于 `src/lib.rs`。文件任务装配位于 `src/data_transfer/`，按任务注入已授权的读取服务、付款流程和资料访问能力。导出快照复核与敏感读取审计归 [erp-data-import](../../crates/orchestration/erp-data-import/src/data_transfer/reads.rs)。文件任务的 HTTP handler 和错误映射归 [erp-http-import](../../bin/http/import/README.md)。
