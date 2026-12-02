# 销售售后接入原采购负责人动态审批与按原采购单自动拆单改造方案（实施交接规格书）

> 本文档为销售售后处理单（`SalesReturnCase`）接入「原采购负责人动态 BPM 审批」与「按原采购单自动拆单」的完整架构设计与多阶段实施交接规格书，同时包含无实物退回采购追偿闭环、审批上下文与查看授权补齐、执行态采购异常退回三项逆向闭环增强。
>
> 后续实施会话 Agent 请先核对下方「总体进度看板」与「已锁定核心口径（D1–D5）」，再严格按各阶段的文件清单、数据结构、不变式、边界校验与验收门禁依次推进。

---

## 总体进度看板

| 阶段 | 核心目标 | 当前状态 | 交接说明 |
| --- | --- | --- | --- |
| **阶段 1：BPM 平台层与动态业务审批人扩展** | 扩展 `bpm` / `erp-workflow` / `erp-approval-runtime` / `erp-read-models`，支持 `DOCUMENT_PROCUREMENT_OWNER`、`AUTO_SKIP` / `FALLBACK_USER` 兜底及跳过事件、发布期/运行期 fail-closed 门禁 | **已完成（全链路单测、真库事务与 E2E 验收通过）** | 不新增 crate 依赖。先完成阶段 2 的来源写入及旧单处理，再启用原采购负责人节点。 |
| **阶段 2：售后单实体扩展、单行溯源与自动拆单** | `SalesReturnCase` 扩展归属与批号字段、`EligibleFulfillmentFactView` 补齐采购来源、实现 `POST /admin/sales-return-cases/batch` 与草稿/提交单一来源不变式 | **已完成（单测与真库事务验收通过）** | 验收时核对整批回滚、并发重放与旧草稿回填。启用原采购负责人节点前须核对采购账号资格。 |
| **阶段 3：三大逆向闭环补齐** | 无实物退回（`NoPhysicalReturn`）采购追偿待办与 `waive-supplier-recovery`、审批简报与审批人只读授权补齐、执行态 `procurement-return` 退回入口 | **已完成（单测与真库事务验收通过）** | 同步更新 `return_closure.rs` 自动结案条件及 `PurchaseReturnOrder(NoPhysicalReturn)` 终审回调联动 |
| **阶段 4：前端 `erp-client` 全量适配** | 审批流程配置器、审批路线跳过态渲染、售后创建弹窗按原采购单自动分组预览与分单独立调额、工作台与详情页适配 | **已完成（静态检查与生产构建通过）** | 保持销售单窗口“一次勾选提交”体验；拆单结果逐单展示可跳转同批关联单 |
| **阶段 5：权限/审计同步、存量兼容与门禁验收** | 注册新权限码与内置角色模板、跑通权限同步/漂移检查、执行存量兼容核验、全量单测/集成测试/E2E 与质量门禁 | **已完成（全量门禁、存量兼容与 T16 E2E 验收通过）** | 已通过 `check-bpm-boundaries.sh`、`check-permissions-drift.sh`、核心 crate 单测、`cargo check --all-targets`、9 项真库集成测试（T9–T15 + 阶段 5 存量兼容）、`erp-client` lint/build 及 `flow-38-sales-return-bpm-split.spec.ts`，并修复 T16 暴露的退货单据审批工作面路由缺失。 |

---

## 一、核心背景与已锁定口径（D1–D5）

### 1.1 现状问题总览

当前销售售后处理单（`SalesReturnCase`）已接入 BPM（`PROCESS_REQUIRED`），但运行现状是「**销售发起售后 → 经过 BPM 审批 → 终审通过后再给采购派发执行任务**」。对照 B2B / 代采 / 供应商直发等实际业务，系统存在**BPM 选人能力缺口（功能缺陷）**与**逆向风控顺序倒置（逻辑缺陷）**双重问题：

1. **BPM 缺少单据业务角色动态解析能力**：
   - 现网 `AssigneeSource`（`backend/crates/domains/erp-workflow/src/service/approval/assignee_source.rs`）仅支持 `Specified`（指定人/或签）、`ApplicantTeamLeader`（申请人团队负责人）、`ApplicantDepartmentLeader`（申请人部门负责人）。
   - `ApproverDirectory::resolve`（`backend/crates/domains/erp-workflow/src/ports/approver_directory.rs`）入参仅传递 `applicant: &str`（申请人），无法读取业务单据本身及关联原采购单负责人。
   - 平台引擎 `bpm`（`backend/crates/platform/bpm/src/graph/linear.rs`）为线性单节点结构，既无法按单据动态绑定原采购负责人，也不支持无采购来源时自动跳过节点。
2. **四条售后路线在审批前置与后续闭环上的实际漏洞**：

| 售后路线 | 当前实际执行链 | 暴露出的业务漏洞 |
| --- | --- | --- |
| **无实物退回 (`NoPhysicalReturn`)** | 销售侧 BPM 终审通过 → `apply_sales_return_case_final_approve` 当场过账销售红字应收、派客户退款/红票待办并可能直接自动结案 | **最严重**：审批前无采购把关，**审批后也不派发采购待办**，客户已减账/退款而供应商追偿完全失控 |
| **退公司仓 (`CompanyWarehouse`)** | 销售侧 BPM 终审通过 → 仓储入仓验收 → `warehouse_inspect_sales_return_case` 足额收货即过账销售红字 → 最后派 `PurchaseReturnArrange` | **先斩后奏**：货已退仓、客户红字已记，采购才收到任务；若供应商拒退（过保/拆封/定制），公司只能被动留仓自售兜底 |
| **客户直退供应商 (`DirectToSupplier`)** | 销售侧 BPM 终审通过 → 释放待验收额度并派 `PurchaseDirectReturn` → 采购确认后再建 `PurchaseReturnOrder` 走第二次 BPM | **缺少采购驳回出口**：供应商不同意直退时，采购无法从任务直接退回售后单，只能线下找销售作废重提 |
| **补发 / 重做 (`Reship`)** | 销售侧 BPM 终审通过 → `assign_sales_return_tasks` 派 `SalesReturnReshipExecution` 给采购/仓储 | 供应商断货或拒绝免费补发时，采购在执行任务中缺少异常退回通道 |

---

### 1.2 已锁定口径（D1–D5）

1. **D1（方案 A：BPM 扩展动态业务审批人）**
   - 在 `AssigneeSource` 新增 `DocumentProcurementOwner`（线协议 `"DOCUMENT_PROCUREMENT_OWNER"`，中文标签 `"单据原采购负责人"`）。
   - 首期通过单据类型白名单仅对 `DocumentType::SalesReturnCase` 开放配置（避免未实现的其他单据类型误配）。
   - 管理员可在 `/admin/approval-processes` 中将「单据原采购负责人」与「申请人的团队/部门负责人」「指定人员」自由排列先后顺序（如先原采购确认再销售领导拍板，或先销售领导初审再原采购确认）。
2. **D2（一次填报、按原采购单自动拆单）**
   - 前端创建售后仍保持「在同一个弹窗一次勾选全部退货/异常明细并提交」的体验；服务端在同一事务内按每条明细反查出的 `Option<PurchaseOrderId>` 自动拆分为多张独立标准 `SalesReturnCase`。
   - **单张 `SalesReturnCase` 永久保持单一采购来源不变式**：每张售后单只关联 **1 张原采购单**（`source_purchase_order_id = Some(po_id)`）或**纯自有库存无原采购单**（`source_purchase_order_id = None`）。
   - 当一次申请拆出 **≥ 2 张**售后单时，多张单共享同一个服务端生成的轻量批次号 `application_batch_id`（如 `SRB-...`），用于前后端互相跳转与同批提示；不引入带复杂状态机的重父单实体。
   - **局部失败互不拖累**：某张采购单的审批被采购/供应商驳回时，仅该张分单进入 `Rejected`，其余采购单对应的分单正常审批与履约。
