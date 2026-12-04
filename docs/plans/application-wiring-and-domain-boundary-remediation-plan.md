# 应用组合层（`erp-app/wiring`）臃肿治理与领域边界重构根治方案

本文针对 `backend/application/core/src/wiring`（包名 `erp-app`）代码体量失控（**75 个文件、11,624 行**）、职责混杂以及领域隔离规则“一刀切”引发的全工作区胶水代码膨胀与编译漏斗问题，基于源码取证给出**从架构规则、错误底座、职责归属、组合根拓扑到防回潮自动化门禁**的完整根治方案。

关联基线文档与门禁工具：

- [后端开发规则](../../backend/AGENTS.md)
- [后端 Crate 用途与开发导航](../../backend/crates/README.md)
- [审计执行合同](../../backend/docs/audit-logging.md)
- [后端编译性能诊断与分层提速方案](./backend-compile-acceleration-plan.md)
- 门禁脚本：[crate_layers.py](../../backend/scripts/crate_layers.py)、[domain_boundaries.py](../../backend/scripts/domain_boundaries.py)、[audit_boundaries.py](../../backend/scripts/audit_boundaries.py)、[crate-layers.json](../../backend/scripts/crate-layers.json)

---

## 1. 现状取证与五大核心病灶诊断

### 1.1 `erp-app`（`wiring/`）代码体量精确解剖

`backend/application/core/src/lib.rs` 仅有一行 `pub mod wiring;`，即 `wiring/` 就是整个 `erp-app` 的全部实现。当前 **75 个 `.rs` 文件、11,624 行代码**的真实构成如下：

| 代码分类 | 文件数 | 总行数 | 生产代码 | 测试代码 | 实际承载内容 |
| :--- | ---: | ---: | ---: | ---: | :--- |
| **各领域 Port Adapter 与装配入口** | 30 | 4,430 | 2,880 | 1,550 | `Mongo*Facts`、`Mongo*Audit`、1:1 字段与错误搬运、`mod.rs` 工厂函数 |
| **统一授权绑定 (`authorization/`)** | 21 | 2,915 | 2,163 | 752 | Facts/Mapping 装配 + 跨多集合 `$lookup` BSON 管道与动态父单据反查 |
| **应用根与外部连接器 (`application*`)** | 6 | 1,465 | 1,020 | 445 | `Application` 结构体、无状态业务 Process/ReadModel 工厂、京东/蛋糕叔叔装配 |
| **工作流与审批接线 (`workflow/` 等)** | 12 | 1,443 | 1,108 | 335 | 工作项/审批单据沿外键反查真实财务/订单/库存父来源、往来账户核验 |
| **应用边界错误总线 (`errors*`)** | 4 | 718 | 415 | 303 | 20 个领域 + 11 个编排库的 `Error` 穷尽转换、唯一索引冲突文案分发 |
| **独立组合测试文件 (`*_tests.rs`)** | 2 | 653 | 0 | 653 | 供应商与蛋糕叔叔协议组合测试 |
| **合计** | **75** | **11,624** | **7,586** | **4,038** | **测试占 34.7%；真正纯粹的 DI 构造逻辑不足 900 行** |

---

### 1.2 五大根本病因

#### 病因一：领域边界规则“一刀切”教条化，横切支撑底座被当成普通交易域隔离

当前 `domain_boundaries.py`（第 343–344 行）将 20 个领域视为完全扁平的对等集合，规定除 `target == "erp-identity"` 外禁止一切领域间依赖：

- **实际情况**：`erp-audit` 与 `erp-support` 在 `Cargo.toml` 中仅依赖 `foundation`、`platform` 和 `erp-identity`，**本身不依赖任何业务领域**，在编译有向无环图（DAG）中天然处于与 `erp-identity` 同一级的支撑底座层。
- **造成的样板税**：仅仅为了遵守“不直接依赖 `erp-audit` / `erp-support`”的形式规则：
  1. `party`、`customer`、`catalog`、`contract`、`warehouse`、`inventory`、`support` **7 个领域各自重复定义了一套字段完全相同的 `Prepared*Audit` 快照结构体与 `*AuditPort` trait**；
  2. `wiring` 中被迫编写了 7 套 `Mongo*Audit` 实现、1 套转换宏（`wiring/audit_conversion.rs`，271 行），以及散落在上述 7 个 wiring 文件中的 **~750 行复制粘贴的 `prepared_audit_*` 单元测试**；
  3. 商品与供应商为校验文件资产可用性、仓库为计算 HMAC 指纹，又额外衍生出 `MongoCatalogFileAssets`、`MongoSupplierFileAssets`、`SupportFingerprint` 等薄包装 Adapter。
- **冗余防护**：防止业务代码将审计日志当作业务状态读取，已有专门的词法门禁 `audit_boundaries.py` + `audit-boundaries.json` 严格兜底，7 套重复 `*AuditPort` 属于零安全增量的纯样板负担。

#### 病因二：30+ 套同构 `Error` 枚举各自为政，制造海量搬运胶水与编译“超级漏斗”

