# 后端编译性能诊断与分层提速改造方案

本文基于对 `backend/` 工作区（52 个 crate、865,855 行源码）及实际构建产物的取证分析，系统拆解当前后端全量与增量编译缓慢的根因，并在严格兼容现有领域分层门禁与生产镜像（`rust:1.97` stable）的前提下，给出按投入产出比排序的分阶段落地计划（P0–P3）、具体改造清单与量化验收口径。

相关基线文档与工具：

- [后端开发规则](../backend/AGENTS.md)
- [后端 Crate 边界登记表](../backend/scripts/crate-layers.json) 与 [分层校验规则](../backend/scripts/crate_layers.py)
- [增量编译测量脚本](../backend/scripts/measure-incremental.py) 与 [性能评估门禁](../backend/scripts/evaluate-domain-performance.py)
- [生产构建镜像定义](../deploy/jenkins/Dockerfile.web-api)

---

## 1. 背景与现状取证诊断

### 1.1 硬件基线与外置盘 I/O 排查

- **本机环境**：Apple M4 Pro（12 核 CPU / 24 GB 内存），`rustc 1.99.1`（LLVM 23.1.1，`stable-aarch64-apple-darwin`）。
- **构建目录现状**：因内置磁盘剩余空间不足（约 `9.5 GiB`），本机 `~/.cargo/config.toml` 将全局 `target-dir` 指向外置 APFS 固态盘 `/Volumes/Kingston/rust-build-target`。
- **排除磁盘 I/O 假嫌疑**：实测 `/Volumes/Kingston` 顺序写入吞吐达 **3028.5 MB/s**（内置盘 3206.5 MB/s），300 个 16 KB 小目标文件创建写入耗时 **17.9 ms**（内置盘 27.0 ms），300 次硬链接耗时 **77.9 ms** 且原生支持 APFS 硬链接。**外置盘 I/O 并非编译缓慢的原因**。

### 1.2 全量构建时间线与产物反常膨胀

从 `debug/.fingerprint/*/invoked.timestamp` 与产物时间戳还原最近一次完整构建（总编译单元 **557 个**，总墙钟耗时 **358.4s ≈ 6 分钟**），耗时最长的编译单元如下：

| 排名 | 编译单元 | 类型 | 单包墙钟耗时 | 产物 `.rlib` / 二进制体积 | 备注 |
| ---: | --- | --- | ---: | ---: | --- |
| 1 | `erp-server` (`lib`) | 工作区应用库 | **72.16s** | **404.13 MB** (`.rmeta` 24.2 MB) | 所有上游完成后**末尾纯串行卡死** |
| — | `erp-server` (`bin web-api`) | 二进制链接 | **5.13s** | **575.42 MB** | 含 **941,940 个符号**、`219 MB` 纯指令 |
| 2 | `aws-sdk-s3` | 第三方依赖 | **70.43s** | 66.27 MB (`.rmeta` 39.8 MB) | `opt-level = 2`，仅 `storage` 引用 |
| 3 | `mongodb` | 第三方依赖 | **64.18s** | 35.66 MB (`.rmeta` 21.4 MB) | `opt-level = 2` |
| 4 | `rig-core` (+ `rig-agent`) | 第三方依赖 | **55.26s** (+16.7s) | 57.31 MB (`.rmeta` 40.9 MB) | `opt-level = 2`，仅合同识别适配器引用 |
| 5 | `erp-read-models` | 工作区读模型 | **33.92s** | 123.08 MB (`.rmeta` 32.2 MB) | **108,232 行**，480 个文件 |
| 6 | `erp-supplier-catalog` | 工作区编排库 | **19.25s** | 39.93 MB | 26,205 行 |
| 7 | `lopdf` | 第三方依赖 | **19.11s** | — | `opt-level = 2` |
| 8 | `erp-supply` | 工作区领域库 | **18.72s** | 82.20 MB (`.rmeta` 30.2 MB) | 59,618 行 |
| 9 | `aws-smithy-http-client` | 第三方依赖 | **18.27s** | — | `opt-level = 2` |
| 10 | `erp-data-import` | 工作区编排库 | **16.73s** | 33.07 MB | 27,039 行 |

横向对比工作区内部大 crate，可以直观看到 **`erp-server` 存在严重的单态化代码爆炸**：