3. **D3（无采购来源兜底策略与 fail-closed 安全边界）**
   - 为 `AssigneeSource::DocumentProcurementOwner` 节点配套 `MissingAssigneePolicy`（仅该来源可配置）：
     - `AUTO_SKIP`（默认）：当售后单属于纯自有库存履约（`source_purchase_order_id == None`）时，启动或推进到该节点时自动跳过，记录节点跳过轨迹并直接流转至下一有效节点（或直接终审通过）。
     - `FALLBACK_USER`：当 `source_purchase_order_id == None` 时，自动转交预设的兜底审批人 `fallback_assignee_user_id`（如仓储主管或采购主管）。
   - **发布期防空流门禁**：禁止发布所有节点均配置为 `AUTO_SKIP` 的流程定义（定义中至少必须存在 1 个非 `AUTO_SKIP` 节点，确保任何单据都至少经过 1 个有效人工审批节点）。
   - **运行期 fail-closed 严格隔离**：**只有业务上确实无原采购单（`source_purchase_order_id == None`）才允许触发 `AUTO_SKIP` / `FALLBACK_USER`**；若 `source_purchase_order_id == Some(po_id)`，但该采购单 `owner_user_id` 为空、账号已停用、或缺少 `approval_instance:list` + `approval_instance:decide` 权限，**严禁跳过或回退给兜底人**，必须在提交和最终写库前直接拒绝并给出明确排障提示。
4. **D4（顺手补齐 ①：无实物退回 `NoPhysicalReturn` 采购追偿闭环）**
   - `ReturnRoute::NoPhysicalReturn`（`ResolutionMode::ReturnRefund`）在销售售后 BPM 终审过账销售红字后：
     - 若 `source_purchase_order_id.is_none()`（纯自有库存）：直接流转至客户侧财务待办或自动结案（沿用现有路径）；
     - 若 `source_purchase_order_id.is_some()`：同事务派发客户侧财务待办的同时，将 `SalesReturnCase` 推进为 `PendingProcurement`，并为原采购单派发 `WorkItemType::PurchaseReturnArrange`（引导采购发起无实物 `PurchaseReturnOrder(NoPhysicalReturn)` 向供应商追偿，或确认「无需向供应商追偿/内部承担」）。
   - 采购确认无需追偿时调用新增接口 `POST /admin/sales-return-cases/{id}/waive-supplier-recovery`，记录确认凭据并关闭 `PurchaseReturnArrange` 待办，触发 `SalesReturnCase` 推进到 `PendingFinance` 或自动结案。
   - 保持客户侧与供应商侧款票独立闭环：主售后单自动结案只需「采购已创建并审批通过 `PurchaseReturnOrder(NoPhysicalReturn)`」或「采购已确认免追偿」，不阻塞等待供应商退款完成。
5. **D5（顺手补齐 ②③：拆单独立调额 + 审批上下文/授权 + 执行态采购异常退回）**
   - **拆单独立调额**：前端按原采购单分组预览时，每张拟生成分单独立展示默认参考红字总额、独立微调 `credit_amount` 与 `amount_adjustment_reason`（不采用表头总金额暗中分摊）。
   - **审批简报与只读授权**：工作台审批简报（`return_brief.rs`）展示来源采购单号（可跳转）、供应商名称、原采购负责人与同批关联单数；`returns_center/sales_return.rs::resolve_return_duty_scope` 将当前账号名下 `WorkItemType::DocumentApproval`（`business_object_type == "sales_return_case"`）纳入售后单只读范围，保证兜底/跨组审批人能看清详情与附件（同时保持原销售单 `can_view_sales_order` 隔离）。
   - **执行态采购异常退回**：新增 `POST /admin/sales-return-cases/{id}/procurement-return`，允许原采购负责人凭开放的 `PurchaseDirectReturn` 或 `SalesReturnReshipExecution` 待办，在未发生入库、补发、红字过账与有效采购退货单前，因供应商反悔/断货将售后单退回 `Rejected`、关闭待办并回滚待客户验收额度。

---

### 1.3 全景业务流程图

```mermaid
flowchart TD
    A["销售在订单页勾选异常/退货明细 (一次申请)"] --> B["前端按服务端返回的采购来源实时分组预览"]
    B --> C["每张拟拆分单独立微调红字金额与调额说明"]
    C --> D["POST /admin/sales-return-cases/batch 同事务原子落盘"]
    D --> E["生成 1..N 张标准 SalesReturnCase (N>=2 共享 application_batch_id)"]
    E --> F{"是否立即送审?"}
    F -- "否 (草稿)" --> G["保持 Draft，支持单张编辑/删改/送审 (强制单一采购来源)"]
    F -- "是" --> H["每张单独立进入 BPM 审批实例"]
    H --> I{"当前节点来源?"}
    I -- "团队/部门负责人 或 指定人" --> J["解析人员并验证权限/岗位分离"]
    I -- "单据原采购负责人" --> K{"source_purchase_order_id?"}
    K -- "Some(po_id)" --> L["读取 PO.owner_user_id (缺失/停用/无权直接拒绝)"]
    K -- "None (自有库存)" --> M{"missing_assignee_policy?"}
    M -- "AUTO_SKIP" --> N["标记节点 SKIPPED 并记录 NodeSkipped 事件，流转下一有效节点"]
    M -- "FALLBACK_USER" --> O["指派给预设兜底审批人"]
    J --> P["审批决定 (通过 / 驳回)"]
    L --> P
    O --> P
    N --> P
    P -- "任一节点驳回" --> Q["仅该分单进入 Rejected (其余分单独立运行)"]
    P -- "全部有效节点通过" --> R{"路线与处置方式?"}
    R -- "退公司仓" --> S["PendingWarehouseAcceptance -> 仓储验收 -> PendingProcurement/财务"]
    R -- "客户直退供应商" --> T["PendingProcurement -> 派 PurchaseDirectReturn (可确认直退或异常退回)"]
    R -- "无实物退回 (ReturnRefund)" --> U["过账销售红字 + 派客户财务待办; 若有原采购单则派 PurchaseReturnArrange"]
    R -- "补发/重做 (Reship)" --> V["派 SalesReturnReshipExecution (支持采购异常退回 Rejected)"]
```

---

## 二、单行采购溯源与按原采购单自动拆单契约

### 2.1 四类履约事实的反查唯一 `Option<PurchaseOrderId>` 规则

对每一条请求明细（`source_fulfillment_fact_type` + `source_fulfillment_line_id` + `source_delivery_id`），后端必须按以下确定性链路解析唯一 `Option<PurchaseOrderId>`：

| 履约事实类型 | 发货方式 | 溯源路径 | 结果 |
| --- | --- | --- | --- |
| `DELIVERY` | `SupplierDirect`（供应商直发） | 读取 `Delivery.purchase_order_id`（`erp-fulfillment/src/entity/fulfillment/delivery.rs`）；若 `DeliveryLine.purchase_line_sales_allocation_id` 非空，交叉校验其指向同一 `PurchaseOrderId` | `Some(po_id)` |
| `ELECTRONIC_DELIVERY` | — | 读取 `ElectronicDelivery.purchase_order_id` | `Some(po_id)` |
| `SERVICE_FULFILLMENT` | — | 读取 `ServiceFulfillment.purchase_order_id` | `Some(po_id)` |
| `DELIVERY` | `WarehouseShip`（公司仓发货） | 经 `DeliveryLine.stock_reservation_id` 读取 `StockReservation`（`erp-inventory/src/entity/inventory/stock_reservation.rs`）：<br>1. `source_type == ExistingStock` → 自有现有库存；<br>2. `source_type == PurchaseReceipt` → 通过 `purchase_line_sales_allocation_id` → `PurchaseLineSalesAllocation` → `PurchaseOrderRevisionLine` → `PurchaseOrderRevision.purchase_order_id`（若历史记录缺失分配 ID，可通过 `source_receipt_line_id` → `PurchaseReceiptLine` → `PurchaseReceipt.purchase_order_id` 兜底；仍缺失则 fail-closed 报错） | 1. `None`<br>2. `Some(po_id)` |

> [!IMPORTANT]
> 若 `Delivery(WarehouseShip)` 的 `DeliveryLine` 缺失 `stock_reservation_id`（如历史脏数据），或 `PurchaseReceipt` 类型预占无法溯源到有效 `PurchaseOrderId`，服务端应返回明确的 `BusinessLogicError`（禁止静默当成自有库存跳过采购审批）。

