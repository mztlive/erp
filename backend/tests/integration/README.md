# ERP Rust API 集成测试试点

本目录放置 ERP API 集成测试的运行器、用例和数据库夹具。`driver/` 中的执行器由后端的 `integration-test` Cargo 目标构建，在测试进程内调用生产 Router。

当前用 [access_control.csv](../../../docs/api-integration-cases/access_control.csv) 接入 28 条用例。包括 24 条未登录请求、`TC_001` 人员范围、`TC_002` 已登录权限拒绝、`TC_006` 组织树和 `TC_1599` 空审计查询。清单共 156 条。`--pilot` 明确选择已经实现的子集，完整模块运行会为其余 128 条报错。

## 运行

从仓库根目录运行。需要 Rust 1.97、Cargo、Git 和本地 MongoDB 夹具。默认通过 Docker 启动，首次运行会下载锁定的 MongoDB 7 镜像。轻量入口先选择用例，再构建并调用测试执行器。执行器在自身进程内装配生产 Axum Router，通过 Tower `oneshot` 传入请求，走真实认证、授权和业务逻辑。登录请求带入环回连接信息。访问控制用例使用本轮独立的 MongoDB 副本集，修改授权的场景使用独立数据库。每轮在移除数据库夹具后才提交结果。

```sh
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- list --module access_control
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- run --case TC_001 --all
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- run --pilot --all
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- run --pilot
```

默认结果账本位于 `backend/target/erp-it/ledger`。可通过 `ERP_IT_STATE_DIR` 为不同环境指定独立账本。使用 `plan --pilot --explain` 查看每条选择原因。通过记录只在输入内容相同且夹具清理成功后复用。失败、中断和构建或夹具故障涉及的记录在下次运行重新选择。试点对后端业务输入使用保守的共享依赖范围，单独修改 CSV 行只失效对应记录。

`ERP_IT_DOCKER_HOST` 可指定本地 Docker socket。`ERP_IT_MONGO_IMAGE` 可固定为另一份兼容的 MongoDB 7 镜像摘要。也可将 `ERP_IT_MONGO_BIN_DIR` 指向预先安装且兼容本机的 `mongod` 与 `mongosh`。原生可执行文件的内容纳入结果指纹。本地后端构建沿用当前 shell 的 Rust 和 Cargo 构建环境。在已有二进制的情况下也会调用 Cargo 验证目标是否需要重编译。

### 本地热跑复用副本集

在一个终端启动专用副本集，等到出现 `resident fixture ready`。在另一个终端运行用例和停止服务。

```sh
# 终端一
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- mongo serve

# 终端二
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- run --case TC_001 --all --reuse-mongo
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- run --pilot --reuse-mongo
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- mongo stop
```

套件通过私有 Unix socket 取得租约，每次使用新数据库名，仍执行真实索引和身份数据初始化。运行结束后会删除并核对本次数据库，再释放租约并提交结果。服务有活动租约时会拒绝停止。若执行器被强制终止，后续租约也会取得独立的数据库，残留数据随副本集停止清理。

默认控制 socket 路径为 `backend/target/erp-it/mongo/mongo.sock`。如需更短或独立的路径，在两个终端设置相同的 `ERP_IT_MONGO_SOCKET`，父目录需由当前用户独占。常驻模式使用结果账本的 `resident` 子目录。正常停止后保留配置指纹，未变更且上次通过的增量运行仍可返回 0 条。有待跑用例时需要先启动服务。常驻服务启动耗时单独计量，热跑命令仍包含租库、准备、业务编译、用例执行和清理。

常驻模式缩短 WiredTiger 检查点和历史快照保留时间，并更积极地关闭空闲文件句柄，以适应连续创建、删除大量索引的测试负载。需要生产默认历史快照窗口的用例使用一次性副本集。

### 本地热跑复用索引

在 `mongo serve` 就绪后可用 `--reuse-indexes` 启用预建索引库。