工作区内 20 个领域库与 15 个编排库几乎各自手写了一份完全同构的 13～15 变体 `pub enum Error`（`Internal`、`NotFound`、`ValidationError`、`InvalidInput`、`BusinessLogicError`、`ConflictError`、`ReceiptDuplicate`、`TransientTransaction`、`Forbidden`、`Unauthenticated`、`Logic`、`OutcomeUnknown`、`RepositoryError` 等），而基础层 `crates/foundation/erp-query-error` 其实已经完整定义了这套标准错误模型。该分裂直接引发两个严重后果：

1. **Adapter 内部寸步难行**：`wiring` 中每一个跨库 Port 实现都必须手写 15 分支的 `map_*_to_*` 函数及配套错误保留单测；
2. **彻底击穿 HTTP 拆包隔离（隐蔽但致命）**：为了实现 `From<$provider::Error>` 和唯一索引冲突文案查询，`erp-app`（`wiring/errors.rs`，611 行）和 `erp-http-core`（`bin/http/core/src/http/errors.rs`，987 行）被迫在各自的 `Cargo.toml` 中**将 20 个领域库 + 11 个编排库全部引为直接依赖**。这意味着即便 HTTP 路由已拆分为 `commerce`、`trade`、`supply`、`approvals`、`platform`、`import` 6 个子 crate，只要修改任意一个编排库（如 `erp-order-to-cash`），仍会穿透 `erp-app` → `erp-http-core` **触发全部 HTTP 子包与 Worker 级联重编**。

#### 病因三：职责错位——“跨域读投影”与“工作流/授权多表反查”滞留在 `wiring`

由于 `domain_boundaries.py` 严格禁止领域 `service/` 写原始 Mongo 查询（`SERVICE_MONGO_RULES`），也禁止 `read-models` 互相依赖，但**未限制 `application/core/src/wiring` 直接访问各域 Repository 或拼装 BSON 管道**，导致大量本该属于 `read-models` 或 `orchestration` 的逻辑顺手堆进了 `wiring`：

- **单域 Service 越界承担展示投影**：例如 `InventoryService` 为在库存列表/详情补齐仓库名、SKU 规格、收货单号、人员姓名，声明了 4 个外域 `*FactsPort`，迫使 `wiring/inventory.rs` + `people.rs` 编写 735 行查库与转换代码；`SupplierService` 为展示主体联系人、地址、税号、银行卡，迫使 `wiring/supplier.rs` 编写 396 行 1:1 结构体字段拷贝；
- **工作项与审批的跨单据溯源**：`wiring/authorization/tasks/detail.rs`（398 行）直接手写了跨 12 张业务集合的 `$lookup` / `$switch` / `$cond` BSON 聚合管道及内存 BSON 求值器；`wiring/workflow/approval_source.rs`（158 行）顺着客户退款/供应商退款一路反查应收应付分录定位授权父单据。这些均是货真价实的**跨域业务查询与工作流编排逻辑**，而非装配代码。

#### 病因四：`erp-app` 与 `erp-runtime` 组合根角色倒挂

观察现有 `application/` 层可以发现，项目其实已经拥有真正的进程启动组合根 `erp-runtime`（`backend/application/runtime`，仅被 `web-api`、`erp-worker`、`cli` 最终二进制依赖，不被任何 `erp-http-*` 子包依赖）：

- `Application` 结构体实际持有的进程级共享状态仅有 **12 个核心句柄**（`db`、`config`、`rbac`、`authorization`、`resource_grants`、`storage`、`sensitive_data`、`approval_runtime_service`、`approval_outbox`、`notifications`、`external_connectors`、`return_finance`）；
- 然而 `impl Application` 上却挂载了数十个**每次调用临时 `new` 的无状态业务工厂方法**（如 `sales_order_read`、`sales_inquiry_process`、`catalog_center`、`demo_master_data_process`、`supplier_api_order_process`、`inventory_adjustment_process`），连带将 `erp-order-to-cash`、`erp-demo-data`、`erp-supplier-orders`、8 个 `erp-read-*` 以及京东/蛋糕叔叔连接器全部拉入 `erp-app/Cargo.toml`（高达 **50 个**工作区依赖）。

#### 病因五：目录平铺混杂、暴露入口双轨制、测试替身混入生产代码

- `wiring/` 根目录下平铺了 30 多个模块，全局错误、组合根结构体、各域 Port Adapter、数据范围访问器、模拟网关混处同一层级；
- 对外暴露既走 `Application` 实例方法，又在 `wiring/mod.rs` 顶层 `pub use` 大量 `scoped_*_service` 自由函数与 `Mongo*` 具体 Adapter 类型；
- `wiring/supplier_fulfillment_gateway.rs`（286 行）将仅供联调/测试模拟的 `sim://` 网关 `SimulatedSupplierGateway` 混在生产装配模块中。

---

## 2. 目标架构与新边界宪章（根治蓝图）

### 2.1 领域分层重构：从“平面一刀切”升级为“两级无环 DAG”

保留核心交易域之间 100% 隔离的防腐红线，将原先无差别的 20 个平铺领域拆分为 **横切支撑底座（`domains/support` 逻辑层）** 与 **核心业务域（`domains/core` 逻辑层）** 两级严格单向 DAG：