### 2.2 分组、排序、单号与原子性规则

1. **分组键**：`group_key: Option<PurchaseOrderId>`。同一张原采购单（哪怕包含多条不同 SKU / 不同交付批次）合并为同一组；全部自有库存（`None`）合并为同一组。
2. **确定性排序**：所有 `Some(po_id)` 组按对应采购单 `po_no` 字典升序排列，`None`（自有库存）组固定排在最后。
3. **批次关联号 `application_batch_id`**：
   - 分组数量 `>= 2` 时，生成全局唯一批次号（建议格式 `SRB-{yyyyMMdd}-{random/seq}` 或复用标准 ID 生成器生成后展示编号），同时写入每张分单的 `application_batch_id`；
   - 分组数量 `== 1` 时，`application_batch_id = None`（与普通单次创建完全等价）。
4. **单号 `return_no`**：
   - 单组创建：支持可选传入自定义 `return_no`（现有行为）；
   - 多组拆单（`groups.len() >= 2`）：若传入自定义表头 `return_no` 直接返回 `ValidationError`（避免触发 `uk_sales_return_cases_no` 唯一索引冲突），由服务端逐单自动生成 `SR-...` 单号。
5. **跨采购单组合法性联动校验**：
   - `ReturnRoute::DirectToSupplier` 仅允许发生在 `source_purchase_order_id.is_some()` 且来源类型为 `Delivery(SupplierDirect)` 的分组；若同一批同时包含仓发与直发（或自有库存与直发），直发分组校验仅作用于对应分组（或前端按所选路线自动限制可选明细——若所选路线为 `DirectToSupplier` 且含自有库存/仓发，按组校验并给出明确提示）。
6. **批级事务原子性与命令幂等**：
   - 整个 `POST /admin/sales-return-cases/batch` 在单个 MongoDB 事务内执行：来源复算、分组校验、创建全部 `SalesReturnCase` + `SalesReturnLine`、注册并绑定 BPM 定义；若 `submit_for_approval == true`，依次对全部拆出分单调用 `dispatch_sales_return_case_start` 启动 BPM（任何一张分单找不到采购负责人或未绑定审批流，整批事务回滚，不留半成品草稿）。
   - 批级幂等回执：扩展批命令回执（`resource_ids: Vec<String>` 或在既有 `CommandReceipt` 旁持久化批结果索引），同操作人 + 同 `idempotency_key` + 同载荷重放时直接返回已创建的完整 `cases` 列表；同键不同载荷返回 `ConflictError`。
7. **全生命周期单一来源不变式**：
   - `update_sales_return_case_draft`（编辑草稿 / 驳回后重编）在校验来源后重算全部行的 `Option<PurchaseOrderId>`：必须与 `case.source_purchase_order_id`（或首行归属）完全一致；不允许编辑时把另一张采购单或自有库存的明细混入同一张 `SalesReturnCase`。

---

## 三、阶段 1 实施规格：BPM 平台层与工作流动态业务审批人扩展

> **架构红线**：`backend/crates/platform/bpm` 受 `backend/scripts/check-bpm-boundaries.sh` 严格守护，**严禁**在 `bpm` crate 内出现 `DocumentType`、`WorkItem`、`DataScope`、`Permission`、`Executor`、`mongodb`、`axum`、`id_generator`、`next_id(`、`Local::now`、`Utc::now`、`SystemTime::now`、`Instant::now`、`BaseModel::new` 等任何禁止符号。`bpm` 只理解不透明字符串规则（`assignee_rule` / `missing_assignee_policy`）与通用跳过态。

### 3.1 `bpm` 平台层改造（`backend/crates/platform/bpm`）

1. **节点定义与解析态扩展（`src/model/node_definition.rs`）**
   - `ApprovalNodeDefinition` 新增字段（均带 `#[serde(default, skip_serializing_if = "Option::is_none")]` / `#[serde(default)]`）：
     - `pub missing_assignee_policy: Option<String>`（定义持久化字段：动态规则解析不到业务主体时的策略，如 `"AUTO_SKIP"` / `"FALLBACK_USER"`；静态节点与组织负责人节点恒为 `None`）
     - `pub fallback_assignee_participant_id: Option<ParticipantId>`（定义持久化字段：仅当 `missing_assignee_policy == Some("FALLBACK_USER")` 时非空）
     - `pub fallback_assignee_label_snapshot: Option<String>`（定义持久化字段：发布时冻结的兜底人显示名）
     - `pub resolved_skipped: bool`（仅运行内存图使用；持久化草稿/发布定义中恒为 `false`）
     - `pub skip_reason: Option<String>`（仅运行内存图使用；`resolved_skipped == true` 时非空）
   - 更新 `validate_assignment(&self)` 三态互斥校验：
     - **指定人员节点（`assignee_rule.is_none()`）**：`assignee_participant_id.is_some()`、`resolution.is_none()`、`missing_assignee_policy.is_none()`、`fallback_*` 均为 `None`、`!resolved_skipped`。
     - **动态节点-定义/未解析态（`assignee_rule.is_some() && !resolved_skipped && assignee_participant_id.is_none()`）**：`resolution.is_none()`、`skip_reason.is_none()`、`additional_assignees.is_empty()`；若 `missing_assignee_policy == Some("FALLBACK_USER")`，则 `fallback_assignee_participant_id` 与 `fallback_assignee_label_snapshot` 均必须非空；否则两字段必须均为 `None`。
     - **动态节点-运行图已解析到人态（`assignee_rule.is_some() && !resolved_skipped && assignee_participant_id.is_some()`）**：`resolution.is_some()` 且与 `assignee_rule`、`assignee_label_snapshot` 一致（注：当命中兜底人时，`assignee_participant_id` 设为兜底人 ID，`resolution.assignment_id` 可记录 `"FALLBACK_USER"`）。
     - **动态节点-运行图已跳过态（`assignee_rule.is_some() && resolved_skipped`）**：`missing_assignee_policy == Some("AUTO_SKIP")`、`assignee_participant_id.is_none()`、`resolution.is_none()`、`skip_reason` 非空且在长度上限内。