| 工作区 Crate | 源码行数 | `.rlib` 体积 | 定义符号总数 (`nm`) | 单位代码符号密度 | 单包耗时 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `erp-workflow` | 63,099 | 47.52 MB | 34,786 | 0.55 符号/行 | 12.80s |
| `erp-supply` | 59,618 | 82.20 MB | 58,996 | 0.99 符号/行 | 18.72s |
| `erp-read-models` | 108,232 | 123.08 MB | 92,968 | 0.86 符号/行 | 33.92s |
| **`erp-server`** | **52,845** | **404.13 MB** | **397,023（全局导出 258,498）** | **7.51 符号/行（13.6 倍）** | **72.16s (+5.13s)** |

---

### 1.3 六大核心根因拆解

#### 根因一（头号瓶颈）：跨库 `pub async fn` 与泛型导致单态化“雪崩式下沉”到 `erp-server`

对 `liberp_server.rlib` 导出的全局符号按类别统计，**真正属于 `erp_server::*` 自身业务函数的符号仅 7,772 个（1.7%）**；其余 **98.3% 均为在 `erp-server` 内首次触发 LLVM 编译的跨库单态化产物**（与上游 50 个 `liberp_*.rlib` 的 v0 规范化符号重叠率仅 **0.3%**，即 **99.7% 在上游根本未编译，全部堆积在 `erp-server` 首次编译**）：

| `liberp_server.rlib` 全局符号分类 | 符号数量 | 典型成因 |
| --- | ---: | --- |
| `Async Future / Closure` 状态机与 `poll` | 88,462 | 上游 2,631 个 `pub async fn` 与 225 处 `#[allow(async_fn_in_trait)]` 在 HTTP 入口首次被 `.await` 并装箱 |
| 标准库 / Core / 迭代器 / HashMap 泛型 | 73,691 | 随上游延迟编译函数体一并在 `erp-server` 展开（23,444 个符号名超 500 字符，最长 4,265 字符） |
| **`bson::de` 反序列化单态化** | **53,430** | `erp-server` 自身 **0 处** `collection::<T>`，全是上游仓储私有投影行（如 `ProposalPage`、`Count`、`VoucherCategoryProfileRevisionRow`）随 `async fn` 延迟到 `erp-server` 编译 |
| **Axum / Tower / Hyper 路由与提取器** | **52,547** | 418+ 条权限路由、801 个 `pub async fn` handler 在单包内组装 `Router<HttpState>` 与 `ErasedIntoRoute` |
| **`serde_json::de` + `serde_urlencoded` + 通用反序列化** | **83,507** | `http::extractor::Json<T>` / `Query<T>` 叠加 `serde_path_to_error` 对所有请求 DTO 逐字段展开 |
| `drop_glue / drop_in_place` 析构胶水 | 36,691 | 巨型嵌套 `Future` 状态机与请求/响应类型的各阶段析构函数 |
| **`serde_json::ser` 响应序列化** | **29,632** | `ApiResponse<T>` 在 handler 返回处首次为所有业务视图 DTO 实例化 JSON 序列化 |
| **`mongodb` 驱动动作与游标泛型** | **27,075** | `persistence_core::mongo_ops` 虽用 `BoxFuture` 擦除了会话游标，但泛型函数 `<T>` 仍随上游未擦除的 `async fn` 落入 `erp-server` |
| `erp_server::*` 自身函数与方法 | **7,772** | 仅占全部全局符号的 **1.7%** |

此外，大体积泛型服务（如 `erp-workflow` 中 1,144 行的 `ApprovalRuntimeService<A>`）在 `erp-server/src/wiring/application.rs` 注入具体类型 `WorkflowAuth` 后，整个审批运行时服务实现被迫在 `erp-server` 内单态化编译。`liberp_server.rlib` 仅归档符号索引表 `__.SYMDEF` 就高达 **85.66 MB**。

#### 根因二：共享 `target-dir` 混用与非标环境变量冲刷增量缓存

现场取证发现 `/Volumes/Kingston/rust-build-target/debug/incremental/` **为空目录（0 字节）**，`liberp_server.rlib` 仅含非增量默认的 16 个 CGU：

- 按 `backend/Cargo.toml`（`incremental = true, debug = "line-tables-only"`）正常构建时，`profile` 指纹哈希为 `11995665991334095906`；
- 而现场全部 557 个单元的 `profile` 指纹均为 `656555795690433346`，经实测复现，该哈希精确对应 **`CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo build`**。
- **严重后果**：任何脚本、验证流程或外部工具只要带 `CARGO_INCREMENTAL=0` 或 `CARGO_PROFILE_DEV_*` 在同一 `target-dir` 执行过一次，不仅当次失去 256-CGU 细粒度增量编译，更会改变全部底层依赖（含 `serde`、`tokio`、`mongodb`、`aws-sdk-s3`）的元数据指纹。开发者随后在终端运行普通 `cargo build` 时，**全量 557 个单元指纹失配，被迫重新经历 6 分钟冷编译**。同时 `~/.cargo/config.toml` 全局共用单一 `target-dir`，跨项目 `[profile.dev]` 差异也会相互污染。