```sh
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- run --case TC_001 --all --reuse-indexes
cargo run --locked --manifest-path backend/tests/integration/Cargo.toml -- run --pilot --all --reuse-indexes
```

首次租用会通过生产代码建索引。之后的租约独占一个已经清理的库，每轮重新构造 Router 和身份种子。执行结束后用 `DatabaseReset` 在真实事务中清空应用文档，提交后复核数据，再归还库及其索引。断开或清理失败时隔离该库，由后续租约删除。两个并发执行器只能拿到不同的库。

池的版本来自公共输入和 Cargo 产物，变更后重新建索引并回收旧库。建库、补种子、重置、核验和回收均计入当次执行命令。当前池用于访问控制试点中无需改索引或集合规格的用例。需要验证索引迁移的用例使用每轮新建数据库的模式。可以用 `--reuse-mongo` 做同机对照。

## CI 与计时

在 Jenkins 配置 [独立试点流水线](../../../Jenkinsfile.integration)。默认增量，`FORCE_PILOT` 强制实际执行已接入的用例。账本随分支或 PR 的持久工作区保留。工作区被清理或在其他 Agent 上首次运行时，缺失的结果会重新执行。需要跨 Agent 保持零执行时，为每个 Job 固定持久工作区或接入可信共享账本。流水线归档包含外层墙钟和阶段耗时的日志。

下文实测数据对应提交 `c91735e` 及当时的 `TC_001`（管理员读取自身范围）；现版会创建独立账号、保存范围并回查，耗时须重新测量。

基准从运行上述命令开始计时。首轮安装 Rust 工具链可单独记录。每次运行实际发生的 launcher 构建、业务编译、镜像启动、夹具准备、HTTP 用例和清理都纳入墙钟。全量模块和常规 CI 的验收口径见 [框架设计](../../../docs/erp-api-integration-test-framework.md)。

## 预建索引实测

2026-12-05 在 Linux Cloud 工作区采用原生 MongoDB 7.0.48 和 `/dev/shm`。副本集已就绪，索引复用与每轮建索引在同机交替执行。计时从 `cargo run` 开始，到当轮数据清理并发布结果后退出。

| 入口 | 每轮实际执行 | 五次墙钟（秒） |
| --- | --- | --- |
| `run --case TC_001 --all --reuse-mongo` | 1 条通过 | 3.129、2.920、3.409、3.100、3.001 |
| `run --case TC_001 --all --reuse-indexes` | 1 条通过 | 1.542、1.608、1.817、1.587、1.719 |
| `run --pilot --all --reuse-indexes` | 28 条通过 | 2.139、2.258、2.282、2.476、2.408 |
| `run --pilot --reuse-indexes`，无变更 | 执行 0 条，复用 28 条 | 0.173、0.172、0.181、0.170、0.170 |

单例中位数从 3.100 秒降至 1.608 秒。命中索引库时，应用装配为 0.067–0.070 秒，补种子为 0.158–0.184 秒，事务重置及提交后复核为 0.476–0.575 秒。索引库冷启动初次执行 28 条为 18.423 秒，包含 14.719 秒的 Cargo 构建和新建两套索引。

同时运行两个 `TC_002` 时，两者拿到不同的数据库并通过。另一次故意让 `TC_002` 断言失败，随后用相同的库重跑通过，验证失败时留下的角色和账号也被重置。换索引版本后实测回收旧库并重新建索引。停止副本集后，无变更运行仍执行 0 条。

Docker 上的两轮 28 条也全部通过。第一轮初始化两个库，第二轮两个库均命中并重置，结束后核对容器已移除。

## 常驻 MongoDB 实测

2026-12-05 在 Linux Cloud 工作区，用原生 MongoDB 7.0.48 和 `/dev/shm` 临时目录做同机对照。一次性副本集与常驻模式交替执行，计时从 `cargo run` 开始到数据库清理完成并退出。常驻服务的单次启动到就绪为 1.287 秒，停止和清理为 0.818 秒，这两条命令的时间单独记录。