2. **实例绑定、节点跳过事件与执行状态（`src/model/types.rs`、`src/model/instance_assignee.rs`、`src/engine/event.rs`）**
   - `ApprovalAssigneeBindingSource`（`src/model/types.rs`）新增变体 `AutoSkipped`（`as_str() => "AUTO_SKIPPED"`）。
   - `BpmEventKind`（`src/engine/event.rs`）新增变体 `NodeSkipped`（`as_str() => "NODE_SKIPPED"`），记录 `node_key` 与原因说明。
   - `ApprovalInstanceAssignee`（`src/model/instance_assignee.rs`）：
     - `definition_assignee_participant_id: Option<ParticipantId>`、`current_assignee_participant_id: Option<ParticipantId>`（将原 `ParticipantId` 演进为 `Option<ParticipantId>`，BSON 字符串反序列化无缝兼容存量非空文档）；
     - 新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub skip_reason: Option<String>`；
     - 新增构造函数 `ApprovalInstanceAssignee::auto_skipped(id, process_instance_id, node_key, reason, at)`（`assignment_source = AutoSkipped`、两 ID 字段为 `None`、`skip_reason = Some(reason)`）；
     - `has_participant(&self, id: &str)` 在 `current_assignee_participant_id` 为 `None` 时返回 `false`；
     - `ensure_unchanged_from_definition()` 分两分支校验：`Definition` 分支要求两 ID 非空且相等、`skip_reason.is_none()`；`AutoSkipped` 分支要求两 ID 均为 `None`、`skip_reason.is_some()`、`resolution.is_none()`。

3. **定义图辅助方法与发布校验（`src/graph/mod.rs`、`src/graph/validator.rs`、`src/graph/assignment.rs`）**
   - `Graph::validate_linear_graph`（`src/graph/validator.rs`）：新增发布/线性图硬规则——`nodes` 中至少存在 1 个 `node.missing_assignee_policy.as_deref() != Some("AUTO_SKIP")` 的节点，禁止全部节点皆可自动跳过。
   - `DefinitionGraph`（`src/graph/mod.rs`）新增纯查询方法 `next_effective_node_key(&self, from_node_key: &str) -> EngineResult<Option<String>>`：从 `from_node_key` 出发沿 `Approve` 边向前扫描，跳过所有 `resolved_skipped == true` 的节点，返回第一个未跳过的目标 `node_key`；若直达终态 `Approved` 则返回 `None`。
   - `DefinitionGraph::with_frozen_assignees`（`src/graph/assignment.rs`）：
     - 当 `binding.assignment_source == ApprovalAssigneeBindingSource::AutoSkipped` 时，校验 `node.assignee_rule.is_some()` 且 `node.missing_assignee_policy.as_deref() == Some("AUTO_SKIP")`，还原 `node.resolved_skipped = true`、`node.skip_reason = binding.skip_reason.clone()`、`node.assignee_participant_id = None`、`node.resolution = None`；
     - 放宽动态节点 `AssigneeResolution.subject_id` 校验：允许 `r.subject_id == instance.started_by.as_str() || r.subject_id == instance.subject.subject_id()`（保持 `bpm` 对规则含义完全无感）。

4. **启动与决策引擎跳过推进（`src/engine/start.rs`、`src/engine/decision.rs`）**
   - `StartAssigneeBinding`（`src/engine/start.rs`）：由单一字段升级为支持两种绑定（或新增 `Skipped` 枚举变体 `StartBindingTarget::Assigned { participant, eligibility } | Skipped { reason }`）：
     - `start()` 冻结所有节点绑定后，从 `graph.entry_node()` 开始沿 `Approve` 边顺序检查：只要当前节点处于 `resolved_skipped`，就向 `plan.events` 追加 `BpmEvent::new(BpmEventKind::NodeSkipped, ...).with_node_key(...)`，继续取下一节点；
     - 找到第一个未跳过节点作为真正入口节点并调用 `plan_enter_node`；若整条链全部被跳过，**fail-closed 返回 `EngineError::InvalidCommand("所有审批节点均被跳过，不能启动审批实例")`**。
   - `decide()`（`src/engine/decision.rs`）：
     - `apply_approve` 推进到 `next_key` 后，沿 `Approve` 边连续越过所有 `resolved_skipped == true` 的节点，逐个追加 `BpmEventKind::NodeSkipped` 事件：
       - 若越过所有跳过节点后到达终态 `ApprovalTerminalResult::Approved`，直接执行 `plan.instance.complete_approved(command.now)?`、`plan.commit = CommitRequired::TerminalApproved`、追加 `BpmEventKind::InstanceApproved`；
       - 否则在首个未跳过的目标节点调用 `enter_after_decision(...)`，确保其与调用方传入的 `command.next_eligibility` 一致。

---

### 3.2 `erp-workflow` 动态来源、定义管理与运行时集成

1. **`AssigneeSource` 与 `MissingAssigneePolicy`（`src/service/approval/assignee_source.rs`）**
   - `AssigneeSource` 新增变体：
     - `DocumentProcurementOwner`：`rule() => Some("DOCUMENT_PROCUREMENT_OWNER")`，`label() => "单据原采购负责人"`。
     - 新增 `AssigneeSource::is_supported_for(self, doc_type: DocumentType) -> bool`：首期仅当 `doc_type == DocumentType::SalesReturnCase` 时允许 `DocumentProcurementOwner`；其余单据类型在 `replace_nodes` 与 `publish` 阶段均拒绝。
   - 新增 `MissingAssigneePolicy` 枚举（`#[serde(rename_all = "SCREAMING_SNAKE_CASE")]`）：
     - `AutoSkip`（`"AUTO_SKIP"`，仅 `DocumentProcurementOwner` 允许）
     - `FallbackUser`（`"FALLBACK_USER"`，仅 `DocumentProcurementOwner` 允许）
   - 规定：仅 `DocumentProcurementOwner` 允许并**必须**指定 `missing_assignee_policy`（默认为 `AutoSkip`）；`Specified`、`ApplicantTeamLeader`、`ApplicantDepartmentLeader` 不允许携带 `missing_assignee_policy` 或 `fallback_assignee_user_id`。

2. **定义 DTO、替换、命令摘要与发布校验**
   - `DefinitionNodeRequest` & `DefinitionNodeView`（`src/service/approval/definition_dto.rs`）：
     - 新增 `#[serde(default)] pub missing_assignee_policy: Option<MissingAssigneePolicy>`
     - 新增 `#[serde(default)] pub fallback_assignee_user_id: Option<String>`（View 另附 `fallback_assignee_name_snapshot: Option<String>`）
     - `prepare()` 清洗：非 `DocumentProcurementOwner` 携带兜底字段时拒绝；`FallbackUser` 校验 `fallback_assignee_user_id` 为合法 `ParticipantId`，`AutoSkip` 清空 `fallback_assignee_user_id`。
   - `definition/command/replace_identity.rs`：将 `missing_assignee_policy` 与 `fallback_assignee_user_id` 纳入命令幂等指纹摘要。
   - `definition/replace.rs` & `definition/publish.rs`：
     - 检验 `AssigneeSource::is_supported_for(doc_type)`；
     - `validate_assignees` 收集并校验所有节点指定人 + `FallbackUser` 的 `fallback_assignee_user_id` 账号激活状态与 `approval_instance:list` + `approval_instance:decide` 资格，回填 `fallback_assignee_label_snapshot`；
     - `publish_candidate` 调用 `current.validate_linear()`，拦截「全节点 `AUTO_SKIP`」草稿发布。

3. **动态解析端口与事务内复验（`src/ports/approver_directory.rs`、`src/service/approval/dynamic_assignees.rs`）**
   - 将 `ApproverDirectory::resolve` 签名升级为接收完整上下文：
     ```rust
     pub struct ApproverResolutionContext<'a> {
         pub applicant: &'a str,
         pub document_type: DocumentType,
         pub subject_id: &'a str,
         pub missing_policy: Option<MissingAssigneePolicy>,
         pub fallback_user_id: Option<&'a str>,
     }

     pub enum DynamicResolutionOutcome {
         Resolved(ResolvedApprover),
         Skipped { reason: String },
     }
     ```
   - `resolve_graph`：
     - 组织规则节点（`ApplicantTeamLeader` / `ApplicantDepartmentLeader`）沿用 `applicant` 写入 `AssigneeResolution.subject_id`；
     - 业务单据规则节点（`DocumentProcurementOwner`）使用 `subject_id` 写入 `AssigneeResolution.subject_id`（与 `bpm` 层 `start.rs`/`assignment.rs` 校验严格对齐）；
     - 解析完成后检查**未跳过节点**至少 1 个，并对所有已解析人执行 `ensure_separation_of_duties`。
   - `revalidate_assignments`（写入运行态前的二次事务复验）：
     - 对有 `resolution` 的节点，按 `AssigneeSource` 重新调用 `directory.resolve` 核对 `participant_id`、`source_id`、`assignment_id` 未漂移；
     - 对 `AutoSkipped` 节点，按节点对应规则重新调用 `directory.resolve` 确认在事务提交瞬间仍返回 `DynamicResolutionOutcome::Skipped`（防止并发编辑刚加上采购单后仍误跳过）。
   - 验收边界：售后单版本写入可与同单并发编辑互斥；关联采购单、账号及角色沿同一事务快照读取。要保证快照建立后这些记录的独立事务变更也能阻止提交，还需要相应的写入守卫。

4. **运行时启动绑定、决策预检与路线视图**
   - `execution/start_input.rs`：
     - `start_bindings` 对 `node.resolved_skipped == true` 生成跳过态 `StartAssigneeBinding`（不调用 `node.assignee()`）；
     - `assemble_start_input` 按 `graph.next_effective_node_key` 或首个未跳过节点提取入口资格。
   - `decision_apply/decision_prepare.rs`：
     - `revalidate_decision_eligibilities` 改为调用 `graph.next_effective_node_key(&loaded.execution.node_key)`（替换原有的 `graph.decision_target_node_key`），确保跳过节点之后的真正下一节点接受写时资格重验。
   - `execution/runtime_route.rs`：
     - `RuntimeApprovalRouteNode::from_node` 若检测到 `node.resolved_skipped == true`，输出 `assignee_name = "系统自动跳过"`（或保留来源标签 + `"（自动跳过）"`）、`result = "SKIPPED"`，并在节点补充 `skip_reason: Option<String>` 供前端审批流可视化展示。