#### 根因三：`backend/.cargo/config.toml` 提速配置被整体注释关闭

在提交 `97f3bd09c` 接入 Blaze 时，`backend/.cargo/config.toml` 原有的本地开发加速项被全部注释，且默认工具链切回 `stable`：

1. **`rustflags = ["-Zthreads=8"]` 未启用**：`rustc` 前端宏展开、类型推导、借用检查与单态化收集退回单线程（历史实测 `89s → 39s`）。
2. **`codegen-backend = "cranelift"` 未启用**：本机虽已安装 `nightly-aarch64-apple-darwin` 与 `rustc-codegen-cranelift` 组件，但工作区 crate 在 `dev` 下仍全部走高耗时的 LLVM 23 后端。
3. **`feature-unification = "workspace"` 未启用**：按 `backend/AGENTS.md` 分别执行 `cargo clippy/test -p <领域库>` 与 `cargo build -p erp-server`（或 IDE `rust-analyzer` 的 `--workspace --all-targets`）时，`tokio`、`axum`、`reqwest`、`syn` 的特性集合不一致，引发依赖树反复重编。
4. **启动脚本双二进制全编**：`scripts/start-dev.sh` 默认每次同时构建 `web-api` 与 `erp-worker` 两个各 575 MB 的二进制，双倍触发系统 `ld` 链接。

#### 根因四：依赖图存在 10.8 万行“超级漏斗”与 14 层串行关键路径

- **关键路径深达 14 层（串行源码累计 404,848 行）**：
  `erp-permissions` → `erp-core` → `application-core` → `erp-identity` (4.3万行) → `erp-workflow` (6.3万行) → **`erp-read-models` (10.8万行)** → `erp-approval-runtime` → `erp-fulfillment-execution` (2.0万行) → `erp-supplier-orders` (2.2万行) → `erp-procure-to-pay` (2.0万行) → `erp-finance-posting` (1.7万行) → `erp-order-to-cash` (1.7万行) → `erp-data-import` (2.7万行) → **`erp-server` (5.3万行)**。
- **`erp-read-models` 单包体量过大且双向耦合**：单 crate 含 **108,232 行源码（480 个文件）**，向上直接依赖 **18 个业务领域库**，向下被 **12 个业务编排库 + `erp-server`** 依赖。**任意一个业务领域修改公开签名，都会必然失效并重检/重编 10.8 万行的 `erp-read-models`，连带下游共失效 36 万～43 万行代码**；若修改 `erp-identity` 或 `persistence-core`，失效面高达 **38～43 个 crate（83.5 万～85.1 万行）**。
- **编排层呈 6 层线性串联**：`erp-data-import` → `erp-order-to-cash` → `erp-finance-posting` → `erp-procure-to-pay` → `erp-supplier-orders` → `erp-fulfillment-execution` 无法在 12 核上并行推进。
- **内联单测占比高**：主要领域库与读模型的 `src/` 内包含 **22%–34%** 的内联测试代码（如 `erp-read-models` 约 2.5 万行、`erp-workflow` 约 1.8 万行、`erp-supply` 约 1.8 万行），常规构建仍需解析其语法树，`cargo test --lib` 时则需整包带测试全量编译与链接。

#### 根因五：第三方依赖 `-O2` 冷编昂贵 + `Cargo.lock` 38 组多版本重复

- `[profile.dev.package."*"] opt-level = 2` 保障了本地登录（`argon2`）与 BSON 编解码运行速度，但一旦缓存失效，`aws-sdk-s3` (70.4s)、`mongodb` (64.2s)、`rig-core` (55.3s)、`lopdf` (19.1s)、`rust_xlsxwriter` (14.7s) 冷编极慢。
- `Cargo.lock` 共 618 个包，存在 **38 组多版本并存**：`syn` (`1.0`/`2.0`/`3.0`)、`darling` (`0.20`/`0.23`)、`rustls` (`0.21`/`0.23`)、`hyper` (`0.14`/`1.9`)、`h2` (`0.3`/`0.4`)、`tower-http` (`0.6`/`0.7`)、`zip` (`2.4`/`9.0`)、`hashbrown`（5 个版本），拖慢构建前 60 秒的过程宏与网络栈编译。

#### 根因六：`apps/erp-server/build.rs` 写入 `OUT_DIR` 缺少内容幂等判断

