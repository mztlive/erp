# 后端开发规则

先按下表确定代码归属，再看目标 crate 的 README 和现有入口。函数拆分、命名、导入和注释形式由实现者决定，遵循目标模块的约定。

## 代码落点

| 要实现的逻辑                                   | 放置位置                                                                                                     |
| ---------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| 业务实体、值对象、输入规范化、状态规则和不变式 | 所属领域的 `entity/`                                                                                         |
| 错误类型、具名构造和错误文案模板               | 所属 crate 的 `error.rs`、`errors.rs` 或按业务拆分的错误模块                                                   |
| 单域查询和写入用例                             | 所属领域的 `service/`                                                                                        |
| 集合访问、过滤和分页、索引定义                 | 所属领域的 `repository/` 和 `indexes`。应用只调用公开索引入口                                                |
| 跨域写入、审批后的业务动作、事务编排           | `crates/orchestration/` 下负责该业务的 Process                                                               |
| 跨域查询、报表、工作台投影                     | `crates/read-models/` 下负责该业务查询的 crate                                                               |
| 外域事实或外部能力接口                         | 消费方的 `ports/`。跨域实现在编排层或应用组合层接入，外部协议适配放 `crates/adapters/`                       |
| HTTP 参数提取、路由、响应、错误映射            | 业务接口放 `bin/http/` 对应业务包，公共协议和 HTTP 状态放 `bin/http/core/`，总路由放 `bin/http/src/http/routes/`。复用用例 DTO，数据库访问经业务入口                                      |
| 共享资源、服务装配和进程任务                   | 进程启动放 `application/runtime/`，共享句柄放 `application/core/`。后台消费和调度协议放 `bin/worker/`，运维命令放 `bin/cli/` |
| 共享类型与基础合同、通用技术组件               | 分别放 `crates/foundation/`、`crates/platform/`。ERP 审批政策和工作项归 `erp-workflow`，通用流程计算归 `bpm` |
| API 集成测试用例、夹具和测试驱动               | `tests/integration/`，对应仓库根目录 `docs/api-integration-cases/` 的 CSV |

核心业务域可直接使用 `erp-identity`、`erp-audit`、`erp-notification` 和 `erp-support` 的公开支撑能力。核心业务域之间通过 Port 或显式传入的事实协作。支撑域的依赖方向及审计读写约束见 [Crate 指南](crates/README.md#依赖与接入要求)。ReadModel 可被编排库调用，编排库之间只允许已登记的单向依赖。新增或迁移 crate 时同步更新登记和入口文档。

读模型的业务依赖须直接指向底层 domain。每个读模型负责本用例的跨域投影，禁止依赖其他读模型 crate，禁止通过共享 facts 包或注入其他读模型的实现传递业务事实。该约束覆盖普通、构建和测试依赖及其别名。读模型通过领域公开的读取接口取数，可以组合领域提供的查询片段。集合访问与原始 Mongo 聚合执行归根集合的拥有域。全局授权表禁止注册读模型提供的事实或映射实现。审查装配变更时须按用例核实 Port、函数指针、工厂与授权注册表的实际提供方。架构门禁扫描显式依赖、同文件适配器、嵌套构造及同一装配类型的简单工厂注入，以及读模型直接执行的 Mongo 操作；跨文件转发、宏展开和运行时绑定须按实际调用复核。

业务方法通过具名错误或具名构造报告失败，并传入必要的上下文参数。错误模块维护文案模板和错误转换。校验派生宏要求的字面量随字段声明维护。跨层传播保留错误分类、字段路径和可用的底层错误来源。HTTP 边界负责公开错误码、状态码和重试语义。

应用装配通过拥有方的公开接口构造服务。业务 HTTP 包和 Worker 按实际用例依赖领域、读模型与编排 crate。依赖门禁检查 `erp-app` 与 `erp-http-core` 的公共依赖，以及 `application/` 中的原始 Mongo 操作。

`erp-app` 持有进程共享句柄，`erp-runtime` 在启动时装配授权、审批与外部连接器。HTTP 切片按需构造所用读模型和编排。应用组合层通过领域及编排的类型化入口访问数据，原始 Mongo 查询和聚合由所属业务层执行。`erp-app` 与 `erp-http-core` 的直接依赖受[分层登记](scripts/crate-layers.json)约束。

应用启动、配置和 CLI 用法见 [后端 README](README.md) 与 [服务端 README](bin/http/README.md)。

## 授权和事务

- 公共权限定义归 `erp-permissions`，权限判断归 `erp-identity`，Facts 与 Mapping 由 `erp_auth_wiring::build` 装配。管理端路由统一做 JWT 认证，`permission_route` 只登记目录元数据。受保护用例通过共享 `AuthorizationService` 执行 `require` 或 `query`，查询结果交付前复验凭证。HTTP 可通过 `has_permission` 判断按钮或可选字段的功能资格，业务用例负责完整授权。见 [授权 API](crates/domains/erp-identity/README.md#业务授权-api) 和 [权限目录](crates/foundation/erp-permissions/README.md)。
- Service 或 Process 为原子写入开启事务，Repository、Port 和业务步骤复用当前 `Executor`。事务内完成决定写入的授权与数据校验。外部 HTTP、S3、通知放在事务外，需要与写入一致时使用 outbox。提交结果未知时由调用方使用原幂等键重试。
- ReadModel 或本域查询用例可建立只读事务来取得一致快照，交付前按用例要求重新读取并复验。同一读取阶段的授权、取数和凭证校验复用原执行器。执行器选择见 [持久化合同](crates/foundation/persistence-core/README.md#读取边界)。
- 变更持久化字段或索引时处理旧数据与迁移回滚。列表、统计和导出共用授权和筛选口径。关键修改和权限拒绝按 [审计合同](docs/audit-logging.md) 记录。

## 验证

在 `backend/` 执行。仅修改文档、注释或配置示例时，只运行 `git diff --check`。日常代码改动检查受影响的 crate，工作区全量检查由 CI 执行。K8s 流水线通过 `RUN_QUALITY_CHECKS` 启用全量检查。

```bash
cargo fmt --all -- --check
cargo clippy -p <crate> --lib --bins --locked -- -D warnings
env -u ERP_TEST_MONGO_URI cargo test -p <crate> --lib --locked
git diff --check
```

库单测覆盖改动的生产行为及相关失败边界，测试模块可随源码内联或拆文件。[API 集成测试](tests/integration/README.md)使用独立工作区与 `libtest-mimic` / `cargo-nextest` 运行器，按需编译并连接多槽位生产路由宿主 `erp-test-host` 与本地隔离 MongoDB 副本集。日常库测试与历史验收规则仍按上述入口执行，禁止恢复工作区内历史 `tests/` 集成目标、使用 `--include-ignored` 跑历史夹具或连接部署环境的数据服务运行测试。

| 改动范围                                                                         | 追加检查                                                                                                                                  |
| -------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| 公开类型、trait 或函数签名                                                       | 对直接下游的库和二进制运行 `cargo check -p <downstream> --lib --bins --locked`                                                            |
| Crate 登记、依赖或跨层数据访问                                                   | `./scripts/check-domain-boundaries.sh`                                                                                                    |
| `bpm` 或 `erp-workflow`                                                          | `./scripts/check-bpm-boundaries.sh`                                                                                                       |
| `erp-permissions`、HTTP 路由、路由说明或展示覆盖、`audit_actions.rs`、权限生成器 | 用 `python3 scripts/generate-permissions.py` 同步 `erp-client/lib/` 中的权限和审计目录生成物，运行 `./scripts/check-permissions-drift.sh` |