---

### 3.3 `erp-approval-runtime` + `erp-read-models` 解析实现（零新增 Cargo 依赖）

经核对 `backend/crates/orchestration/erp-approval-runtime/Cargo.toml`，该 crate **已依赖 `erp-read-models`**，且不直接依赖 `erp-returns` 或 `erp-procurement`。因此无需引入任何新 crate 边：

1. **在 `erp-read-models/src/returns_center/sales_return.rs`（或子模块）新增只读解析函数**：
   - `resolve_sales_return_procurement_source(db: &Database, case_id: &str, executor: &mut dyn Executor) -> Result<Option<SalesReturnProcurementSource>>`
   - 返回结构：`{ purchase_order_id: String, purchase_order_no: String, owner_user_id: Option<String> }`。来源字段为 BSON `null` 表示已确认纯自有库存，返回 `Ok(None)`；旧单缺少字段表示来源尚未确认，拒绝送审。阶段 2 须在送审前完成来源确认，并为已确认自有库存的单据显式写入 `null`。
2. **在 `erp-approval-runtime/src/approver_directory.rs` 实现 `DocumentProcurementOwner` 解析矩阵（fail-closed）**：

| 场景 | 条件 | 解析结果 |
| --- | --- | --- |
| 1 | `source_purchase_order_id == None` 且 `missing_policy == AutoSkip` | `DynamicResolutionOutcome::Skipped { reason: "该售后单为自有库存履约，无关联原采购单，系统自动跳过采购审批".into() }` |
| 2 | `source_purchase_order_id == None` 且 `missing_policy == FallbackUser` | 校验 `fallback_user_id` 账号激活且具有 `approval_instance:list` + `approval_instance:decide` 同角色权限 → `Resolved`（`source_id = "fallback"`, `assignment_id = "FALLBACK_USER"`）；若兜底人停用或无权 → 拒绝提交 |
| 3 | `source_purchase_order_id == Some(po_id)` 且 `PO.owner_user_id == None` | **拒绝提交（严禁跳过/兜底）**：`"关联原采购单 {po_no} 未指定采购负责人，请先维护采购单负责人后再提交"` |
| 4 | `source_purchase_order_id == Some(po_id)` 且负责人账号停用 / 缺少 `approval_instance:list` 或 `approval_instance:decide` | **拒绝提交（严禁跳过/兜底）**：`"原采购负责人账号已停用或缺少审批权限，请联系管理员处理"` |
| 5 | `source_purchase_order_id == Some(po_id)` 且负责人账号有效且具同角色审批权限 | `Resolved`（`source_id = po_id`, `source_name = po_no`, `assignment_id = po_id`） |

---

## 四、阶段 2 实施规格：实体扩展、单行溯源与自动拆单

### 4.1 实体与索引扩展（`erp-returns`）

1. **`SalesReturnCase`（`backend/crates/domains/erp-returns/src/entity/returns/sales_return_case.rs`）**
   - 新增可选字段并同步更新手写 `PartialEq` 实现。缺失字段采用 `#[serde(default)]` 兼容旧单；除采购来源外，`None` 使用 `skip_serializing_if` 省略：
     - `pub source_purchase_order_id: Option<PurchaseOrderId>`：本售后单唯一归属的原采购单 ID。此字段的持久化需保留三态：采购单 ID、已确认自有库存的显式 `null`、旧单未确认来源的缺字段。送审前必须写入前两种状态；本字段例外处理 `None`，其余字段继续省略 `None`。
     - `pub application_batch_id: Option<String>`：一次跨多张采购单申请自动拆出的共享批次号（单组时为 `None`）。
     - `pub supplier_recovery_waived_at: Option<Instant>`：无实物退回确认免追偿/内部承担时间。
     - `pub supplier_recovery_waived_by: Option<String>`：免追偿确认人。
     - `pub supplier_recovery_waived_note: Option<String>`：免追偿原因/备注。
     - `pub procurement_return_reason: Option<String>`：执行态采购异常退回原因（供销售查看驳回上下文）。
   - 新增领域方法：
     - `set_source_purchase_order(&mut self, po_id: Option<PurchaseOrderId>)`
     - `confirm_waive_supplier_recovery(&mut self, at: Instant, actor: &str, note: Option<String>) -> Result<()>`
     - `return_by_procurement(&mut self, actor: &str, reason: &str) -> Result<()>`（校验必须处于 `PendingProcurement` 或 `PendingWarehouseAcceptance`/特定允许退回态且无履约/红字副作用，置回 `Rejected` 并记录 `procurement_return_reason`）。
2. **MongoDB 索引（`backend/crates/domains/erp-returns/src/indexes/returns.rs`）**
   - 在 `sales_return_case_indexes()` 新增：
     - `named_index("idx_sales_return_cases_batch_id", doc! { "application_batch_id": 1 })`
     - `named_index("idx_sales_return_cases_source_po", doc! { "source_purchase_order_id": 1 })`
   - 同步更新 `returns.rs` 中的索引单元断言。

### 4.2 读模型补齐履约事实的采购归属（`erp-read-models`）

修改 `backend/crates/read-models/erp-read-models/src/fulfillment_center/dto.rs` 与 `acceptance_eligibility.rs`：

1. `EligibleFulfillmentFactView` 新增字段（均带 `#[serde(skip_serializing_if = "Option::is_none")]`）：
   - `pub source_purchase_order_id: Option<String>`
   - `pub source_purchase_order_no: Option<String>`
   - `pub source_supplier_name: Option<String>`
   - `pub source_procurement_owner_user_id: Option<String>`
   - `pub source_procurement_owner_name: Option<String>`
2. 在 `acceptance_eligibility.rs` 批量加载 `StockReservation`、`PurchaseLineSalesAllocation`、`PurchaseOrder`、`SupplierAccount` 及账号显示名（严格零 N+1），使前端弹窗在打开阶段即可零额外请求完成分组预览。
3. 验收视图通过 `source_purchase_resolution_error` 返回单行采购溯源错误，保留该行的验收资格。售后选择器须拦截带此字段的行；创建、编辑和送审命令遇到该类行须返回 `BusinessLogicError`。

### 4.3 自动拆单写接口与单据校验（`erp-returns`、`erp-reverse-flow`、`erp-server`）

1. **DTO 扩展（`backend/crates/domains/erp-returns/src/dto/requests.rs` 与 `sales_return_query.rs`）**
   - 新增批量请求体 `BatchCreateSalesReturnCasesRequest`：
     - 公共字段：`sales_order_id`、`acceptance_id`、`case_type`、`resolution_mode`、`reason`、`discovered_at`、`return_route`、`evidence_attachment_ids`、`submit_for_approval: bool`、`idempotency_key: String`（批量接口强制要求幂等键）。
     - 分组列表 `groups: Vec<CreateSalesReturnGroupRequest>`（`1..=50` 组）：
       - `source_purchase_order_id: Option<PurchaseOrderId>`
       - `return_no: Option<String>`（仅 `groups.len() == 1` 允许非空）
       - `lines: Vec<CreateSalesReturnLineRequest>`（`1..=200` 行）
       - `credit_amount: Option<Amount>`
       - `amount_adjustment_reason: Option<String>`
   - 新增批量响应体 `BatchCreateSalesReturnCasesView`：
     - `pub application_batch_id: Option<String>`
     - `pub cases: Vec<SalesReturnCaseApprovalView>`
   - `SalesReturnCaseView` 扩展透出：`source_purchase_order_id`、`source_purchase_order_no`、`source_supplier_name`、`source_procurement_owner_user_id`、`source_procurement_owner_name`、`application_batch_id`、`sibling_cases: Vec<SalesReturnSiblingCaseSummary>`、`supplier_recovery_waived_at/by/note`、`procurement_return_reason`。