`apps/erp-server/build.rs` 监听了整个 `src/http/routes` 目录、`erp-permissions/src` 与 `audit_actions.rs`。第 209 行写出前端 `permissions.generated.ts` 时做了内容相等跳过，但第 70–82 行写出 `OUT_DIR/permission_routes.json` 与 `OUT_DIR/permission_references.rs` 时**直接无条件 `fs::write`**。只要触碰任一路由文件（即使仅改函数内部实现或注释），`build.rs` 重跑就会更新 `OUT_DIR` 生成物 mtime，强制触发 `erp-server` 重新编译。

---

## 2. 目标指标与架构红线

### 2.1 阶段性量化目标

| 指标项 | 当前现状 | 阶段 0+1 完成后目标 | 阶段 2+3 完成后目标 |
| --- | ---: | ---: | ---: |
| 缓存保活率（日常 `check`/`build` 切换） | 偶发全盘失效（重编 **~358s**） | **0 次意外全盘重编**（增量目录常驻） | **0 次意外全盘重编** |
| `liberp_server.rlib` 体积 / 全局符号数 | **404.1 MB** / **258,498** | **< 120 MB** / **< 80,000** | **< 60 MB** / **< 40,000** |
| `erp-server` 单包全量代码生成+链接耗时 | **77.3s** (`72.2s + 5.1s`) | **< 22s** | **< 12s** |
| 修改 `erp-server` 单个 handler 增量 `build` | 无增量时 **~77s** | **< 5s** | **< 3s** |
| 修改单一业务领域公开接口后的增量 `check` | 级联重检 36万+ 行（**30s–60s+**） | **< 15s** | **< 6s**（仅重检对应读模型切片） |

### 2.2 目标编译与依赖拓扑

```mermaid
flowchart TD
    subgraph Domains["domains 层（本域内完成 Repository / Entity / BSON 代码生成）"]
        D_Sales["erp-sales"]
        D_Fin["erp-finance"]
        D_Sup["erp-supply"]
        D_Other["其余 17 个领域库"]
    end

    subgraph ReadModels["read-models 层（按业务中心拆分为正交子库，打破 10.8 万行单点漏斗）"]
        RM_Fin["erp-read-finance"]
        RM_Wb["erp-read-workbench"]
        RM_Proc["erp-read-procurement"]
        RM_Sales["erp-read-sales"]
        RM_Other["其余中心读模型"]
    end

    subgraph Orch["orchestration 层（对外入口使用 BoxFuture / dyn Port 阻断状态机与泛型穿透）"]
        O_O2C["erp-order-to-cash"]
        O_P2P["erp-procure-to-pay"]
        O_Fin["erp-finance-posting"]
        O_Rev["erp-reverse-flow"]
        O_Imp["erp-data-import"]
    end

    subgraph App["apps/erp-server（轻量化组合根：仅编译 HTTP 胶水与装配，不再承担全量单态化）"]
        Wiring["wiring/（Arc<dyn Port> 注入，消除巨型泛型服务重编）"]
        Http["http/（提取器非泛型内核 + 分模块 boxed Router）"]
    end

    D_Sales --> RM_Sales
    D_Fin --> RM_Fin
    D_Sup --> RM_Proc
    D_Other --> RM_Wb
    D_Other --> RM_Other

    RM_Sales --> O_O2C
    RM_Fin --> O_Fin
    RM_Proc --> O_P2P
    RM_Other --> O_Rev
    RM_Other --> O_Imp

    O_O2C -->|"BoxFuture 边界"| Http
    O_P2P -->|"BoxFuture 边界"| Http
    O_Fin -->|"BoxFuture 边界"| Http
    O_Rev -->|"BoxFuture 边界"| Http
    O_Imp -->|"BoxFuture 边界"| Http
    Wiring --> Http
```

### 2.3 架构与生产构建红线

