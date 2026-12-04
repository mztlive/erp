# erp-app

持有 Web API 与 Worker 共享的进程状态。由 [erp-runtime](../runtime/README.md)
完成启动校验并注入授权、审批、通知和退货财务端口。外部连接器的就绪状态随启动注入。
各调用方从应用取得共享句柄，并在需要时构造所属领域、读模型或编排用例。

- `state.rs` 持有数据库、配置、对象存储和共享服务。
- `services.rs` 提供身份审计、文件资产、批量任务与业务来源服务。
- `connectors.rs` 定义 HTTP 就绪探针使用的状态。