```mermaid
flowchart TD
    subgraph Foundation["foundation & platform 层（零业务依赖）"]
        F_Perm["erp-permissions"]
        F_Core["erp-core / entity-core"]
        F_AppCore["application-core / persistence-core"]
        F_Err["erp-error（原 erp-query-error 升级统一标准错误底座）"]
    end

    subgraph SupportDomains["横切支撑域层（允许核心业务域单向依赖，严禁反向依赖核心业务域）"]
        S_Id["L0: erp-identity（身份与统一授权引擎）"]
        S_Audit["L1: erp-audit（统一审计写入与尝试记录；禁业务读）"]
        S_Sup["L1: erp-support / erp-notification（文件资产元数据、通知投递）"]
    end

    subgraph CoreDomains["核心业务域层（16 个领域：彼此 100% 禁止直接互赖）"]
        D_Master["erp-party / customer / supplier / catalog / warehouse / contract"]
        D_Trade["erp-sales / procurement / fulfillment / inventory / finance / returns / supply"]
        D_Ops["erp-workflow / integration / import"]
    end

    subgraph Composition["组合层（按职责正交切分）"]
        RM["crates/read-models/*（唯一跨域只读投影与名称补齐层）"]
        Orch["crates/orchestration/*（跨域写事务、审批运行时单据桥接）"]
    end

    subgraph AppLayer["application 与 bin 层（轻量句柄与启动组装分离）"]
        AppCore["erp-app（轻量共享运行时句柄，仅 ~12 个基础/支撑依赖）"]
        AuthWire["erp-auth-wiring（全局授权 Facts/Mapping 静态注册表）"]
        Runtime["erp-runtime（唯一进程启动组合根：装配授权、连接器、审批分派）"]
        HttpSlices["erp-http-core + 6 个独立 erp-http-* 业务切片 / erp-worker / cli"]
    end

    Foundation --> S_Id
    S_Id --> S_Audit
    S_Id --> S_Sup
    S_Audit --> S_Sup

    SupportDomains --> CoreDomains
    CoreDomains --> RM
    CoreDomains --> Orch
    RM --> Orch

    SupportDomains --> AppCore
    CoreDomains --> AuthWire
    Orch --> AuthWire
    AppCore --> Runtime
    AuthWire --> Runtime
    AppCore --> HttpSlices
    RM --> HttpSlices
    Orch --> HttpSlices
    Runtime -->|"仅在 main 启动时注入"| HttpSlices
```

#### 新旧领域依赖规则对比

| 规则维度 | 现行规则（问题现状） | 根治后新宪章 | 安全性与架构保障 |
| :--- | :--- | :--- | :--- |
| **`erp-identity` 依赖方向** | 允许所有域依赖；禁止反向依赖业务域 | **保持不变**（支撑域 L0） | 无环，共享 `AuthorizationService` |
| **`erp-audit` 依赖方向** | 禁止业务域依赖，逼出 7 套 `*AuditPort` | **归入支撑域 L1**：仅依赖基础层与 `erp-identity`；允许业务域直接调用审计构造与同事务 `persist_log` | `audit_boundaries.py` 继续强制拦截任何业务域读取 `audit_logs` / `audit_attempts` |
| **`erp-support` / `erp-notification`** | 禁止业务域依赖，逼出多套 `FileAssetFactsPort` | **归入支撑域 L1**：允许业务域单向读取 `FileAsset` 元数据与投递通知；纯算法 `content_fingerprint` 下沉 `erp-core`；业务单据存在性反查 Port 留在上层 | 消除无意义的资产元数据搬运，且 L1 内部保持严格单向（`support -> audit -> identity`） |
| **16 个核心业务域之间** | 禁止直接互赖 | **继续 100% 禁止直接互赖**（含 `normal`/`build`/`dev`） | 核心交易边界零退化，跨交易域写走 `orchestration`，跨交易域展示走 `read-models` |
| **错误与唯一索引契约** | 30+ 个 crate 各自重复定义 13 变体 `Error` | 统一收敛至 `foundation` 标准错误底座；领域专有错误在领域出口 `Into` 标准错误 | 彻底消灭 `map_*_to_*` 及 `erp-app` / `erp-http-core` 的 30+ 个错误转换依赖 |

---

### 2.2 `application/` 层 Crate 职责重划矩阵