2. **HTTP 路由（`backend/apps/erp-server/src/http/routes/returns.rs`）**
   - 保留 `POST /admin/sales-return-cases`（单张创建，复用 `sales_return_case:create`）：内部增加单一来源校验，若提交明细跨越多个原采购单则直接返回 `BusinessLogicError("所选明细涉及多个原采购单或混合自有库存，请使用批量拆单接口提交")`，单一来源则自动写入 `source_purchase_order_id`。
   - 新增 `POST /admin/sales-return-cases/batch`（权限码复用 `returns::SALES_RETURN_SALES_RETURN_CASE_CREATE`）。

3. **编排服务实现（`erp-reverse-flow/src/reverse_flow/sales_return.rs`）**
   - 新增统一溯源服务 `resolve_lines_purchase_sources(db, lines, executor)`：逐行按 §2.1 解析 `Option<PurchaseOrderId>`。
   - `create_sales_return_cases_batch` 在单个事务内执行：
     1. 校验操作权与销售单记录级权限（`sales_order::DETAIL`）；
     2. 校验批级幂等回执（支持同载荷重放直接返回全部分单）；
     3. 校验 `groups` 中 `source_purchase_order_id` 互不重复，且每组所有 `lines` 服务端真实溯源出的 `Option<PurchaseOrderId>` **100% 等于**该组声明的 `source_purchase_order_id`；
     4. 汇总全部跨组明细共同校验累计可退/可拒收/可补发额度（同一批内若拆成多组且选了同一履约行的不同拆分部分，累加守恒校验不超批次上限）；
     5. 按采购单号升序（自有库存排最后）逐组构造 `SalesReturnCase`（`>= 2` 组时写入同一 `application_batch_id`）、重算默认参考红字金额与调额合法性、注册并绑定 BPM；
     6. 若 `submit_for_approval == true`，逐单调用 `start_sales_return_case_approval` 与 `dispatch_sales_return_case_start`（动态解析原采购负责人并执行 `AUTO_SKIP` / `FALLBACK_USER` / fail-closed 检验）。
   - **草稿编辑与历史旧单提交兼容**：
     - `update_sales_return_case_draft`：重算所有行采购归属并强制单一来源不变式（与 `case.source_purchase_order_id` 一致，不允许混单）。
     - `submit_sales_return_case`：若遇到 `case.source_purchase_order_id.is_none()` 的**存量历史草稿**，先按 `lines` 重算溯源：
       - 若全行归属于同一 `Option<PurchaseOrderId>` → 自动回填 `case.source_purchase_order_id` 后正常启动审批；
       - 若混含多个采购来源 → 拒绝提交并提示`"该历史草稿混合了多个原采购单的商品，请作废后重新发起以自动拆单"`。

---

## 五、阶段 3 实施规格：三大逆向闭环补齐

### 5.1 无实物退回（`NoPhysicalReturn`）采购追偿闭环

1. **终审通过联动（`erp-reverse-flow/src/reverse_flow/sales_return.rs` & `return_tasks.rs`）**
   - 在 `apply_sales_return_case_final_approve` 中，当 `case.resolution_mode == ResolutionMode::ReturnRefund && case.return_route == ReturnRoute::NoPhysicalReturn`：
     - 若 `case.source_purchase_order_id.is_none()`（自有库存）：保持现有逻辑，直接进入 `PendingFinance`（或自动结案）；
     - 若 `case.source_purchase_order_id.is_some()`：
       - 同事务照常过账销售红字应收 `post_sales_credit` 并派发客户侧财务待办（不阻塞客户退款/红票）；
       - 将 `case.stable.status` 置为 `SalesReturnCaseStatus::PendingProcurement`；
       - 同事务为 `source_purchase_order_id` 派发 `WorkItemType::PurchaseReturnArrange` 待办（`impact_summary` 文案为 `"无实物售后单 {return_no} 已通过，请发起采购无实物退回追偿或确认内部承担"`）。
2. **新增「确认无需追偿 / 内部承担」接口**
   - 路由：`POST /admin/sales-return-cases/{id}/waive-supplier-recovery`
   - 权限码：新增 `sales_return_case:waive_supplier_recovery`（同步授予 `role-procurement`）。
   - 请求载荷：`{ expected_version: u64, note?: String, idempotency_key: String }`
   - 校验与执行（单事务）：
     - 要求 `case.return_route == ReturnRoute::NoPhysicalReturn && case.resolution_mode == ResolutionMode::ReturnRefund && case.source_purchase_order_id.is_some()`；
     - 要求不存在非作废的关联 `PurchaseReturnOrder`；
     - 校验采购单记录级访问权（`purchase_order::DETAIL`）；
     - 幂等写入 `supplier_recovery_waived_at / by / note`，关闭该售后单开放的 `PurchaseReturnArrange` 待办，若当前无销售侧财务超额或待办已清零，调用 `sync_sales_return_finance` 自动推进至 `PendingFinance` 或 `Completed`。
3. **关联采购无实物退回单联动与自动结案条件同步**
   - 修改 `erp-reverse-flow/src/reverse_flow/purchase_return.rs::apply_purchase_return_order_final_approve`：在 `ReturnMode::NoPhysicalReturn` 分支关闭 `PurchaseReturnArrange` 后，若 `order.sales_return_case_id.is_some()`，**必须调用 `sync_sales_return_finance(db, &po.sales_order_id, actor, executor).await?`**（与 `CompanyWarehouseToSupplier` 对齐，确保发起采购无实物退回并通过审批后，原售后单及时从 `PendingProcurement` 推进到 `PendingFinance` 或 `Completed`）。
   - 修改 `erp-reverse-flow/src/reverse_flow/return_closure.rs::sales_return_route_complete` 中的 `ReturnRoute::NoPhysicalReturn` 分支：
     - 若 `case.source_purchase_order_id.is_none()` → 返回 `Ok(true)`；
     - 若 `case.source_purchase_order_id.is_some()` → 校验不存在开放 `PurchaseReturnArrange`，且（`case.supplier_recovery_waived_at.is_some()` OR 存在关联已审批通过且未作废的 `PurchaseReturnOrder`）；**不阻塞等待供应商退款完成**。
   - 更新 `erp-read-models/src/returns_center/sales_return_disposition.rs`：扩展 `SalesReturnDispositionView` 透出 `can_waive_supplier_recovery: bool`。

### 5.2 审批简报、不可变快照与审批人查看授权补齐

1. **审批简报与详情上下文（`erp-read-models/src/workbench/return_brief.rs` & `returns_center/sales_return.rs`）**
   - `load_sales_return_case_facts` 批量读取 `case.source_purchase_order_id` 对应的 `PurchaseOrder`、供应商名称、原采购负责人及同 `application_batch_id` 关联单数；
   - 在简报 `extra_sections` 中补充：
     - `来源采购单`（可点击跳转至采购单详情）
     - `供应商`
     - `原采购负责人`
     - `同批拆分单`（若 `application_batch_id.is_some()`）
   - 若审批节点使用了兜底人或审批人为非原销售团队成员，提交时捕获的 `ApprovalDisplaySnapshot` 原生冻结该简报信息，保证审批中心直接可见。
2. **审批人只读查看授权补齐（`erp-read-models/src/returns_center/sales_return.rs`）**
   - 在 `resolve_return_duty_scope` 的 `work_item_type` 查询条件中新增 `WorkItemType::DocumentApproval.as_str()`（同时过滤 `business_object_type == "sales_return_case"`），使当前正在审批（或曾被指派审批）该售后单的采购员、兜底人或跨组审批人自动具备 `sales_return_case:detail` 记录级只读查看权与附件预览权，同时由 `mark_sales_order_accessibility` 继续严格隔离原销售单本身权限。

### 5.3 执行态采购异常退回接口（补齐直退 / 补发闭环）