| 约束维度 | 红线要求 |
| --- | --- |
| **生产与 Docker 100% 兼容** | `backend/Dockerfile` 与 `deploy/jenkins/Dockerfile.web-api` 使用 `rust:1.97-slim-bookworm`（stable），仅复制 `Cargo.toml`、`Cargo.lock`、`apps`、`config`、`crates`。因此 **`backend/Cargo.toml` 与源码严禁写入仅 nightly 可解析的语法或配置**；nightly / Cranelift / `-Zthreads` 仅允许放在不进入镜像的本地配置层。 |
| **严格遵守分层与边界门禁** | 新增或拆分任何 crate 必须同步登记 `backend/scripts/crate-layers.json`，并通过 `./scripts/check-domain-boundaries.sh --cutover`、`./scripts/check-bpm-boundaries.sh`、`./scripts/check-audit-boundaries.sh`、`./scripts/check-org-data-scope.sh`。 |
| **路由权限与审计目录零漂移** | 路由组织或提取器调整不得破坏 `apps/erp-server/build.rs` 对 `permission_route` 的静态扫描契约，改动后必须通过 `python3 scripts/generate-permissions.py` 与 `./scripts/check-permissions-drift.sh`。 |
| **业务协议与事务语义不变** | `BoxFuture` / `Arc<dyn Port>` 改造必须完整保留 `Executor` 借用生命周期（`'a`）、MongoDB 会话传递、幂等回执及 HTTP JSON 响应信封，不改变任何外部行为。 |

---

## 3. 分阶段改造实施方案

### 阶段 0（P0 · 立竿见影）：缓存防污染、`build.rs` 幂等化与本地开发提速配置

本阶段**零业务代码逻辑改动**，半天内即可落地，优先解决“频繁全盘重编”和“本地工具链退化”两大痛点。

#### 0.1 隔离项目专属 `target-dir` 并固化环境变量规范

1. **拆分外置盘构建目录**：
   - 将 `~/.cargo/config.toml` 中的全局共享目录改为各仓库独立子目录，或在本地环境变量 / 未跟踪配置中为本仓库单独指定 `/Volumes/Kingston/rust-build-target/erp-backend`，避免与其他 Rust 项目的 `[profile.dev]` 互相覆盖指纹。
2. **隔离非标 Profile / 无增量评测构建**：
   - 严禁任何脚本、CI 本地模拟或 AI 辅助工具在默认 `target-dir` 上携带 `CARGO_INCREMENTAL=0`、`CARGO_PROFILE_DEV_*` 或自定义 `RUSTFLAGS` 执行 `cargo check/build/test`；
   - 凡需无增量环境或特殊编译参数（如性能采样、干净校验），必须显式附加 `--target-dir /Volumes/Kingston/rust-build-target/erp-isolated`；
   - 若 IDE `rust-analyzer` 开启了自动 `checkOnSave` 且使用 `--all-targets`，在 `.vscode/settings.json`（或编辑器本地配置）中设置 `"rust-analyzer.cargo.targetDir": true`（使用子目录 `target/rust-analyzer`），防止后台全目标检查与终端 `cargo build -p erp-server` 争抢 `.cargo-lock` 或因 `dev-dependencies` 特性差异互相冲刷缓存。

#### 0.2 修复 `apps/erp-server/build.rs` 的 `OUT_DIR` 幂等写入

- **修改文件**：`backend/apps/erp-server/build.rs`
- **具体动作**：提取统一的 `write_if_changed(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()>` 辅助函数（先 `fs::read` 对比字节完全一致则直接 `Ok(())` 返回），替换第 70–82 行对 `OUT_DIR/permission_routes.json`、`OUT_DIR/permission_references.rs` 以及 `build_policy_catalog::write_policy_catalog` 的无条件 `fs::write`。
- **收益**：修改 `src/http/routes/*.rs` 内部装配细节而不涉及权限常量与路径变动时，不再刷新 `OUT_DIR` 时间戳。

#### 0.3 提供本地可选的快速开发工具链配置与按需单二进制启动

1. **本地 Nightly 加速模板（不破坏 stable 默认可用性）**：
   - 在 `.gitignore` 中忽略 `backend/.cargo/config.local.toml`（或提供显式启用脚本 `backend/scripts/enable-fast-dev.sh` 软链/生成本地未跟踪的 `rust-toolchain.toml` 指向 `nightly`），供本机开发按需启用 `backend/.cargo/config.toml` 中已验证过的四项组合：
     - `feature-unification = "workspace"`（消除 `-p <crate>` 与 `-p erp-server` 之间的依赖重复编译）；
     - `rustflags = ["-Zthreads=8"]`（并行化 `rustc` 前端）；
     - `[profile.dev] codegen-backend = "cranelift"` + `[profile.dev.package."*"] codegen-backend = "llvm"`（业务 crate 走秒级 Cranelift 代码生成，第三方加密/驱动继续走 LLVM `-O2`）。
   - 同时保留日常无产物校验走 `blaze check` 的工作流（`backend/Cargo.toml` 已配置 `[workspace.metadata.blaze]`）。