| Crate 路径与包名 | 根治后的唯一职责 | 允许依赖上限 | 谁依赖它 |
| :--- | :--- | :--- | :--- |
| `application/core` (`erp-app`) | **轻量进程共享运行时句柄（`Application`）**：仅持有 `Database`、`SafeConfig`、`SharedRbacService`、`Arc<AuthorizationService>`、`S3Storage`、`SensitiveDataCodec`、`NotificationService` 及已擦除类型的端口 Trait Object（`ApprovalRuntimePort`、`ExternalConnectorPorts`、`ReturnFinancePort`） | `foundation`、`platform`、`config`、支撑域（`identity`/`audit`/`support`/`notification`）及极窄端口 trait（**严禁依赖 `read-models` 与业务链 `orchestration`**） | `erp-http-core`、`erp-http-*`、`erp-worker`、`cli`、`erp-runtime` |
| `application/auth-wiring` (`erp-auth-wiring`，新建) | **统一授权完整装配器**：汇总各业务域公开的 `AccessFactsPort` 与 `AccessMapping`，产出通过完整启动校验的 `Arc<AuthorizationService>` 与 `ResourceGrantRuntime` | `foundation`、`domains`、必要的授权桥接编排库 | **仅 `erp-runtime` 与授权集成单测**（任何 `erp-http-*` 均不依赖它！） |
| `application/approval-dispatch`（已有） | 审批通过/驳回/取消的领域动作分派表（实现 `ApprovalActionSource`） | 审批涉及的领域与编排库 | **仅 `erp-runtime`** |
| `application/flow` (`erp-flow-wiring`，已有) | 退货财务与逆向履约命令端口接线 | `erp-finance-posting`、`erp-fulfillment-execution`、`erp-reverse-flow` | `erp-runtime`、`erp-http-trade`、`erp-http-commerce` |
| `application/import` (`erp-import-wiring`，已有) | 导入流程与持久化文件任务工厂（HTTP 与 Worker 共用） | `erp-data-import` 及对应读写服务 | `erp-http-import`、`erp-http-commerce`、`erp-worker` |
| `application/supplier-wiring`（新建，或并入 `erp-supplier-orders`） | HTTP 与 Worker 共用的外部供应商连接器协议装配（京东 VOP / 蛋糕叔叔运行时、回调与后台 Worker 构造） | `erp-connector-*`、`erp-supply`、`erp-supplier-catalog`、`erp-supplier-orders` | `erp-runtime`、`erp-http-supply`、`erp-worker` |
| `application/runtime` (`erp-runtime`，已有) | **唯一进程启动引导组合根**：连接 Mongo/S3、调用 `erp-auth-wiring` + `erp-approval-dispatch` + `erp-flow-wiring` + `supplier-wiring` 组装完整 `Application`、校验事务与索引、管理热更新监听与优雅停机 | 上述各 `application/*` 装配包与各域索引入口 | **仅 `erp-server` (`bin`)、`erp-worker` (`bin`)、`cli` (`bin`)** |

---

### 2.3 量化根治目标

| 核心指标 | 当前现状 | 根治完成后目标 | 降幅 / 收益 |
| :--- | ---: | ---: | :--- |
| `backend/application/core` (`erp-app`) 总代码行数 | **11,624 行**（75 文件） | **< 1,000 行**（~8 文件） | **削减 > 90% 代码** |
| `erp-app/Cargo.toml` 工作区内部依赖数 | **50 个 crate** | **≤ 12 个基础/支撑 crate** | 拔除全站第一大编译漏斗 |
| `erp-http-core/Cargo.toml` 业务域/编排依赖数 | **31 个业务/编排 crate** | **≤ 4 个支撑域 crate（业务链编排归零）** | 6 个 `erp-http-*` 子包真正实现独立增量编译 |
| `*AuditPort` / `Prepared*Audit` / `Mongo*Audit` 镜像样板 | **7 套（~2,600 行含单测）** | **0 套** | 100% 根除重复审计胶水与复制粘贴单测 |
| Adapter 手写 `map_*_error` 同构错误匹配函数 | **20+ 处（~1,500 行含单测）** | **0 处** | 标准错误 `?` 零成本自动传播 |
| `application/` 层手写原始 Mongo 聚合 / `$lookup` 管道 | **多处（如 `tasks/detail.rs` 398 行）** | **0 处（门禁强制拦截）** | 查询与投影 100% 归位领域 / 读模型 / 编排层 |

---

## 3. 五阶段落地执行路线图

五个阶段按**“先开底座、再收错误、后迁逻辑、再拆漏斗、最后锁死门禁”**的顺序编排，确保**每一个阶段完成后工作区均可独立编译并通过全部门禁单测**，支持小步提交、零停机演进。

---

### 阶段一（P0 · 破除支撑域教条）：开放支撑底座单向依赖，清零审计与通用支撑镜像胶水

#### 1.1 调整边界门禁脚本与架构文档

1. **修改 `backend/scripts/domain_boundaries.py`**：
   - 将原单一 `BUSINESS_DOMAINS` 拆分为有序集合：
     - `SUPPORT_DOMAINS = {"erp-identity", "erp-audit", "erp-notification", "erp-support"}`
     - `CORE_DOMAINS = BUSINESS_DOMAINS - SUPPORT_DOMAINS`
   - 更新 `forbidden_domain_dependency(source, target)` 为严格分层 DAG 判定：
     - `erp-identity` 禁止依赖任何其他 `BUSINESS_DOMAINS`；
     - `erp-audit`、`erp-notification` 仅允许依赖 `erp-identity`，禁止依赖其他域；
     - `erp-support` 仅允许依赖 `erp-identity`、`erp-audit`，禁止依赖其他域；
     - `CORE_DOMAINS` 允许单向依赖 `SUPPORT_DOMAINS`，**`CORE_DOMAINS` 内部任意两域之间继续禁止一切 `normal` / `build` / `dev` 依赖**。
