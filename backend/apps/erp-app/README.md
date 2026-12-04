# erp-app

服务端组合根与 HTTP 协议内核。业务 handler 按域放在 `erp-http-*`，本 crate 只保留装配、提取器和响应信封，便于这些 crate 并行编译。

HTTP 与 worker 共用的导入和文件任务装配见 [erp-import-wiring](../erp-import-wiring/README.md)。