2. **`scripts/start-dev.sh` 与 `scripts/restart-backend.sh` 按需构建优化**：
   - `scripts/start-dev.sh` 在 `START_API=1` 且 `START_WORKER=0`（Worker 已存活复用）时，仅传入 `--bin web-api`，反之仅传 `--bin erp-worker`，避免无谓链接第二个 575 MB 二进制。

---

### 阶段 1（P1 · 核心治本）：阻断跨 Crate 单态化下沉，拔除 `erp-server` 72s 尾部单点瓶颈

本阶段直接针对 `liberp_server.rlib` 中 **98.3% 跨库下沉符号（404 MB）**，把代码生成工作分散回各上游领域库和编排库——这些库在日常只改 HTTP 或只改单一业务时本来就可以并行编译并命中 `.rlib` 缓存。

#### 1.1 将大体积泛型服务改为 `Arc<dyn Port>` 动态分发

- **问题点**：`erp-workflow` 中的 `ApprovalRuntimeService<A>` 因泛型参数 `A: WorkflowAuthorizationPort`，导致 1,144 行服务及内部全部 `async fn` 状态机无法在 `erp-workflow` 编译，全部推迟到注入 `WorkflowAuth` 的 `erp-server` 编译。
- **改造方案**：
  1. 在 `backend/crates/domains/erp-workflow/src/service/approval/execution/runtime_service.rs` 中，将 `pub(crate) auth: A` 改为与同结构体 `action_port` / `upgrade` / `audit` 一致的 `pub(crate) auth: Arc<dyn WorkflowAuthorizationPort>`，移除结构体上的 `<A>` 泛型参数；
  2. 同步更新 `backend/apps/erp-server/src/wiring/application.rs` 与 `wiring/workflow/` 的构造调用；
  3. 排查工作区其余跨 crate 暴露的泛型 Service / Process 结构体，统一收敛为构造函数接收 `Arc<dyn Port>`（热路径之外的数据库 I/O 业务方法，`vtable` 一次间接跳转开销在纳秒级，对百微秒级网络/MongoDB 请求完全零影响）。

#### 1.2 在编排层与高频领域查询入口引入 `BoxFuture` 编译防火墙

参考 `persistence-core/src/mongo_ops.rs` 已验证有效的模式（曾实测降低 20% 编译耗时），在**跨层调用边界**阻断 `impl Future` 的 MIR 穿透：

1. **编排层（`crates/orchestration/*`）公开用例方法擦除返回 Future**：
   - 对被 `erp-server` 直接 `.await` 的编排层公开入口（如 `erp-order-to-cash`、`erp-procure-to-pay`、`erp-finance-posting`、`erp-reverse-flow`、`erp-data-import`、`erp-supplier-catalog`、`erp-supplier-orders`、`erp-fulfillment-execution`），将公开 `pub async fn` 改为返回 `BoxFuture<'a, Result<T>>`（或通过内部轻量宏 / `#[async_trait]` trait 包装）；
   - **关键编译器效应**：一旦函数体内通过 `Box::pin(async move { ... })` 构造 `Pin<Box<dyn Future>>`，`rustc` **必须在定义该函数的编排 crate / 领域 crate 本地立即完成内部整个 `async` 状态机、下游仓储调用及 `bson::de` / `mongodb` 泛型的单态化与机器码生成**，而不再把 MIR 塞进 `.rmeta` 留给 `erp-server`！
2. **清理高频领域库的 `#[allow(async_fn_in_trait)]` 公开扩展 Trait**：
   - 当前各领域 `repository/` 下有 225 处 `#[allow(async_fn_in_trait)]`（如 `erp-catalog`、`erp-finance`、`erp-sales`、`erp-workflow`）。对仅在本域内部调用的 trait 缩窄可见性为 `pub(crate)`；对需要跨 crate 暴露给 `erp-read-models` 或编排层的 Repository Extension Trait，改为返回 `BoxFuture<'_, Result<...>>` 或使用 `#[async_trait]`，确保私有投影行（如 `VoucherCategoryProfileRevisionRow`、`ProposalPage`、`Count`）的 `bson::de` 反序列化代码 **100% 留在所属领域 `.rlib` 内编译一次并长期缓存**。

#### 1.3 收敛 `erp-server` 内部的提取器、响应信封与路由单态化膨胀

1. **`http/extractor/request.rs` 与 `http/response.rs` 提取非泛型内核**：
   - 在 `Json<T>` 与 `Query<T>` 中，将 HTTP 请求体字节提取、`Content-Type` 检查、错误码映射、`RequestError -> Response` 组装全部放入**非泛型函数**（标注 `#[inline(never)]`），泛型层仅保留最薄的一行 `serde_path_to_error::deserialize` 调用；
   - 在 `ApiResponse<T>::into_response` 中，先调用 `serde_json::to_vec(&self.data)`（或构造 `serde_json::Value`），再交由**非泛型函数**组装统一信封结构、状态码与 HTTP 响应头，避免为数百种 `T` 重复生成整套信封字段序列化与错误处理机器码。