2. **更新门禁自检夹具 `backend/scripts/domain-boundary-fixtures/`**：
   - 在 `graph_positive.json` 中补充 `erp-catalog -> erp-audit`、`erp-catalog -> erp-support`、`erp-support -> erp-audit` 正向用例；
   - 新增 `graph_negative_support_to_core_domain.json`（拦截如 `erp-audit -> erp-sales`、`erp-support -> erp-contract` 回边），保留 `graph_negative_domain_to_domain.json`（继续拦截 `erp-sales <-> erp-finance`）。
3. **保持 `backend/scripts/audit_boundaries.py` 严防死守**：
   - 继续禁止除 `erp-audit` 展示入口与已登记时间线外的任何 crate 读取 `audit_logs` / `audit_attempts`。
4. **纯函数下沉**：
   - 将 `erp-support::content_fingerprint`（无 I/O 的 HMAC-SHA256 纯函数）下沉至 `erp-core`（或保留在 `erp-support` 由 `erp-warehouse` 直接调用），删除 `SupportFingerprint` 端口与适配器。

#### 1.2 全量下线 7 套审计镜像 Port 与 `FileAsset` 薄包装 Adapter

1. **在 `erp-audit` 提供统一的预制业务审计快照类型** `PreparedBusinessAudit`（直接承载原 `PreparedAudit` 宏的 `resource`、`from_log`、`to_log` 与安全校验逻辑，已在 `audit_conversion.rs` 充分验证）及同事务 `persist_prepared(&Database, &PreparedBusinessAudit, &mut dyn Executor)` 公开函数。
2. **改造 7 个消费领域**（`erp-party`、`erp-customer`、`erp-catalog`、`erp-contract`、`erp-warehouse`、`erp-inventory`、`erp-support`）：
   - 在各自 `Cargo.toml` 加入 `erp-audit = { workspace = true }`（`erp-catalog`、`erp-supplier` 按需加入 `erp-support = { workspace = true }`）；
   - 删除各域内的 `*AuditPort` trait、`Prepared*Audit` 镜像结构体及 `Service::new` 上的 `audit: Arc<dyn *AuditPort>` 参数，内部直接调用 `erp-audit` 构造并在同一 `executor` 上调用 `persist_log`；
   - `erp-catalog` 与 `erp-supplier` 直接使用 `erp-support` 的只读资产查询接口（沿用调用方 `executor`），删除各自域内的 `FileAssetFactsPort` 与 `FileAssetFact` 镜像结构体。
3. **在 `backend/application/core/src/wiring/` 直接删除**：
   - 整文件删除：`wiring/audit_conversion.rs`（271 行）、`wiring/support_audit.rs`（229 行）；
   - 删除 `party.rs`、`customer.rs`、`catalog.rs`、`contract.rs`、`warehouse.rs`、`inventory.rs`、`supplier.rs` 中的 `Mongo*Audit`、`Mongo*FileAssets` 实现及 **7 份重复的 `prepared_audit_*` 测试模块（合计净删 ~1,400+ 行）**。

---

### 阶段二（P0 · 统一错误底座）：收敛标准错误契约，斩断 `erp-app` 与 `erp-http-core` 错误依赖漏斗

#### 2.1 升级 `crates/foundation/erp-query-error` 为全栈标准错误底座

`erp-query-error` 目前已位于 `foundation` 层，且已包含 14 个标准错误变体、`WorkflowErrorCode` 与 `duplicate::message` 索引冲突字典：

1. **补齐唯一差集能力**：
   - 在 `erp-query-error::Error` 中补入 `CommittedResultUnavailable(String)` 变体与 `pub fn command_may_have_committed(&self) -> bool` 方法（原位于 `wiring/errors.rs:58, 220`）；
   - 将 `wiring/errors.rs:195-208` 中散落调用各业务域 `known_duplicate_index_message` 的静态索引名映射统一收口至 `erp-query-error::duplicate` 纯常量字典（并添加单测确保与各域声明的唯一索引名一致，无需反向依赖业务域）。
2. **统一各领域与编排库错误边界**：
   - **无专有错误变体的 crate（约 28 个领域与编排库）**：将各自的 `pub enum Error` 替换为 `pub type Error = erp_query_error::Error;`（原各 crate 的具名错误构造函数通过本包自由函数或扩展 trait 原地保留，业务调用点零改动）；
   - **含领域专有变体的 crate（如 `erp-sales` 的选品错误 `Selection*`）**：保留本域 `pub enum Error`，并在**本域内部**实现 `impl From<crate::Error> for erp_query_error::Error`（方向从 `erp-sales` 指向 `foundation`，上层无需依赖 `erp-sales` 即可接收标准错误）。
3. **清理 `wiring` 与 `erp-http-core`**：
   - 删除 `wiring/` 各模块中全部手写的 `map_svc`、`map_service`、`map_party_to_supplier`、`map_audit_to_*`、`identity_error` 匹配函数；
   - 将 `wiring/errors.rs`（611 行）收敛为对 `erp_query_error::Error` 的薄重导出（及 `erp-audit::AuditFailure` trait 桥接），删除其中 28 个 `from_domain!` 宏调用与巨型测试；
   - 将 `bin/http/core/src/http/errors.rs`（987 行）中针对 30+ 个具体业务/编排 crate 的 `boundary_error!` 转换统一收敛为**单条 `impl From<erp_query_error::Error> for http::Error`**，同步从 `bin/http/core/Cargo.toml` 移除所有不再直接使用的业务领域与编排 crate 依赖（~30 个依赖直接清零）。