- 路由：`POST /admin/sales-return-cases/{id}/procurement-return`
- 权限码：新增 `sales_return_case:procurement_return`（同步授予 `role-procurement`）。
- 请求载荷：`{ expected_version: u64, reason: String (必填, 1..=512), idempotency_key: String }`
- 前置守卫（全部满足才允许退回，防止已产生履约/财务动作后状态错乱）：
  1. 存在归属于当前操作人（`owner_user_id == actor.id()`）的开放 `PurchaseDirectReturn` 或 `SalesReturnReshipExecution` 待办；
  2. 当前操作人具备关联采购单的访问权（`purchase_order::DETAIL`）；
  3. 售后单未作废、未结案、`credit_posted_at.is_none()`、全部明细 `received_quantity` 为空且 `reshipped_quantity == 0`、不存在非作废且非驳回的关联 `PurchaseReturnOrder`、且无其他尚未完结的并发补发/入库任务。
- 事务动作：
  1. 关闭该售后单全部关联开放待办（`PurchaseDirectReturn` / `SalesReturnReshipExecution`）；
  2. 调用 `case.return_by_procurement(actor.id(), &req.reason)` 将状态置为 `SalesReturnCaseStatus::Rejected` 并落盘 `procurement_return_reason`；
  3. 同步回滚待客户验收额度：`sync_sales_order_acceptance_after_return_change(..., true, executor)`；
  4. 记录审计日志 `sales_return_case.procurement_return` 与幂等回执，通知原售后提交人/销售负责人修改或作废。

---

## 六、阶段 4 实施规格：前端 `erp-client` 全量适配

### 6.1 审批流程配置器与审批进度条（`features/approval-processes/` & `features/approval-workflow/`）

1. **`features/approval-processes/`（`types.ts`、`schema.ts`、`write-payload.ts`、`draft-nodes.ts`、`labels.ts`、`components/node-inline-editor.tsx`、`flow-canvas-node.tsx`、`definition-flowchart.tsx`）**
   - `AssigneeSource` 联合类型新增 `"DOCUMENT_PROCUREMENT_OWNER"`；新增 `MissingAssigneePolicy = "AUTO_SKIP" | "FALLBACK_USER"`。
   - **按单据类型动态过滤选项**：仅当 `document_type === "sales_return_case"` 时在节点审批人来源下拉框中展示「单据原采购负责人」。
   - 当节点来源选为 `"DOCUMENT_PROCUREMENT_OWNER"` 时，在行内编辑器展开「无原采购单时处理策略」单选组：
     - 默认选中「自动跳过该节点（仅自有库存无采购单时跳过）」；
     - 若选择「转交指定兜底审批人」，显示人员选择器绑定 `fallback_assignee_user_id`。
   - 前端表单校验同步拦截「全部节点均为 `AUTO_SKIP`」的配置草稿并给出清晰错误提示。
2. **`features/approval-workflow/`（`types.ts`、`components/approval-route.tsx`、`execution-history.tsx`）**
   - 审批路线节点结果新增 `"SKIPPED"` 状态展示（灰底中性徽章“已跳过” + Tooltip/副标题显示 `skip_reason`），避免用户在只配了销售领导和原采购节点时误以为漏了节点。

### 6.2 售后创建弹窗按原采购单自动拆单与独立调额（`features/sales-orders/`）

1. **`lib/acceptance-types.ts`**：为 `AcceptanceEligibleFact` 补充服务端下发的 `sourcePurchaseOrderId`、`sourcePurchaseOrderNo`、`sourceSupplierName`、`sourceProcurementOwnerUserId`、`sourceProcurementOwnerName`。
2. **`components/sales-return-case-create-dialog.tsx` & `api/sales-return-cases.ts`**：
   - 保留销售一次勾选任意多条可退/异常明细、填写一次公共原因/发现时间/凭证附件的操作方式；
   - 根据勾选行实时分组计算拆单预览：
     - **仅 1 个组**（全部属于同一原采购单或全为自有库存）：展示与现在几乎一致的单卡视图，展示原采购单号与预计采购审批人提示；
     - **>= 2 个组**：在明细下方实时渲染「**将自动拆分为 N 张售后审批单**」分组卡片列表（按采购单排序，自有库存组排最后），每张卡片展示：
       - 归属标识（如 `采购单 PO-xxx · 供应商甲 · 采购审批人：陈国平` 或 `公司自有库存 · 无需采购审批（按流程配置跳过/兜底）`）
       - 本组包含的明细列表与参考红字合计
       - 本组独立的**拟红字冲减/退款金额输入框**与**金额调整说明输入框**
   - 若多组拆单且选择 `submit_for_approval = true`，提交按钮调用 `createSalesReturnCasesBatch`（`POST /admin/sales-return-cases/batch`）；
   - 创建/送审成功后，Toast 与结果区明确列出已生成的 `N` 张售后单号并支持一键点击定位或查看同批详情。

### 6.3 售后列表、预览抽屉与工作台采购待办（`features/sales-returns/` & `features/workspace/`）

1. **售后列表与预览抽屉（`sales-return-case-preview-sheet.tsx`、`sales-return-cases-section.tsx`、`returns-workbench-tables.tsx`）**：
   - 展示「来源采购单 / 采购负责人」标签与「同批拆分单（`application_batch_id`）」关联徽章及快捷切换列表；
   - 若存在 `procurement_return_reason`，在驳回态显著展示采购退回原因；
   - 在无实物退回处于 `PendingProcurement` 且 `disposition.canWaiveSupplierRecovery` 为真时，展示「确认无需向供应商追偿」操作按钮及弹窗。
2. **工作台任务面（`features/workspace/components/`）**：
   - `workspace-purchase-return-arrange-task.tsx`：兼容承接无实物退回派发的 `PurchaseReturnArrange` 任务（引导发起 `PurchaseReturnOrder(NoPhysicalReturn)` 或点击「确认无需向供应商追偿」）；
   - `workspace-purchase-direct-return-task.tsx` & `workspace-sales-return-task.tsx`：新增「异常退回给销售」按钮与原因弹窗，调用 `POST /admin/sales-return-cases/{id}/procurement-return`。

---

## 七、阶段 5 实施规格：权限同步、存量兼容、测试矩阵与验收门禁

### 7.1 新增权限码与角色模板同步

1. **`erp-permissions` & `erp-audit` & `erp-server`**：
   - 新增两个权限码：
     - `sales_return_case:waive_supplier_recovery`（`POST /admin/sales-return-cases/{id}/waive-supplier-recovery`）
     - `sales_return_case:procurement_return`（`POST /admin/sales-return-cases/{id}/procurement-return`）
   - 同步登记审计动作：`sales_return_case.waive_supplier_recovery`、`sales_return_case.procurement_return`、`sales_return_case.create_batch`。
   - 同步更新 `backend/crates/domains/erp-identity/src/service/iam/predefined_roles/permission_tables.rs` 中的 `PROCUREMENT_PERMISSIONS`（核实 `role-procurement` 已包含 `approval_instance:list`、`approval_instance:decide` 与 `sales_return_case:detail`）。
   - 执行仓库权限生成与漂移校验脚本，同步 `backend/apps/erp-server/testdata/policy-permissions.json` 与 `permission-routes.json`。
2. **上线运维检查提示**：
   - 若生产环境存在管理员**自定义新建的采购角色**（非内置 `role-procurement` 模板），在发布包含「单据原采购负责人」节点的售后审批流前，需核对这些账号是否拥有 `approval_instance:list`、`approval_instance:decide` 与 `sales_return_case:detail`（以及新权限码），否则动态解析将按 D3 fail-closed 拦截提交并提示补权。

### 7.2 存量数据与运行中实例兼容清单（零停机升级）

1. **已发布/运行中的 BPM 审批实例**：`ApprovalNodeDefinition`、`ApprovalInstanceAssignee` 新字段均采用 `#[serde(default)]` 与 `Option` 向后兼容；正在审批中的旧实例按旧版本定义冻结图继续运行至结束，不受新字段影响。
2. **存量 `SalesReturnCase` 文档**：`source_purchase_order_id`、`application_batch_id`、`supplier_recovery_waived_*`、`procurement_return_reason` 均缺省为 `None`。
   - 存量已处于 `PendingFinance` / `Completed` / `Voided` 的 `NoPhysicalReturn` 旧单：`source_purchase_order_id` 为 `None`，自动结案逻辑不受影响，不会卡住历史未结案单据。
   - 存量 `Draft` / `Rejected` 旧单再次点击「提交审批」时：若单一采购来源则自动回填 `source_purchase_order_id`；若混含多个采购来源则提示作废重提走自动拆单。
