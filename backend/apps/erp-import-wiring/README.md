# erp-import-wiring

本 crate 为 HTTP 和 worker 装配商品、客户、供应商、合同、询价与历史数据的导入流程，以及文件任务和个人任务中心。它从 [erp-app](../erp-app/README.md) 取得共享授权、存储和领域服务，把这些依赖传给 [erp-data-import](../../crates/orchestration/erp-data-import/README.md)。

`src/lib.rs` 提供导入流程工厂。文件任务装配位于 `src/data_transfer/`，其中 `TransferReader` 复用原有授权查询。HTTP handler 调用 `http_error`，以共享 HTTP 响应合同呈现导入错误。账号与供应商门户共用的文件任务 handler 位于 [src/http/data_transfer.rs](src/http/data_transfer.rs)。