---

### 阶段三（P1 · 业务逻辑归位）：清退 `wiring` 中的跨域投影、单据溯源与模拟替身

本阶段遵循一条铁律：**`wiring` 只做“构造对象与连接接口”，严禁在 `wiring` 内编写跨集合查询、BSON 聚合管道或字段投影逻辑。**

#### 3.1 单域 Service 里的“跨域列表/详情名称补齐”归位至 `read-models/*`

审查 `wiring` 中剩余的 `Mongo*Facts` 适配器，按“**写校验留窄 Port，读投影归 ReadModel**”拆分：

| 当前 `wiring` 重型文件 | 保留在领域内的极窄写校验 Port（若有） | 迁移至对应 `crates/read-models/*` 的读投影逻辑 |
| :--- | :--- | :--- |
| `wiring/inventory.rs` (601 行) + `inventory/people.rs` (134 行) | 写库存调整仅需 `warehouse_exists(id)` / 仓库权限检查（`WarehouseAuthorization`） | 库存余额/流水/预占/调整列表补齐仓库编码名称、SKU 名称规格、采购收货单号、人员姓名 → 全部归入 **`erp-read-inventory`** |
| `wiring/supplier.rs` (396 行) | 供应商写操作仅需校验 `PartyId` 存在及状态 | 供应商列表与详情拼装 `erp-party` 法定名称、联系人、地址、税务档案、银行账户脱敏视图 → 全部归入 **`erp-read-supplier`** |
| `wiring/customer.rs` (225 行) + `wiring/contract.rs` (279 行) | 客户/合同创建时校验主体或客户账户有效性 | 客户列表按主体名搜索及详情拼装 → 归入 **`erp-read-customer`** / **`erp-read-contract`** |
| `wiring/catalog_supply_query/mod.rs` (61 行) | — | 商品与供给联合查询直接由 **`erp-read-catalog`** 提供 |

*(注：若业务上确认 `erp-party` 作为往来主数据底座永远是 `erp-customer` / `erp-supplier` 的单向上游，也可选择将 `erp-party` 列入仅允许 `customer`/`supplier` 单向依赖的主数据基座，可直接省去主体存在性窄 Port。)*

#### 3.2 工作流与审批的跨单据溯源逻辑归位至 `erp-approval-runtime`

`crates/orchestration/erp-approval-runtime` 本身就是为连接 `erp-workflow` 与具体业务单据而设立的编排库（其 `Cargo.toml` 已合法依赖 `erp-workflow`、`erp-finance`、`erp-returns`、`erp-sales`、`erp-procurement`、`erp-inventory`、`erp-customer`、`erp-supplier`）：

1. 将 `wiring/workflow/` 下的生产业务溯源模块整体迁入 `erp-approval-runtime`：
   - `approval_source.rs` + `approval_source/parents.rs`（审批管理员沿退款单/冲正单/库存调整单反查可授权父单据）；
   - `order_source.rs`、`object_facts.rs`、`counterparty_accounts.rs`、`task_subject.rs`、`authorization.rs`（`WorkflowAuth` 与 `WorkflowObjectFacts`）。
2. **顺带消除泛型穿透（呼应编译提速方案 1.1）**：
   - 将 `WorkItemService<WorkflowAuth>` 与 `ApprovalRuntimeService<WorkflowAuth>` 上的泛型参数 `<A>` 改为内部持有 `Arc<dyn WorkflowAuthorizationPort>`，使 `erp-app` 仅需保存非泛型的 `Arc<ApprovalRuntimeService>`。

#### 3.3 统一授权绑定拆出独立的 `application/auth-wiring`（`erp-auth-wiring`）

- **单域自身的 `AccessFactsPort` 与 `AccessMapping`**：全部下沉回各自所属业务领域的 `authorization` 子模块（大部分领域如 `procurement`、`inventory`、`sales` 已如此实现；将 `commerce.rs` 中的 `PurchaseHistoryMapping` 等剩余单域实现一并下沉至所属域或 `erp-approval-runtime`）；
- **跨多域聚合的复杂任务/门户授权映射**（如 `authorization/tasks.rs`、`authorization/tasks/detail.rs` 的 12 表 `$lookup` 映射、`authorization/suppliers/material.rs`、`authorization/approvals*`、`authorization/finance*`）连同总装入口 `authorization::build(db, rbac)` 整体迁入新建的 **`backend/application/auth-wiring`** crate；
- **关键收益**：`erp-auth-wiring` 只在进程启动时由 `erp-runtime` 调用一次，产出 `Arc<AuthorizationService>` 注入 `Application`。从此任何业务 HTTP 路由 crate 都与 2,900 行的全局授权绑定表彻底解耦。

#### 3.4 剥离测试模拟网关与独立组合测试

