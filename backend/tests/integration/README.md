# ERP Rust API 集成测试试点

本目录是独立的 Cargo workspace（`erp-it`），承载 ERP API 集成测试的 CSV 目录解析、声明式规则引擎、类型化 Rust 场景与本地夹具监督器；被测应用通过 `erp-server` 的多槽位宿主目标 `erp-test-host` 提供进程内生产路由与毫秒级脏集合重置。

测试入口按 [CSV 目录](../../../docs/api-integration-cases) 中的用例编号运行。具备完整夹具和断言的用例以独立场景或 HTTP 契约执行。仅能检查请求和部分响应的用例报告 `CSV_PARTIAL`，需要额外数据、角色或依赖配置的用例报告 `CSV_BLOCKED`，两类均计入未完成。

## 快速运行

从仓库根目录运行，需要 Rust 1.97+、Cargo 与 Docker（或设置 `ERP_IT_MONGO_BIN_DIR` 指向本地 `mongod`/`mongosh`）。首次运行会自动拉取锁定的 MongoDB 7 镜像并编译 `erp-test-host`。

### 推荐方式：`cargo-nextest`

仓库已在 [.config/nextest.toml](.config/nextest.toml) 配置 `setup-scripts`，执行 `cargo nextest run` 时会自动确保常驻宿主就绪并复用预建索引槽位：

```sh
# 并行执行全部已接入用例
cargo nextest run --locked --manifest-path backend/tests/integration/Cargo.toml

# 仅执行单条用例（如 TC_001）
cargo nextest run --locked --manifest-path backend/tests/integration/Cargo.toml -E 'test(/TC_001/)'

# CI 模式（在 target/nextest/ci/junit.xml 生成 JUnit 报告）
cargo nextest run --profile ci --locked --manifest-path backend/tests/integration/Cargo.toml

# 用完后按需停止常驻宿主（默认空闲 15 分钟也会自动退出）
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml --bin erp-it -- host stop
```

### 零额外工具方式：原生 `cargo test`

未安装 `cargo-nextest` 时可直接运行 `cargo test`：

```sh
# 一次性托管模式：未启动常驻宿主时自动拉起 MongoDB 与宿主，跑完立即销毁容器
cargo test --locked --manifest-path backend/tests/integration/Cargo.toml

# Worker 调度 API 使用独立的 Worker 路由和调度收据夹具
cargo test --locked --manifest-path backend/Cargo.toml -p erp-worker --lib scheduler_cases

# 热循环模式：先启动常驻宿主，随后反复修改或单跑测试（无需重编 erp-server）
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml --bin erp-it -- host start
cargo test --locked --manifest-path backend/tests/integration/Cargo.toml --test api TC_001
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml --bin erp-it -- host stop
```

查看模块中的场景、HTTP 契约和所需夹具：

```sh
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml --bin erp-it -- list --module access_control
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml --bin erp-it -- host status
```

## 隔离与性能机制

- **编译边界解耦**：`erp-server` 不依赖 `erp-it`。编辑 `backend/tests/integration/` 下的用例只重编轻量测试客户端（约 1 秒），不触发 `erp-server` 重链接，也不影响生产镜像构建层。
- **多槽位脏集合重置**：`erp-test-host` 在同一 MongoDB 7 副本集上按需懒初始化至多 8 个隔离槽位库，首次建索引后抓取根角色、预哈希 `admin` 账号与内建公司快照。通过 MongoDB `CommandEvent` 自动追踪租约期间发生写入的集合：无写入用例归还耗时接近 0ms；写入用例先排空 `IntegrationApp::drain` 异步任务，再仅重置脏集合并同步重建内存 `IntegrationApp`（清空 RBAC 等内存快照）。
- **指纹自动对齐与防泄漏**：`erp-it host ensure` 比对当前 `erp-test-host` 二进制元数据与 MongoDB 夹具指纹，后端代码重编或镜像配置变更时自动重启常驻宿主；容器与原生 `mongod` 均绑定管道 EOF 守护进程，异常信号终止不会残留后台容器。

### 实测基线（2 vCPU / 8 GiB Linux VM，Docker `mongo:7`）

| 场景 | 实测耗时 |
| --- | --- |
| 常驻宿主热跑单条 `TC_001`（`cargo test --test api TC_001`） | ~1.3s |
| 常驻宿主并发跑全部 28 条试点用例（`cargo test --test api`） | ~4.1s |
| `cargo nextest run --profile ci`（含 setup 指纹检查、34 项测试与 JUnit XML） | ~5.2s |
| 无常驻一次性托管全流程（拉起容器 + 建全量索引 + 跑完 34 项测试 + 销毁容器） | ~15.0s |

## 环境变量

| 变量 | 说明 |
| --- | --- |
| `ERP_IT_MONGO_IMAGE` | 覆盖默认 MongoDB 7 镜像，必须带不可变 `@sha256:<64-hex>` 摘要 |
| `ERP_IT_MONGO_BIN_DIR` | 使用本机原生 `mongod` 与 `mongosh` 目录替代 Docker 容器 |
| `ERP_IT_DOCKER_HOST` | 指定本地 Docker Unix socket（默认 `unix:///var/run/docker.sock`） |
| `ERP_IT_SLOTS` | 覆盖 `erp-test-host` 并发槽位数（默认 `clamp(CPU 核数, 2, 8)`） |
| `ERP_IT_STATE_DIR` | 指定常驻宿主状态与日志目录（默认 `backend/target/erp-it`） |

## CI 接入

独立流水线定义在 [Jenkinsfile.integration](../../../Jenkinsfile.integration)，包含格式检查、Clippy 门禁、优先使用 `cargo-nextest --profile ci` 产出 JUnit XML（未安装时自动回退 `cargo test`）以及 `trap` 兜底回收宿主与容器。架构规范详见 [集成测试框架设计](../../../docs/erp-api-integration-test-framework.md)。