3. **新索引上线**：服务启动执行 `create_indexes` 自动补建 `idx_sales_return_cases_batch_id` 与 `idx_sales_return_cases_source_po`（均为非唯一二级索引，无冲突风险）。

### 7.3 全量测试覆盖矩阵

| 类别 | 编号 | 测试用例与验证重点 |
| --- | --- | --- |
| **BPM 引擎 (`bpm`)** | T1 | 入口节点 `AutoSkipped` 自动跳过并触发 `NodeSkipped` 事件，直接进入第 2 节点 |
| **BPM 引擎 (`bpm`)** | T2 | 中间连续跳过多个 `AutoSkipped` 节点；末节点 `AutoSkipped` 时前序有效节点通过即 `TerminalApproved` |
| **BPM 引擎 (`bpm`)** | T3 | 全节点 `AutoSkipped` 在图校验与运行启动阶段均 fail-closed 拒绝 |
| **BPM 引擎 (`bpm`)** | T4 | `ApprovalInstanceAssignee` 反序列化旧版非空字符串 ID 文档与新版 `AutoSkipped(None)` 文档均通过 |
| **工作流 (`erp-workflow` / `erp-approval-runtime`)** | T5 | 非 `SalesReturnCase` 类型配置 `DocumentProcurementOwner` 被定义替换与发布阶段拒绝 |
| **工作流 (`erp-workflow` / `erp-approval-runtime`)** | T6 | `SalesReturnCase` 含 `source_purchase_order_id == Some(po)`：正确解析 `po.owner_user_id`；当负责人为空/停用/缺审批权限时 **严禁** 走 `AUTO_SKIP` 或 `FALLBACK_USER`，直接拒绝提交 |
| **工作流 (`erp-workflow` / `erp-approval-runtime`)** | T7 | `SalesReturnCase` 含 `source_purchase_order_id == None`（纯自有库存）：分别覆盖 `AUTO_SKIP`（跳过）与 `FALLBACK_USER`（指派兜底人），且二次复验时防并发变更 |
| **工作流 (`erp-workflow` / `erp-approval-runtime`)** | T8 | `decision_prepare.rs` 审批通过时通过 `next_effective_node_key` 跳过后续 `AutoSkipped` 节点并正确校验下一有效节点资格 |
| **自动拆单 (`erp-reverse-flow`)** | T9 | 混选「直发 PO1 + 仓发采购预占 PO2 + 仓发自有库存」一次批量提交：原子拆出 3 张独立 `SalesReturnCase`（PO1、PO2 排前，自有库存排后），共享同一 `application_batch_id`，且同批并发提交幂等重放精确返回 3 张单 |
| **自动拆单 (`erp-reverse-flow`)** | T10 | 批内某张分单对应 PO 缺少负责人或未配置兜底时：整批事务原子回滚，0 张残留草稿 |
| **自动拆单 (`erp-reverse-flow`)** | T11 | 单张 `SalesReturnCase` 编辑草稿禁止混入跨采购单明细；存量单来源草稿提交自动回填 `source_purchase_order_id`，存量多来源草稿提交被阻断并给出指引 |
| **闭环补齐 (`erp-reverse-flow`)** | T12 | `NoPhysicalReturn` + 有原采购单：终审过账销售红字 + 派客户财务待办 + 进 `PendingProcurement` 派 `PurchaseReturnArrange`；分别测试「建采购无实物退回终审通过」与「调用 `waive-supplier-recovery`」两种收敛与自动结案路径 |
| **闭环补齐 (`erp-reverse-flow`)** | T13 | `NoPhysicalReturn` + 纯自有库存（`None`）：终审后跳过采购追偿直接财务闭环 |
| **闭环补齐 (`erp-reverse-flow`)** | T14 | 审批中兜底人/跨组采购审批人通过 `DocumentApproval` 任务可只读查询售后单详情与简报，同时严守销售单隐藏隔离 |
| **闭环补齐 (`erp-reverse-flow`)** | T15 | `DirectToSupplier` / `Reship` 阶段原采购调用 `procurement-return`：成功退回 `Rejected`、关闭执行待办、回滚待验收额度；若已发生入库/补发/有效采购退货单则硬校验拒绝退回 |
| **前端与 E2E (`erp-client` / `e2e`)** | T16 | BPM 流程配置器配置「原采购负责人 → 销售部门负责人」并发布；销售单勾选多采购单商品创建预览 2 张拆单卡片并独立调额送审；采购 A 驳回、采购 B 通过后各自独立流转互不影响 |

### 7.4 必过质量门禁命令

1. **BPM 单向边界与唯一 ID 门禁**：
   - `bash backend/scripts/check-bpm-boundaries.sh`
2. **后端全量编译与核心 crate 测试**：
   - `cargo test --manifest-path backend/Cargo.toml -p bpm -p erp-workflow -p erp-approval-runtime -p erp-returns -p erp-reverse-flow -p erp-read-models -p erp-identity`
   - `cargo check --manifest-path backend/Cargo.toml --all-targets`
3. **权限与路由漂移校验**（按仓库已有权限生成/校验脚本执行）：
   - 确认 `policy-permissions.json` 与 `permission-routes.json` 无漂移。
4. **前端静态检查与构建**：
   - `pnpm --dir erp-client lint`
   - `pnpm --dir erp-client build`
5. **E2E 回归**：
   - `pnpm --dir e2e test:e2e`（或对应售后/审批用例集）。

---

## 八、实施阶段关键踩坑备忘录

1. **`check-bpm-boundaries.sh` 禁止符号扫描**：`crates/platform/bpm/src` 下任何文件（包括注释或单测）都不允许出现 `DocumentType`、`WorkItem`、`Executor`、`Instant::now`、`next_id(` 等词；`bpm` 只认不透明字符串 `rule` / `missing_assignee_policy` / `subject_id`。
2. **`bpm` 引擎中的 `AssigneeResolution.subject_id` 校验**：现网 `start.rs:151` 和 `graph/assignment.rs:34` 硬断言 `r.subject_id == instance.started_by.as_str()`。引入单据维度的 `DocumentProcurementOwner` 后，此处必须显式放宽为允许等于 `instance.started_by.as_str()` **或** `instance.subject.subject_id()`，否则运行期启动与还原冻结图必报错。
3. **`decision_prepare.rs` 的下一节点预检**：现网审批通过时会预先重验下一节点审批人资格；若下一节点为 `AUTO_SKIP`，必须通过 `DefinitionGraph::next_effective_node_key` 越过连续跳过节点再预检真正的人工接手节点，避免对已跳过节点的 `None` 参与人做资格校验。
4. **`ApprovalInstanceAssignee` 的字段演进兼容性**：`definition_assignee_participant_id` 和 `current_assignee_participant_id` 改为 `Option<ParticipantId>` 时，MongoDB 存量文档中的非空字符串可直接反序列化为 `Some(ParticipantId)`，无需停机跑存量数据迁移脚本；但需保证 `ensure_unchanged_from_definition` 与所有 `Display`/查询消费方安全处理 `None`。
5. **`uk_sales_return_cases_no` 唯一索引与批量拆单**：多组拆单绝不可复用客户端传入的单个 `return_no`，必须由服务端逐组生成不同单号并前置校验拦截。
6. **`PurchaseReturnOrder(NoPhysicalReturn)` 终审回调防漏**：现网 `purchase_return.rs` 中 `NoPhysicalReturn` 终审分支原先因为 `NoPhysicalReturn` 售后单不进 `PendingProcurement` 而未联动回推原售后单状态；阶段 3 补上无实物采购追偿后，务必在关闭 `PurchaseReturnArrange` 后调用 `sync_sales_return_finance`，否则原售后单将永远滞留在 `PendingProcurement`。