2. **分模块 `Router` 类型擦除与路由分片**：
   - 在 `apps/erp-server/src/http/routes/*.rs` 各业务子路由模块出口（如 `catalog::routes()`、`sales_order::routes()` 等 35+ 个模块），尽早合并并擦除深层嵌套的 `MethodRouter` / Tower Layer 组合类型，减少根路由 `routes::create` 处的巨型类型推导树与析构胶水。

---

### 阶段 2（P2 · 架构减负）：拆分 10.8 万行 `erp-read-models` 漏斗与编排链解耦

完成阶段 0 与阶段 1 后，`erp-server` 尾部瓶颈已被消除；本阶段进一步缩短“修改领域代码 → 下游级联重检/重编”的扇出半径。

#### 2.1 按业务中心拆分 `erp-read-models`（108,232 行 → 多个 1 万～2.5 万行独立读模型库）

当前 `erp-read-models/src/` 内部目录天然按业务中心划分，职责边界清晰：

| 拟拆分子 Crate | 对应现 `erp-read-models/src/` 模块 | 预估行数 | 主要上游领域依赖（大幅收窄） |
| --- | --- | ---: | --- |
| `erp-read-finance` | `finance/`、`cost/` | ~26,000 | `erp-finance`、`erp-sales`、`erp-procurement`、`erp-supply`、`erp-identity` |
| `erp-read-workbench` | `workbench/`、`approval_subject/` | ~19,500 | `erp-workflow`、`bpm`、`erp-identity` 及关联摘要域 |
| `erp-read-procurement` | `purchase_center/`、`supplier_center/`、`supplier_portal/` | ~26,200 | `erp-procurement`、`erp-supplier`、`erp-supply`、`erp-catalog` |
| `erp-read-sales` | `sales_center/`、`sales_timeline/`、`customer_center/`、`customer_quality/` | ~18,000 | `erp-sales`、`erp-customer`、`erp-contract`、`erp-fulfillment` |
| `erp-read-operations` | `returns_center/`、`fulfillment_center/`、`catalog_center/`、`catalog_supply/`、`inventory_center/`、`integration_center/`、`contract_attachment/` | ~18,500 | 对应垂直领域库 |

- **平滑迁移策略**：
  1. 新子 crate 统一放入 `backend/crates/read-models/<name>`，在 `backend/Cargo.toml` 与 `backend/scripts/crate-layers.json` 登记为 `"layer": "read-models"`（`crate_layers.py` 已原生支持多个 `read-models` 层 crate）；
  2. 各编排库（如 `erp-finance-posting`、`erp-order-to-cash`、`erp-procure-to-pay`）改为**仅依赖自身所需的垂直读模型子 crate**，并同步收窄 `crate-layers.json` 中各编排库的 `"dependencies"` 白名单；
  3. **收益**：例如修改 `erp-customer` 或 `erp-contract` 时，不再重编 2.6 万行的财务读模型和 2.6 万行的采购/供应商读模型，下游编排库也仅重检与该领域相关的分支。

#### 2.2 编排层 6 层串行链扁平化

- 梳理 `erp-data-import` → `erp-order-to-cash` → `erp-finance-posting` → `erp-procure-to-pay` → `erp-supplier-orders` → `erp-fulfillment-execution` 之间的跨编排调用：
  - 若仅为复用少量 DTO、纯规则或命令接口，将其下沉至所属领域库的 `dto/` / `ports/`；
  - 若为运行时跨编排触发，改由领域/应用 Port 声明接口、在 `erp-server/src/wiring/` 组合根注入实现，从而将 6 层串行链拆解为可并行的扁平编排层，充分吃满 M4 Pro 的 12 核并行编译能力。

---

### 阶段 3（P3 · 长效治理）：重型依赖按需裁剪、多版本去重与测试组织优化

#### 3.1 重型外部适配器 SDK 的本地开发可选 Feature（按需启用）

- `aws-sdk-s3` + `aws-smithy-*`（合计 **88.7s**）仅被 `crates/platform/storage` 使用；`rig-core` + `rig-agent`（合计 **72.0s**）仅被 `crates/adapters/erp-contract-recognition` 使用。
- 可为 `erp-server` 增加默认开启的生产特性集，同时提供本地纯业务开发 profile/feature（如 `--no-default-features --features local-light`，在未启用真实 S3/AI 识别联调时注入本地文件存储或 FailClosed 识别器替身），使冷缓存构建再省去 **~160s** 的重型第三方编译。