- 将 `wiring/supplier_fulfillment_gateway.rs` 中的 `SimulatedSupplierGateway`（`sim://` 模拟网关）移入 `crates/adapters/` 下的模拟连接器模块（或测试专用模块），生产代码只保留 20 行的 `UnavailableSupplierGateway`；
- 将 `dangaoshushu_composition_tests.rs`（359 行）与 `supplier_composition_tests.rs`（294 行）随供应商连接器接线一并迁入对应的连接器装配包。

---

### 阶段四（P1 · 组合根反转）：剥离 `erp-app` 上帝方法，回归轻量共享内核

完成前三阶段后，对 `backend/application/core`（`erp-app`）实施最终瘦身，理顺 **`erp-app`（运行时共享状态句柄）** 与 **`erp-runtime`（启动期重型组装器）** 的上下游关系：

#### 4.1 `Application` 结构体保留项 vs 移除/下放项

| 原 `Application` 成员 / 方法 | 处理方式 | 目标归属位置 |
| :--- | :--- | :--- |
| `db()`, `config_snapshot()`, `subscribe_config()`, `storage()`, `sensitive_data()`, `rbac()`, `authorization()`, `notifications()`, `approval_runtime_service()`, `approval_outbox_port()`, `external_connector_readiness()`, `return_finance()` | **保留在 `erp-app`** | 真正的进程级共享单例句柄，供所有入口零编译负担读取 |
| `Application::new_with_connectors(...)` | **简化签名保留在 `erp-app`** | 直接接收由 `erp-runtime` 启动时构造好的 `Arc<AuthorizationService>`、`ResourceGrantRuntime`、`Arc<ApprovalRuntimeService>`、`ExternalConnectorPorts` |
| `sales_order_read()`, `sales_change_read()`, `catalog_center()`, `integration_center()`, `customer_profile_read_service()`, `supplier_fulfillment_list_read_service()`, `inventory_adjustment_read()`, `contract_attachments()` | **从 `erp-app` 移除** | 各 `erp-read-*` 提供直接接收 `(db, authorization, ...)` 的公开 `new` 构造器，由实际调用该查询的 `erp-http-<slice>` 直接构造 |
| `sales_inquiry_process()`, `customer_profile_process()`, `supplier_profile_process()`, `inventory_adjustment_process()`, `integration_resolution()` | **从 `erp-app` 移除** | 由各自所属编排库（`erp-order-to-cash`、`erp-master-data`、`erp-fulfillment-execution`）暴露简洁 `new(db, authorization, ...)`，在消费它的 HTTP/Worker 入口直接构造 |
| `demo_master_data_process()` + `application/demo_data.rs` | **从 `erp-app` 移除** | 移入 `erp-http-platform` / `cli`（彻底解除全站对 `erp-demo-data` 的编译依赖） |
| 京东 VOP / 蛋糕叔叔协议实例化（`application/supplier_connectors.rs`）及供应商 API 订单/售后/跟踪/消息 Worker 方法 | **迁入 `application/supplier-wiring`**（或 `erp-runtime` + `erp-supplier-orders`） | `erp-runtime` 启动时装配连接器注册表注入 `Application`；只有 `erp-http-supply` 与 `erp-worker` 按需依赖 `supplier-wiring` |

---

### 阶段五（P2 · 结构重整与防回潮门禁）：清爽目录树与三大自动化护栏

#### 5.1 重整后的 `backend/application/` 目录结构

消除 `core/src/lib.rs` 里单行 `pub mod wiring;` 的套娃结构，废除 `wiring/mod.rs` 顶层混杂暴露：

```text
backend/application/
├── core/                         # erp-app（< 1,000 行，≤ 12 个基础/支撑依赖）
│   ├── Cargo.toml
│   ├── README.md
│   └── src/
│       ├── lib.rs                # 导出 Application, ExternalConnectorPorts, ConnectorMode 等核心类型
│       ├── state.rs              # Application 共享状态结构体与基础访问器
│       ├── connectors.rs         # ExternalConnectorPorts 抽象容器与 FailClosed 默认实现
│       └── services.rs           # 仅保留无外域重依赖的基础/支撑服务便捷获取器（party/file_asset/bulk_job 等）
├── auth-wiring/                  # erp-auth-wiring：统一授权 Facts & Mapping 完整绑定表
├── approval-dispatch/            # erp-approval-dispatch：审批通过/驳回领域动作注册表（已有）
├── flow/                         # erp-flow-wiring：逆向退货与财务端口接线（已有）
├── import/                       # erp-import-wiring：数据导入与文件任务接线（已有）
├── supplier-wiring/              # erp-supplier-wiring：外部供应商连接器协议装配与后台任务入口
├── timeline-access/              # erp-timeline-access：销售时间线审批来源授权绑定（已有）
└── runtime/                      # erp-runtime：唯一进程启动组合根（DB/索引/OTel/组装完整 Application）
```

*(注：为平滑迁移，可在过渡期保留 `pub mod wiring { pub use crate::*; }` 别名，待下游 `bin/` 调用点一次性批量替换后删除。)*

#### 5.2 写入 CI 脚本的三条永久防回潮门禁