| 入口 | 每轮实际执行 | 五次墙钟（秒） |
| --- | --- | --- |
| `run --case TC_001 --all` | 1 条通过 | 4.688、3.556、4.530、4.504、4.547 |
| `run --case TC_001 --all --reuse-mongo` | 1 条通过 | 3.151、2.677、3.174、3.003、3.142 |
| `run --pilot --all --reuse-mongo` | 28 条通过 | 4.264、4.157、4.322、4.912、4.395 |
| `run --pilot --reuse-mongo`，无变更 | 执行 0 条，复用 28 条 | 0.153、0.159、0.160、0.168、0.287 |

单例中位数从 4.530 秒降至 3.142 秒，5 次中 1 次达到 3 秒。常驻模式下单例租库耗时 0.002–0.010 秒，应用装配及常规索引初始化为 1.612–1.941 秒，身份种子为 0.165–0.198 秒，删除和核对本轮数据库为 0.095–0.191 秒。下一项可单独评估保留索引的专用数据库重置，当前数据来自每轮新建数据库和索引。

初次压力试验触到本机 16,384 个文件句柄上限。调整 WiredTiger 回收后，同一常驻副本集连续跑了 10 批 28 条用例，每批均通过，批末打开的文件句柄最多 2,456 个。两个同时执行的 `TC_002` 使用各自的数据库并通过。停止服务并清理后，无变更运行仍为 0 条。

Docker 夹具显式请求 16,384 个文件句柄。使用该配置实跑 28 条均通过，并核对了常驻服务停止和容器移除。

## 进程内 Router 实测

2026-12-05 在同一 Linux Cloud 工作区使用 Rust 1.97.0、MongoDB 7.0.48 原生进程和 `TMPDIR=/dev/shm` 测量。每次强制执行重新准备生产 Router、索引、身份数据和隔离数据库。墙钟从 `cargo run` 开始计到测试夹具清理后退出。

| 入口 | 逐次实际执行 | 五次墙钟（秒） |
| --- | --- | --- |
| `run --case TC_001 --all` | 每次 1 条通过 | 5.344、4.698、4.562、4.910、4.914 |
| `run --pilot --all` | 每次 28 条通过 | 6.680、6.575、5.574、5.691、4.682 |
| `run --pilot`，通过基线后无变更 | 每次 0 条执行，复用 28 条 | 0.414、0.424、0.404、0.395、0.404 |

单例仍超过 3 秒。每轮保留了真实 MongoDB 副本集和生产应用索引初始化。28 条试点现在共用一个副本集，修改权限的场景使用单独的数据库。完整访问控制 156 条和常规 CI 全量 3,492 条仍待完整映射后实测。

## 早期 TCP 试点实测

2026-12-05 在 Linux Cloud 工作区实测，CPU 配额为 4 核，内存上限为 16 GiB。使用 Rust 1.97.0、MongoDB 7.0.48 原生进程和 `TMPDIR=/dev/shm`。每次强制执行仍新建并清理本轮真实副本集和 Web API。下列墙钟均由外层 shell 从 `cargo run` 开始计到退出，含 Cargo 检查、启动、准备、请求和清理。

| 入口 | 逐次实际执行 | 五次墙钟（秒） |
| --- | --- | --- |
| `run --case TC_001 --all` | 每次 1 条通过 | 6.683、5.574、4.467、3.838、4.726 |
| `run --pilot --all` | 每次 28 条通过 | 8.500、8.413、6.855、5.966、8.458 |
| `run --pilot`，通过基线后无变更 | 每次 0 条执行，复用 28 条 | 0.429、0.457、0.425、0.398、0.418 |

实测临时修改 `TC_1658` 的预期状态后，增量入口只执行该条，复用 27 条。失败后在输入不变时再次执行该条。恢复 CSV 后该条通过，下一轮恢复为 0 条，原始 CSV 内容校验一致。

当时 Web API 准备用了 1.816–2.459 秒，其中包括应用和索引初始化。工作区首次 `web-api` 构建耗时 512.244 秒，包含依赖取得与编译。