#### 3.2 收敛 `Cargo.lock` 中的 38 组重复版本依赖

- 排查并对齐工作区依赖版本以消除重复编译：
  - `zip`（`2.4.2` vs `rust_xlsxwriter` 依赖的 `9.0.5`）；
  - `roxmltree`（`0.14.1` vs `0.21.1`）；
  - `tower-http` / `hyper` / `h2` / `rustls`（检查 `nacos-sdk`、`opentelemetry-otlp`、`reqwest`、`axum` 之间的 HTTP/TLS 版本跨度，在兼容范围内升级统一）；
  - 定期运行 `cargo tree -d` 审计新增重复包。

#### 3.3 巨型 Crate 内联单测模块治理与编译回归基准

- 对 `src/` 下超过 1,000 行的独立测试文件（如 `erp-identity` 7,086 行、`erp-read-models` 3,552 行、`erp-finance` 3,048 行），确保全部置于明确的 `#[cfg(test)] mod tests;` 文件级条件编译门后（避免非 test 构建解析测试模块文件本身）；
- 利用仓库现有的 `backend/scripts/measure-incremental.py` 在关键重构节点采集 `customer` / `sales` / `finance` 三个探针场景的 `check` 与 `build` 中位数耗时，防止后续演进出现编译性能回退。

---

## 4. 改动范围与各阶段验收口径汇总

| 阶段 | 主要涉及路径 | 验收方式与门禁命令 |
| --- | --- | --- |
| **阶段 0**<br/>缓存隔离、`build.rs` 幂等、本地加速配置 | `backend/apps/erp-server/build.rs`<br/>`scripts/start-dev.sh`<br/>`scripts/restart-backend.sh`<br/>`.gitignore` / 本地未跟踪 Cargo 配置 | 1. 连续两次运行 `cargo build -p erp-server --bin web-api`，确认 `debug/incremental/` 生成各工作区 crate 增量会话目录；<br/>2. `touch backend/apps/erp-server/src/http/routes/returns.rs`（不改路由签名）后构建，验证 `OUT_DIR/permission_references.rs` 的 mtime 不变；<br/>3. 运行 `./scripts/check-permissions-drift.sh` 通过。 |
| **阶段 1**<br/>阻断跨库单态化下沉 & HTTP 提取器瘦身 | `backend/crates/domains/erp-workflow/src/service/approval/execution/runtime_service.rs`<br/>`backend/crates/orchestration/*/src/**`<br/>高频领域 `repository/` 公开扩展 Trait<br/>`backend/apps/erp-server/src/http/{extractor,response,routes}/**`<br/>`backend/apps/erp-server/src/wiring/**` | 1. 对比改造前后 `liberp_server-*.rlib` 体积（目标 `< 120 MB`）与 `xcrun nm -g` 定义符号数（验证 `bson::de` 下沉符号大幅清零、转移至所属领域 `.rlib`）；<br/>2. `cargo build -p erp-server --timings` 验证 `erp-server` 单包耗时降至 `< 22s`；<br/>3. 运行受影响 crate 的 `cargo clippy`、`cargo test --lib` 及 `./scripts/check-domain-boundaries.sh --cutover` 全部通过。 |
| **阶段 2**<br/>`erp-read-models` 拆分与编排层解耦 | `backend/Cargo.toml`<br/>`backend/crates/read-models/*`<br/>`backend/crates/orchestration/*/Cargo.toml`<br/>`backend/scripts/crate-layers.json` | 1. `./scripts/check-domain-boundaries.sh --cutover`、`./scripts/check-bpm-boundaries.sh`、`./scripts/check-audit-boundaries.sh`、`./scripts/check-org-data-scope.sh` 全部零错误；<br/>2. 运行 `python3 backend/scripts/measure-incremental.py` 对比拆分前后 `customer` / `sales` / `finance` 探针增量耗时显著下降。 |
| **阶段 3**<br/>依赖去重与可选化治理 | `backend/Cargo.toml`<br/>`backend/Cargo.lock`<br/>`backend/crates/platform/storage/Cargo.toml`<br/>`backend/crates/adapters/erp-contract-recognition/Cargo.toml` | 1. `cargo tree -d` 重复包组数显著下降；<br/>2. 验证生产 Release 构建命令 `cargo build --locked --release -p erp-server --bin web-api --bin erp-worker` 在 stable 工具链下正常通过。 |
