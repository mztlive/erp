# ERP Rust API 集成测试框架设计

访问控制试点位于 `backend/tests/integration/`。本文定义全量 54 个模块（3,492 条用例）共用的执行架构、契约模型与验收标准。[试点运行说明](../backend/tests/integration/README.md)

## 核心架构原则

1. **编译边界解耦**：被测服务宿主（`erp-server` 的 `erp-test-host` example 目标）与测试用例包（`backend/tests/integration/` 独立 Cargo workspace）完全解耦。修改任意测试用例仅重编轻量客户端（约 1 秒），不触发 `erp-server` 重链接，也不污染生产镜像构建层。
2. **标准测试协议调度**：通过 `libtest-mimic` 将每条 CSV 用例暴露为标准 Rust 测试项（`<module>::<case_id>`），原生接入 `cargo-nextest`（并发控制、慢用例超时、CI 分片、JUnit XML 报告、IDE 运行）并向后兼容原生 `cargo test`。
3. **多槽位毫秒级重置**：单个 `erp-test-host` 进程共享 MongoDB 7 副本集连接池并维护至多 N 个预建索引槽位。首次启用槽位时建立全部领域索引并抓取身份基础数据快照（根角色、预哈希管理员、内建公司）；通过 MongoDB `CommandEvent` 自动记录租约期间实际写入的脏集合，归还时先排空异步任务（`IntegrationApp::drain`），再仅清理脏集合并同步重建全新内存应用实例（清空 `RbacService` 内存快照），消除全库空表扫描与重复 Argon2 计算。
4. **双轨用例承载**：以 `docs/api-integration-cases/*.csv` 为唯一用例目录。常规鉴权、校验与查询契约通过声明式规则表（JSON Pointer 断言 + 模板变量绑定）批量驱动；跨步业务编排、并发冲突及后台 Worker 消费采用类型化 Rust 场景函数实现。

## 统一运行入口

本地与 CI 共用标准 Cargo / Nextest 命令及 `erp-it` 辅助工具（在仓库根或 `backend/tests/integration/` 下执行）：

| 命令 | 行为 |
| --- | --- |
| `cargo nextest run --manifest-path backend/tests/integration/Cargo.toml` | 通过 `.config/nextest.toml` 自动确保常驻宿主就绪，并行执行全部已接入用例 |
| `cargo test --manifest-path backend/tests/integration/Cargo.toml` | 原生 `cargo test` 回退入口（未启动常驻宿主时自动托管一次性宿主并在退出前回收） |
| `cargo test --manifest-path backend/tests/integration/Cargo.toml --test api TC_001` | 单独运行指定用例，适合复现与热循环调试 |
| `cargo test --manifest-path backend/tests/integration/Cargo.toml --test api access_control:: -- --include-ignored` | 模块全量验收（未实现的 `ignored` 用例会显式报错） |
| `cargo run --manifest-path backend/tests/integration/Cargo.toml --bin erp-it -- list --module access_control` | 查看模块 CSV 清单与已注册/待实现统计 |
| `cargo run --manifest-path backend/tests/integration/Cargo.toml --bin erp-it -- host <start\|ensure\|status\|stop>` | 管理本地常驻 MongoDB 副本集与 `erp-test-host` 守护进程 |

## CSV 与 Rust 用例契约

- **目录基线**：保留 CSV 原有 `case_id,title,method,url,payload,expected_status,expected_result` 七列，使用标准 `csv` 解析器严格校验列数、UTF-8、引号转义、HTTP 方法、相对路径与三位状态码。54 份 CSV 共 3,492 条全局唯一 `TC_*` 记录。
- **双向防漂移校验**：每条已实现用例在 `RegisteredCase` 中登记 `id`、`module`、`expected_contract` 与处理器。测试启动前执行 `validate_registry`：若 CSV 行缺失、跨文件移动或 `expected_result` 验收描述变更而未同步更新 Rust 契约，立即报错中止。
- **声明式规则与复杂场景分工**：
  - **声明式用例（`CaseHandler::Declarative`）**：绑定路径/JSON 模板变量（未绑定 `${...}` 在发请求前报错），自动处理匿名或预置管理员登录态，按 RFC 6901 JSON Pointer 校验响应状态、错误码、字段类型及跨字段等价关系；当 `payload` 为空时不附带正文与 `Content-Type`，覆盖认证先于正文提取的边界。
  - **类型化场景（`CaseHandler::Scenario`）**：通过独占 `TestSession` 编排多步前置数据、并发版本冲突、幂等重放或调用宿主控制端点（如驱动 `ResourceGrantRuntime::tick`），对落库副作用与版本演进做精确断言。

