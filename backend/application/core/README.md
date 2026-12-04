# erp-app

装配业务服务、统一授权、数据库与外部适配器，供应用入口复用。业务 HTTP 提取器、响应和中间件由 [erp-http-core](../../bin/http/core/README.md) 提供。

`wiring` 负责选择实现、构造服务和绑定消费方 Port。Port 适配器负责调用提供方的公开接口、转换参数和错误，并传递调用方的身份和 `Executor`。

业务状态和资格判断由拥有领域提供，预检与写入复用同一条规则。跨域写入及其事务内步骤归 [业务编排](../../crates/orchestration/)，跨域查询投影归 [读模型](../../crates/read-models/)。