在 `backend/scripts/crate_layers.py` 与 `backend/scripts/domain_boundaries.py` 中固化以下自动检查，防止日后代码再次腐化堆积：

1. **门禁一：两级领域 DAG 门禁（`domain_boundaries.py`）**
   - 严格区分 `SUPPORT_DOMAINS`（`identity` / `audit` / `notification` / `support`）与 `CORE_DOMAINS`（16 个核心业务域）；拦截任何 `SUPPORT_DOMAINS -> CORE_DOMAINS` 回边及任何 `CORE_DOMAINS <-> CORE_DOMAINS` 横向依赖。
2. **门禁二：`erp-app` 与 `erp-http-core` 依赖白名单门禁（`crate-layers.json` + `crate_layers.py`）**
   - 像当前约束 `orchestration` 依赖一样，为 `erp-app` 和 `erp-http-core` 开启显式 `"dependencies"` 白名单校验；
   - **硬性规则**：禁止 `erp-app` 和 `erp-http-core` 依赖任何 `"layer": "read-models"`、任何业务链路 `"layer": "orchestration"`（除极窄审批运行时端口如确实需要）以及任何 `"layer": "adapters"` 外部协议库。谁再往 `erp-app` 塞业务 Process 或 ReadModel，`check-domain-boundaries.sh` 立即报错拦截。
3. **门禁三：`application/` 层禁止原始 Mongo 查询与 BSON 聚合管道门禁（`domain_boundaries.py`）**
   - 将现有的 `SERVICE_MONGO_RULES`（禁止 `doc!`、`Bson`、`Document`、`.collection()`、`.aggregate()`、`.find_many()` 等原始数据库与聚合操作）扩展应用到 `backend/application/` 全目录；
   - 强制所有数据查询、外键 `$lookup` 与投影留在拥有集合的 `domains` 或 `read-models` 中，彻底杜绝 `wiring` 再次演变成“法外仓储层”。

---

## 4. 关键系统不变式核对与分阶段验收清单

### 4.1 核心安全与事务不变式核对

| 系统不变式 | 本方案保障机制 |
| :--- | :--- |
| **同事务原子性与 `Executor` 传递** | 业务域直接调用 `erp_audit::execution::persist_log(&self.db, &log, executor)`，沿用原调用方 `&mut dyn Executor`，事务回滚与提交语义与原 `Mongo*Audit` 100% 等价 |
| **禁止从审计表读取业务状态** | `audit_boundaries.py` 与 `audit-boundaries.json` 原封不动保留，任何业务域一旦调用审计查询接口或访问 `audit_logs` 集合立即构建失败 |
| **启动期完整授权失败关闭校验** | `erp-auth-wiring::build` 仍在 `erp-runtime::connect` 启动阶段执行全量 `AuthorizationService::builder` 校验；单元测试可在 `erp-auth-wiring` 内无 I/O 秒级验证完整绑定 |
| **幂等回执与未知提交恢复语义** | `CommittedResultUnavailable`、`OutcomeUnknown`、`ReceiptDuplicate`、`TransientTransaction` 及其 `#[source] persistence_core::Error` 完整保留在 `foundation` 标准错误底座中，跨层零损耗 |
| **Docker 生产镜像（`rust:1.97`）兼容** | 若新增顶层目录或调整 `application/*` 成员，同步核对 `backend/Cargo.toml`、`deploy/jenkins/Dockerfile.web-api` 的 `COPY` 清单（当前已复制整个 `application/`），不使用任何 nightly 专属语法 |

### 4.2 每阶段统一门禁验收命令

每完成一个阶段（或子批次），在 `backend/` 目录下必须全绿通过以下门禁：

```bash
# 1. 格式与代码空白检查
cargo fmt --all -- --check
git diff --check

# 2. 架构分层、领域两级 DAG、BPM 纯度与审计边界门禁
./scripts/check-domain-boundaries.sh
./scripts/check-bpm-boundaries.sh
./scripts/check-audit-boundaries.sh

# 3. 路由权限与审计动作目录漂移检查（阶段一、二涉及错误/审计调整时必跑）
python3 ../scripts/generate-permissions.py
./scripts/check-permissions-drift.sh

# 4. 全工作区静态检查、Clippy 与库内单元测试（无外部 Mongo/S3 依赖）
cargo check --workspace --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
env -u ERP_TEST_MONGO_URI cargo test --workspace --lib --locked
```

---

## 5. 推荐立即可执行的起步动作（Quick Win）

建议直接从 **阶段一（开放 `erp-audit` / `erp-support` 单向依赖 + 清理 7 套审计镜像胶水）** 与 **阶段二（统一 `erp-query-error` 标准错误底座，砍掉 `erp-http-core` / `erp-app` 的 30+ 个错误转换依赖）** 切入：

- 这两步**不改变任何业务流程、接口路由或数据库查询计划**；
- 仅需约 1～2 个开发批次即可直接**净删 ~3,500+ 行无意义的重复胶水与复制粘贴单测**，并立即打通此前“拆 crate”尚未走完的最后一公里，让 6 个 `erp-http-*` 路由包真正获得独立增量编译能力。