### 访问控制代表用例

| 用例 | 承载方式 | 验证行为与断言 |
| --- | --- | --- |
| `TC_001` | Rust `Scenario` | 创建具备 `work_item:manage` 的后台账号，读取初始 `policy_version`，PUT 保存本组织范围后再 GET 回查 `items`、`retired_items`、`businesses` 及递增后的 `policy_version` |
| `TC_002` | Rust `Scenario` | 创建无人员范围查看权限的已登录账号，请求读取管理员范围，断言 HTTP 403、`success=false`、`code=PERMISSION_DENIED` |
| `TC_006` | `Declarative` | 管理员读取 `/admin/org-units`，校验 `units`、`memberships`、`people`、`roles` 数组结构及 `organization_version == version`、非空 `scope_version` |
| `TC_1599` | `Declarative` | 管理员按不存在的 `event_id` 查询 `/admin/audit-events`，断言 `data.total=0`、`data.items=[]` |
| `TC_1646`–`TC_1669` | `Declarative` | 24 条未携带 `Authorization` 与请求体的管理端路由请求，统一断言 HTTP 401、`UNAUTHENTICATED`、`retryable=false`、`data=null` |

## 隔离、常驻指纹与资源回收

1. **槽位级强隔离**：每条测试通过 `POST /__erp_it/leases` 独占一个 `erp_it_<nonce>_<slot>` 数据库与独立的 `IntegrationApp` 实例。无写入用例（如 401/400 早退）归还时 0 次数据库往返；写入用例仅清理 `CommandStartedEvent` 捕获的脏集合并按初始快照恢复基础种子；若检测到 `createIndexes`/`drop`/`collMod` 等结构变更命令，自动标记槽位 `tainted` 并删库重建。
2. **指纹自动对齐**：`erp-it host ensure` 将 `erp-test-host` 可执行文件元数据与 MongoDB 镜像/二进制内容组合计算 SHA-256 指纹。当后端业务代码重编或 MongoDB 配置变更时，自动停止旧宿主并重启新实例，杜绝常驻进程滞后于当前代码。
3. **防泄漏守护**：`Fixture` 为 Docker 容器与原生 `mongod` 绑定管道 EOF 守护子进程（Watchdog），即使测试进程遭遇 `SIGINT`、`SIGTERM` 或 `SIGKILL`，管道关闭也会立即触发 `docker rm --force` 或进程回收；宿主内置租约 TTL 回收机制，防止单条超时被杀的测试锁死槽位池。

## 速度预算与全量扩展路径

| 场景 | 范围 | 工程预算 |
| --- | --- | --- |
| 本地常驻热跑单例 `TC_001` | 1 条实际执行（含 Cargo 增量检查） | ≤ 3 秒 |
| 本地常驻跑完整访问控制模块 | 156 条实际执行 | ≤ 15 秒 |
| 常规 CI 全量执行（含构建缓存或分片） | 3,492 条实际执行 | ≤ 300 秒 |

后续扩展模块时：
- 按业务域在 `backend/tests/integration/src/cases/` 下拆分模块注册文件并汇总至 `ALL_REGISTERED`；
- 外部第三方协议（京东 VOP、蛋糕叔叔、阿里云 OCR、对象存储）在宿主侧对接本地环回 Mock 服务（如 `wiremock`），保留真实适配器、签名与重试逻辑；
- 在 CI 中可通过 `cargo nextest run --profile ci --partition hash:m/n` 横向分片，并由 Jenkins 收集 `.config/nextest.toml` 生成的标准 JUnit XML 报告。
