# 退货/售后单全量接入 BPM 审批与红字应收应付重构方案（阶段 2～4 实施交接规格书）

> 本文档为员工福利 ERP 逆向业务（销售退货/售后、采购退货、红字应收/应付、超收超付闭环）的四阶段架构设计与自包含实施交接规格书。
>
> 后续新会话 Agent 请先核对下方「总体进度看板」与「阶段 1 已落地契约快照」，再严格按所属阶段的精确公式、幂等键、文件清单与验收门禁推进，并在执行前核对「仓库已知历史基线」以免误判。

---

## 总体进度看板

| 阶段 | 核心目标 | 当前状态 | 交接说明 |
| --- | --- | --- | --- |
| **阶段 1：BPM 审批接入** | `SalesReturnCase` / `PurchaseReturnOrder` 升级 `PROCESS_REQUIRED`、草稿/送审/撤回/微调金额、权限审计与前后端闭环 | **已完成并验收通过** | 共 136 个文件变更，前后端门禁全过；见 §三 契约快照 |
| **阶段 2：红字分录与超收超付子账** | 红字减额分录、`over_settled_total` / `over_invoiced_total` / `OverSettled`、共享 Mongo 原子管道、改单差额叠加改造 | **已实现** | 阶段 3 在退货业务事务内调用 `post_sales_return_reduction` 与 `post_purchase_return_reduction` |
| **阶段 3：退货驱动自动记账、结案与 A4 收口** | 退货自动红字过账、补发重新验收结案、留仓自售与少收确认、款票结案、改单履约下限、净履约与净供给进度 | **已实现** | 留仓权限按 §5.2 配置，验收执行 §7.1 |
| **阶段 4：前端全量适配与合同文档收尾** | `erp-client` 净额/超收超付/留仓/少收 UI、清理旧“待改单”文案、更新 `docs/erp-phase-1.md` | **已实现** | 订单详情读取已确认退货量。款票待办按当前子账超额办理，历史待办沿用原处置依据。 |

---

## 一、核心背景与已锁定业务口径

### 1.1 现状问题
1. **前置审核缺失**：`SalesReturnCase`（销售退货/售后单）与 `PurchaseReturnOrder`（采购退货单）原政策均为 `NO_APPROVAL`。销售提交售后后不经审批直接向仓储、采购、财务派发待办，并即时释放发货批次待验收额度；其中「补发/重做」路线全程零审批即可出库扣库存并写额外成本。
2. **退货后强制回头改原单**：原设计中退款/红票仅回冲已收已付/已开已收票金额，不冲减应收/应付总额（`gross_total`），必须依赖销售与采购在财务操作后再发起 `SalesChangeOrder` / `PurchaseChangeOrder` 才能调减总额并结案退货单，流程冗长且违背“原单签约事实冻结、逆向单据独立冲减”的 ERP 规范。

### 1.2 已锁定口径（A1–A4 + 方案 B）
1. **A1（双单据全量接入 BPM）**：`SalesReturnCase` 与 `PurchaseReturnOrder` 均升级为 `PROCESS_REQUIRED`，审批链统一在 `/admin/approval-processes` 配置并发布。
2. **A2（红字冲减金额允许微调）**：两类退货单的红字冲减/退款含税金额默认按 `原含税单价 × 退货数量` 自动带出；提交人可在合法上限内微调（如扣除运费、折损折让）并必填说明，冻结进入 BPM 审批快照，由审批链把关。
3. **A3（岗位分离策略）**：`SalesReturnCase` 与 `PurchaseReturnOrder` 与销售单保持一致，采用 `AllowSubmitterAsApprover`（允许提交人兼任已配置的审批节点）。
4. **A4 + 方案 B（彻底收口、退货不改原单）**：**销售改单**与**采购改单**彻底收口为**履约前变更**（硬校验禁止将数量调减至已履约数量以下）；履约后的退货、拒收、短少、补发一律走退货单，由退货单直接过账红字应收/红字应付并自动驱动财务款票与结案，全程不再回头改原销售单或原采购单。

---

## 二、单据职责边界重划

| 单据 | 改造后定位 | 审批政策 | 核心作用 |
| --- | --- | --- | --- |
| **销售变更单 / 采购变更单** | **履约前**商业条款变更（改价、改交期、增减未发数量、换品、改地址） | `PROCESS_REQUIRED` | 生成新订单修订版本，调整未履约部分总额；禁止调减至已履约量以下 |
| **销售退货/售后单 (`SalesReturnCase`)** | **履约后**退货、拒收、短少、服务不通过、补发/重做 | `PROCESS_REQUIRED` | 原销售单冻结不动；实物/凭据确认后自动写入红字应收并驱动客户侧退款/红票 |
| **采购退货单 (`PurchaseReturnOrder`)** | 公司仓退供应商、客户直退供应商、无实物采购退回 | `PROCESS_REQUIRED` | 原采购单冻结不动；出库/凭据确认后自动写入红字应付并驱动供应商退款/留抵/进项红票 |

---

## 三、阶段 1 已落地契约快照（已完成，供阶段 2～4 直接消费）

### 3.1 BPM 政策、权限、审计与 HTTP 路由
- **审批政策与动作**：`DocumentType::SalesReturnCase`、`DocumentType::PurchaseReturnOrder` 已迁移至 `PROCESS_REQUIRED`（`AllowSubmitterAsApprover`、`SALES_PURCHASE_SNAPSHOT`）；责任角色分别为 `sales_return_case_approver`、`purchase_return_order_approver`；`ApprovalDomainAction::ALL` 已由 52 扩充至 60，包含：
  - `SalesReturnCaseSubmit` / `SalesReturnCaseApprove` / `SalesReturnCaseCancelApproval` / `SalesReturnCaseReject`
  - `PurchaseReturnOrderSubmit` / `PurchaseReturnOrderApprove` / `PurchaseReturnOrderCancelApproval` / `PurchaseReturnOrderReject`
- **新增权限码**：`sales_return_case:submit`、`sales_return_case:cancel_approval`、`purchase_return_order:submit`、`purchase_return_order:cancel_approval`（已同步 `backend/apps/erp-server/testdata/policy-permissions.json` 与 `permission-routes.json`）。
- **新增 HTTP 路由（`backend/apps/erp-server/src/http/routes/returns.rs`）**：
  - `PUT /admin/sales-return-cases/{id}`
  - `POST /admin/sales-return-cases/{id}/submit`
  - `POST /admin/sales-return-cases/{id}/cancel-approval`
  - `PUT /admin/purchase-return-orders/{id}`
  - `POST /admin/purchase-return-orders/{id}/submit`
  - `POST /admin/purchase-return-orders/{id}/cancel-approval`

### 3.2 已落地的实体状态机与阶段 3 预埋字段
- **`SalesReturnCase`**（`backend/crates/domains/erp-returns/src/entity/returns/sales_return_case.rs`）：
  - **状态枚举 (`SalesReturnCaseStatus`)**：`Draft`、`InApproval`、`Rejected`、`PendingWarehouseAcceptance`、`PendingProcurement`、`PendingFinance`、`Processing`、`Completed`、`Voided`。
  - **关键字段**：`approval_subject_version: u32`、`credit_amount: Option<Amount>`、`amount_adjustment_reason: Option<String>`，以及**供阶段 3 直接写入的已过账凭据字段 `credit_posted_amount: Option<Amount>`、`credit_posted_at: Option<Instant>`**；明细 `SalesReturnLine` 含 `reference_unit_price_gross: Option<UnitPrice>`、`line_credit_amount: Option<Amount>`。
  - **副作用隔离**：`Draft` / `InApproval` / `Rejected` 状态不派发下游待办、不释放原发货批次待客户验收额度；仅 BPM 终审通过回调才释放额度并流转。
- **`PurchaseReturnOrder`**（`backend/crates/domains/erp-returns/src/entity/returns/purchase_return_order.rs`）：
  - **模式枚举 (`ReturnMode`)**：`CompanyWarehouseToSupplier`、`DirectToSupplier`、`NoPhysicalReturn`。
  - **状态枚举 (`PurchaseReturnStatus`)**：`Draft`、`InApproval`、`Rejected`、`PendingExecution`、`Returned`、`Completed`、`Voided`。
  - **关键字段**：`approval_subject_version: u32`、`debit_amount: Option<Amount>`、`amount_adjustment_reason: Option<String>`、`supplier_confirmation: Option<String>`，以及**供阶段 3 直接写入的已过账凭据字段 `debit_posted_amount: Option<Amount>`、`debit_posted_at: Option<Instant>`**；明细 `PurchaseReturnLine` 含 `reference_unit_cost_gross: Option<UnitPrice>`、`line_debit_amount: Option<Amount>`。
  - **终审流转现状**：`CompanyWarehouseToSupplier` 通过后进入 `PendingExecution` 并派发仓储出库待办；`DirectToSupplier` / `NoPhysicalReturn` 通过后进入 `Returned`（阶段 3 将在此节点挂入自动成本冲减、红字应付记账、客户侧协同与自动结案）。

### 3.3 前端已落地状态（`erp-client`）
- 已删除原编译期禁审批文件 `sales-return-no-approval.ts`。
- `erp-client/features/sales-orders/`、`erp-client/features/sales-returns/`、`erp-client/features/purchase-orders/`、`erp-client/features/workspace/` 已支持草稿保存、编辑、提交/重提、撤回审批、金额微调与必填调额说明，预览抽屉已嵌入 `<DocumentApprovalArea />`。
- 净额展示、超收超付标识、留仓/少收确认操作以及旧“待改单”文案清理统一留待阶段 4。

---

## 四、阶段 2 实施规格：红字分录与超收超付子账（`erp-finance`、`erp-finance-posting`、`erp-read-models`）

### 4.1 新增红字分录类型与唯一幂等键规格
1. **应收红字分录（`backend/crates/domains/erp-finance/src/entity/receivable/receivable_entry.rs`）**
   - `ReceivableEntryType` 新增变体 `SalesReturnReduction`：
     - `as_str() => "sales_return_reduction"`
     - `label() => "销售退货红字冲减"`
     - `validate_direction_consistency`：固定要求 `EntryDirection::Decrease`（与 `VoidReduction` / `Refund` / `Reversal` 同组）。
   - **唯一幂等键字段约定**（受 `uk_receivable_entries_identity` 约束：`(receivable_account_id, source_fact_type, source_document_id, source_revision_id, entry_type, source_sequence)`）：
     - `source_fact_type = "sales_return_case"`
     - `source_document_id = sales_return_case_id`
     - `source_revision_id = sales_return_case_id`（单张售后单至多过账一笔红字分录）
     - `entry_type = ReceivableEntryType::SalesReturnReduction`
     - `source_sequence = 1`
2. **应付红字分录（`backend/crates/domains/erp-finance/src/entity/payable/payable_entry.rs`）**
   - `PayableEntryType` 新增变体 `PurchaseReturnReduction`：
     - `as_str() => "purchase_return_reduction"`
     - `label() => "采购退货红字冲减"`
     - `validate_direction_consistency`：固定要求 `EntryDirection::Decrease`（与 `SupplierRefund` / `Reversal` 同组）。
   - **唯一幂等键字段约定**（受 `uk_payable_entries_identity` 约束）：
     - `source_fact_type = "purchase_return_order"`
     - `source_document_id = purchase_return_order_id`
     - `source_revision_id = purchase_return_order_id`
     - `entry_type = PayableEntryType::PurchaseReturnReduction`
     - `source_sequence = 1`

### 4.2 子账实体扩展、存量文档兼容与状态派生规则
修改文件：`backend/crates/domains/erp-finance/src/entity/receivable/receivable_account.rs` 与 `backend/crates/domains/erp-finance/src/entity/payable/payable_account.rs`。

1. **新增全非负派生金额字段（必须加 `#[serde(default)]` 兼容缺失字段的存量 MongoDB 文档，缺省为 `Amount::zero()`）**：
   - `over_settled_total: Amount` = `max(settled_total - gross_total, 0)`（应收：超收待退客户；应付：超付待供应商退款或留抵）
   - `over_invoiced_total: Amount` = `max(invoiced_total - invoiceable_total, 0)`（应收：超开待销项红票；应付：超收待进项红票）
   - 保持 `open_total` = `max(gross_total - settled_total, 0)`、`open_invoiceable_total` = `max(invoiceable_total - invoiced_total, 0)`。
   - **同步更新手工 `PartialEq` 实现**，将 `over_settled_total` 与 `over_invoiced_total` 纳入比较。
2. **新增子账状态变体 `OverSettled`**：
   - `ReceivableAccountStatus::OverSettled`：`as_str() => "over_settled"`，`label() => "超收待退"`
   - `PayableAccountStatus::OverSettled`：`as_str() => "over_settled"`，`label() => "超付待退"`
   - **`derive_status(open_total, settled_total, over_settled_total)` 精确优先级**：
     1. `over_settled_total > 0` → `OverSettled`
     2. 否则 `open_total == 0` → `Settled`
     3. 否则 `settled_total == 0` → `Open`
     4. 其余 → `PartiallySettled`
   - `is_settled()` 维持 `self.stable.status() == Settled`，因此 `OverSettled` 自动判定为未结清（`false`）。
3. **总额校验分模式设计**：
   - **新建 (`new`) 与严格正向校检**：仍检查四项总额非负且 `settled_total <= gross_total`、`invoiced_total <= invoiceable_total`（初始化与无超额路径不变）。
   - **退货红字及允许超收超票路径（如新增 `apply_sales_return_reduction` / `apply_purchase_return_reduction` 及 `recompute_totals_allowing_over`）**：
     - 仅校验 `gross_total`、`settled_total`、`invoiceable_total`、`invoiced_total` 均非负；
     - **解除** `settled_total <= gross_total` 与 `invoiced_total <= invoiceable_total` 阻断；
     - 确定性重算 `(open_total, over_settled_total)`、` (open_invoiceable_total, over_invoiced_total)` 并调用 `derive_status` 刷新状态。
   - **注意 `sync_totals`**：如果外部（例如退款或测试）调用 `sync_totals`，需确保不会意外把已处于合法 `OverSettled` / `over_invoiced` 扣减路径卡死；建议保留严格模式供正向前置校验使用，回冲/红字后重算使用 `recompute_totals_allowing_over`。

### 4.3 共享 MongoDB 原子管道规格（`erp-finance/src/repository/progress.rs` 及仓储调用方）
1. **`progress_pipeline` 升级规格**：
   - **不得依赖读取文档内原有的 `over_*` 字段做增减**（否则存量 MongoDB 文档缺少该字段时会出现 `null` 算术错误）；必须直接根据更新后的 `new_progress` 与 `total_field` 重算非负双字段：
     - `new_progress = if increase { $add: ["$" + progress_field, amount] } else { $subtract: ["$" + progress_field, amount] }`
     - `raw_open = { "$subtract": ["$" + total_field, &new_progress] }`
     - `raw_over = { "$subtract": [&new_progress, "$" + total_field] }`
     - `new_open = { "$cond": [{ "$gt": [&raw_open, { "$toDecimal": "0" }] }, &raw_open, { "$toDecimal": "0" }] }`
     - `new_over = { "$cond": [{ "$gt": [&raw_over, { "$toDecimal": "0" }] }, &raw_over, { "$toDecimal": "0" }] }`
   - 写回字段：
     - 当 `progress_field == "settled_total"` 时：写 `settled_total`、`open_total`、`over_settled_total`，并按精确优先级派生 `status`：
       - `$gt: [new_over, 0]` → `"over_settled"`
       - 否则 `$eq: [new_open, 0]` → `"settled"`
       - 否则 `$eq: [new_progress, 0]` → `"open"`
       - 否则 → `"partially_settled"`
     - 当 `progress_field == "invoiced_total"` 时：写 `invoiced_total`、`open_invoiceable_total`、`over_invoiced_total`，不改 `status`。
2. **并发写守卫语义**：
   - 正向核销 `apply_settlement`：`settled_total + amount <= gross_total`（应付侧另含 `$lte: [amount, { "$subtract": ["$open_total", "$payment_request_reserved_total"] }]`）——处于 `OverSettled`（`settled_total > gross_total`）时条件必为假，拒绝继续正向核销。
   - 反向核销 `revert_settlement`（退款 / 留抵 / 冲正）：守卫为 `$gte: ["$settled_total", amount]`；扣减 `settled_total` 后，`progress_pipeline` 会优先消减 `over_settled_total`，归零时状态切回 `"settled"`，绝不会错误把 `open_total` 弹成正数；继续超额退回（`settled_total < gross_total`）时 `open_total` 才重新变为正数。
   - 正向开票/收票 `invoicing_guard`：`invoiced_total + amount <= invoiceable_total`——超开/超收状态拒绝继续蓝票。
   - 红票 `revert_invoicing`：守卫为 `$gte: ["$invoiced_total", amount]`，管道优先消减 `over_invoiced_total`。
3. **同步更新仓库单测**：`repository/receivable/account/tests.rs`、`repository/payable/account/tests.rs`、`repository/invoicing.rs` 中的管道结构断言。

### 4.4 红字过账领域服务（新增供阶段 3 在业务事务内调用）
1. **销售退货红字应收服务（新增 `backend/crates/domains/erp-finance/src/service/receivable/sales_return_reduction.rs`）**
   - 输入结构 `SalesReturnReductionInput`：`sales_order_id: SalesOrderId`、`sales_return_case_id: SalesReturnCaseId`、`reduction_amount: Amount`、`posted_at: Instant`、`updated_by: String`。
   - 校验与执行（复用调用方 `executor`，不另开事务）：
     1. 校验 `reduction_amount > Amount::zero()`；
     2. 通过 `find_primary_by_sales_order` 读取主应收子账；缺失报 `BusinessLogicError`；
     3. 校验 `reduction_amount <= account.gross_total` 且 `reduction_amount <= account.invoiceable_total`（不得把总额冲成负数）；
     4. **在途开票申请占用守卫（与采购付款申请守卫对齐，防止开票死锁）**：
        - `new_open_invoiceable = max(account.invoiceable_total - reduction_amount - account.invoiced_total, 0)`
        - 硬校验 `new_open_invoiceable >= invoice_request_reserved_total`（在途 `InApproval` / `Approved` 剩余未开票申请占用合计）；若不足则拒绝并提示先撤回审批中申请或关闭已批准的开票申请释放未开票额度；
        - 同步为 `SalesInvoiceRequest` 新增 `Closed`（`"closed"` / `"已关闭"`）终态与 `POST /admin/sales-invoice-requests/{id}/close` 关闭命令，允许对 `Approved` 申请关闭未开票部分、记录 `closed_amount` / `close_reason`、释放额度并终结关联开票待办；
     5. 调用实体方法下调 `gross_total -= reduction_amount`、`invoiceable_total -= reduction_amount`，重算 `open_total`、`over_settled_total`、`open_invoiceable_total`、`over_invoiced_total` 与 `status`；
     6. 构造 `ReceivableEntry`（`SalesReturnReduction` + `Decrease`，幂等键按 §4.1）写入 `receivable_entries`，并 CAS 更新 `receivable_accounts`；
     7. 返回更新后的 `ReceivableAccount`（供调用方据此读取 `over_settled_total` 与 `over_invoiced_total`）。
2. **采购退货红字应付服务（新增 `backend/crates/domains/erp-finance/src/service/payable/purchase_return_reduction.rs`）**
   - 输入结构 `PurchaseReturnReductionInput`：`purchase_order_id: PurchaseOrderId`、`supplier_id: SupplierAccountId`、`purchase_return_order_id: PurchaseReturnOrderId`、`reduction_amount: Amount`、`posted_at: Instant`、`updated_by: String`。
   - 校验与执行（复用调用方 `executor`）：
     1. 校验 `reduction_amount > Amount::zero()`；
     2. 通过 `find_by_purchase_order` 读取应付子账并核对 `supplier_id`；
     3. 校验 `reduction_amount <= account.gross_total` 且 `reduction_amount <= account.invoiceable_total`；
     4. **修正后的在途付款申请守卫（关键口径，避免堵死已全额付款场景）**：
        - `new_gross = account.gross_total - reduction_amount`
        - `new_open = max(new_gross - account.settled_total, 0)`
        - 硬校验 **`new_open >= account.payment_request_reserved_total`**（当存在尚未付款的在途付款申请占用且退货后剩余未付余额不足覆盖该占用时拒绝，提示先释放/关闭在途付款申请；若 `payment_request_reserved_total == 0`，即使已全额付款使 `settled_total > new_gross`，`new_open == 0 >= 0` 仍放行并进入 `OverSettled`）；
     5. 下调 `gross_total` 与 `invoiceable_total` 并重算 `open_total`、`over_settled_total`、`open_invoiceable_total`、`over_invoiced_total` 与 `status`；
     6. 构造 `PayableEntry`（`PurchaseReturnReduction` + `Decrease`，幂等键按 §4.1）写入 `payable_entries`，并 CAS 更新 `payable_accounts`；
     7. 返回更新后的 `PayableAccount`。

### 4.5 退货红字与“后续履约前改单”并存的差额叠加改造（防覆盖 Bug 关键口径）
> 现网 `sales_change.rs` 与 `payable_account.rs::apply_purchase_change` 直接用新版本总额覆盖 `gross_total`（且采购侧硬校验 `self.gross_total == base_gross`）。如果订单先发生过部分退货红字，后续又对未履约部分改单，必须改为按差额 `delta` 增量调整，否则会报错或将已记红字覆盖抹掉。

1. **销售变更改造（`erp-finance/src/entity/receivable/sales_change_delta.rs`、`erp-finance/src/service/receivable/sales_change.rs`）**：
   - 计算版本差额 `delta = input.new_gross - input.current_gross`；零差额仍不写分录；
   - 将差额叠加到当前子账净额：`target_gross = account.gross_total + delta`、`target_invoiceable = account.invoiceable_total + delta`（替换原有直接覆盖 `input.new_gross`）；
   - 校验 `target_gross >= 0`、`target_invoiceable >= 0`；在 `delta < 0` 时若产生 `settled_total > target_gross` 或 `invoiced_total > target_invoiceable` 仍拒绝（履约前调减不允许借改单制造超收超票；已处于 `OverSettled` 时若增额 `delta > 0` 需按规则消减超收，若减额 `delta < 0` 则拒绝并提示先退超收）。
2. **采购变更改造（`erp-finance/src/entity/payable/payable_account.rs`、`erp-finance/src/service/payable/purchase_change.rs`）**：
   - `apply_purchase_change` 移除 `self.gross_total != base_gross` 相等硬断言；改为计算 `delta = new_gross - base_gross` 并叠加：`target_gross = self.gross_total + delta`、`target_invoiceable = self.invoiceable_total + delta`；
   - 校验 `target_gross >= 0`、`target_invoiceable >= 0`；在 `delta < 0` 时校验 `target_gross >= self.settled_total`、`target_invoiceable >= self.invoiced_total` 且 `max(target_gross - self.settled_total, 0) >= self.payment_request_reserved_total`；
   - 同步修正提交前预检方法 `ensure_purchase_change_amount`（接收 `base_gross` 与 `new_gross` 计算 `delta` 后再按子账净额校验），保证预检与生效逻辑完全一致。

### 4.6 阶段 2 DTO、投影与读模型同步适配清单
- `erp-finance/src/dto/receivable/query.rs`（`ReceivableAccountSummaryView` 及相关视图）、`erp-finance/src/dto/payable/account.rs`（`PayableAccountSummaryView`）：透出 `over_settled_total`、`over_invoiced_total`。
- `erp-finance/src/repository/{receivable,payable}/account/{mod,query}.rs`（`ReceivableAccountRow`、`PayableAccountRow` 及投影字段列表）：补充 `over_settled_total`、`over_invoiced_total`（兼容缺省存量文档）。
- `erp-read-models/src/finance/`（`funds_scope/receivable/*`、`funds_scope/payable.rs`、`funds_scope/rows*`、`sales_money_progress/*`）与 `erp-read-models/src/purchase_center/query.rs`：适配新枚举变体 `OverSettled`、`SalesReturnReduction`、`PurchaseReturnReduction`；**检查销售回款进度派生：存在 `over_settled_total > 0`（`OverSettled`）时，销售单 `CollectionProgress` 不得标为 `Settled`**。
- `erp-server/src/http/handler/{receivable,payable}/` 及全仓 exhaustive `match` 编译适配。

### 4.7 阶段 2 单元测试覆盖矩阵
- 正常核销、逆向冲正、蓝票/红票流程回归；
- 退货红字四场景：未收未付保持 `Open`、部分收付转为 `PartiallySettled` 或刚好清零 `Settled`、全额或超额收付转为 `OverSettled`（`open_total == 0 && over_settled_total > 0 && !is_settled()`）、超开超收票（`open_invoiceable_total == 0 && over_invoiced_total > 0`）；
- `progress_pipeline` 配合条件写入守卫，在超收或超付时拒绝 `apply_settlement`，在超开或超收票时拒绝 `apply_invoicing`。`revert_settlement` / `revert_invoicing` 分别优先冲减款项或票据超额。款项超额归零且开放余额为零时，子账状态切换为 `settled`；
- 在途付款申请守卫：有占用且 `new_open < reserved` 时拒绝；`reserved == 0` 且已全额付款时允许过账并进入 `OverSettled`；
- 退货红字后再发起销售/采购改单：差额叠加后不丢失之前退货红字；
- 缺少 `over_settled_total` / `over_invoiced_total` 的存量 Mongo 文档反序列化及 `progress_pipeline` 兼容测试。

---

## 五、阶段 3 实施规格：四条路线自动记账、全自动结案与 A4 收口

### 5.1 四条路线精确时序与自动红字过账（`erp-reverse-flow`）
每次退货红字自动过账必须在业务同一数据库事务内完成，并把实际过账金额和时间戳写入 `SalesReturnCase::credit_posted_amount` / `credit_posted_at`（通过 `SalesReturnCase` 状态/字段更新方法）及 `PurchaseReturnOrder::debit_posted_amount` / `debit_posted_at`：

1. **路线 1：退公司仓（`ReturnRoute::CompanyWarehouse` + `ResolutionMode::ReturnRefund`）**
   - `SalesReturnCase` BPM 终审通过 → `PendingWarehouseAcceptance`，释放发货批次待验收额度，派 `SalesReturnWarehouseInspection`。
   - 仓储执行 `warehouse-inspect`（过账 `SalesReturnIn` + 成本冲减）：
     - **足额收货（所有明细 `received_quantity == requested_quantity`）**：
       - 金额取已审批 `case.credit_amount`，正数在同事务写 `SalesReturnReduction`。零额只记录确认凭据。两者均写入 `credit_posted_amount` / `credit_posted_at`；
       - 根据更新后的主 `ReceivableAccount`：`over_settled_total > 0` 派 `SalesReturnCustomerRefund`、`over_invoiced_total > 0` 派 `SalesReturnRedInvoice`；
       - 若存在关联采购单，按受影响行派 `PurchaseReturnArrange`；推进状态并触发 §5.3 自动结案检查。
     - **少收（任一明细 `received_quantity < requested_quantity`）**：
       - 推进至 `SalesReturnCaseStatus::Processing` 等待人工核对实收差异，**暂不自动写红字**；待经 §5.2 `confirm-credit` 接口确认后再写入红字并派发财务/采购待办。
   - 采购承接退公司仓后续处置：
     - **留仓自售**：调用 §5.2 `keep-in-warehouse` 接口，关闭 `PurchaseReturnArrange`，不减采购应付，触发 `SalesReturnCase` 自动结案检查。
     - **退回供应商**：创建 `PurchaseReturnOrder(CompanyWarehouseToSupplier)` 并经 BPM 终审通过 → `PendingExecution`（派 `PurchaseReturnOutbound`）→ 仓储执行 `outbound`（过账 `PurchaseReturnOut` + 成本冲减）→ **同事务调用 `PurchaseReturnReduction`（按已审批 `debit_amount`）**、写入 `debit_posted_amount` / `debit_posted_at`、推进至 `Returned`、触发 §5.3 应付财务待办同步 + 付款安排同步 + 自动结案检查。
2. **路线 2：客户直退供应商（`ReturnRoute::DirectToSupplier` + `ResolutionMode::ReturnRefund`）**
   - `SalesReturnCase` BPM 终审通过 → `PendingProcurement`，派 `PurchaseDirectReturn`。
   - 采购通过 `POST /admin/purchase-direct-return-tasks/{id}/confirm` 核实凭据并提交 `PurchaseReturnOrder(DirectToSupplier)` 进入 BPM。
   - `PurchaseReturnOrder` BPM 终审通过回调（`erp-reverse-flow/src/reverse_flow/approval_outcome.rs`）：
     - 同事务推进 `PurchaseReturnOrder` 至 `Returned`、写直退成本冲减、调用 `PurchaseReturnReduction`（按 `debit_amount`）并写入 `debit_posted_amount` / `debit_posted_at`；
     - 同事务同步为关联 `SalesReturnCase` 调用 `SalesReturnReduction`（若 `credit_posted_at.is_none()`，按 `case.credit_amount`）并写入 `credit_posted_amount` / `credit_posted_at`；
     - 分别按双侧子账 `over_settled_total` / `over_invoiced_total` 派发客户与供应商财务待办，并执行双方自动结案检查。
3. **路线 3：无实物退回（`ReturnRoute::NoPhysicalReturn` + `ResolutionMode::ReturnRefund`）**
   - `SalesReturnCase` BPM 终审通过回调：同事务写电子/服务成本冲减（如有）+ 调用 `SalesReturnReduction`（按 `credit_amount`）+ 写入 `credit_posted_amount` / `credit_posted_at` + 按 `ReceivableAccount` 派客户财务待办 + 检查 `SalesReturnCase` 自动结案。
   - 供应商侧若需同步退减：采购创建 `PurchaseReturnOrder(NoPhysicalReturn)` → BPM 终审通过回调：同事务推进 `Returned` + 写无实物成本冲减 + 调用 `PurchaseReturnReduction`（按 `debit_amount`）+ 写入 `debit_posted_amount` / `debit_posted_at` + 按 `PayableAccount` 派供应商财务待办 + 刷新付款安排 + 检查自动结案。
4. **路线 4：补发/重做（`ResolutionMode::Reship`）**
   - 仅 BPM 终审通过后派发 `SalesReturnReshipExecution` 并允许补发/出库与额外成本写入；全程不写红字应收/应付。

### 5.2 阶段 3 新增接口、权限与实体字段契约
1. **留仓自售确认接口**
   - **路由**：`POST /admin/sales-return-cases/{id}/keep-in-warehouse`
   - **权限码**：新增 `sales_return_case:keep_in_warehouse`（同步更新 `erp-permissions`、`erp-audit`、`erp-server` 路由与 `permission-routes.json` / `policy-permissions.json`，并通过 `generate-permissions.py` 与漂移检查）。
   - **上线授权**：在角色管理中向负责留仓处置的现有采购角色授予 `sales_return_case:keep_in_warehouse`，并保留关联采购单的对象访问范围。新建内置采购角色从模板取得该权限。
   - **实体扩展（`SalesReturnCase`，均带 `#[serde(default, skip_serializing_if = "Option::is_none")]`）**：
     - `keep_in_warehouse_confirmed_at: Option<Instant>`
     - `keep_in_warehouse_confirmed_by: Option<String>`
     - `keep_in_warehouse_note: Option<String>`
   - **前置校验与幂等**：仅允许 `ReturnRoute::CompanyWarehouse` + `ReturnRefund` 且已完成入仓验收（不存在开放 `SalesReturnWarehouseInspection`）、且不存在未作废的关联 `PurchaseReturnOrder`；已确认留仓幂等返回；写入确认字段并关闭 `PurchaseReturnArrange` 待办，随后执行 `SalesReturnCase` 自动结案检查。
2. **少收差异确认红字过账接口**
   - **路由**：`POST /admin/sales-return-cases/{id}/confirm-credit`
   - **权限码**：复用 `SALES_RETURN_SALES_RETURN_CASE_COMPLETE`（或要求具有销售单操作授权）
   - **请求载荷**：`{ idempotency_key: String, credit_amount?: Amount, adjustment_reason?: String }`
     - 若未传 `credit_amount`，按各行实际入库量 `received_quantity × reference_unit_price_gross` 重算；若传入则校验 `0 < credit_amount <= 原已审批 credit_amount`（防止少收反超原审上限）且调额时必填说明。
   - **行为**：仅允许 `SalesReturnCaseStatus::Processing` 且 `credit_posted_at.is_none()`；核定后同事务调用 `SalesReturnReduction`、写 `credit_posted_amount` / `credit_posted_at`、派发客户财务待办及关联 `PurchaseReturnArrange`（如未派），并执行自动结案检查。

### 5.3 财务联动与全自动结案闭环规格
1. **供应商退货财务待办同步（`erp-procure-to-pay/src/procure_to_pay/return_finance.rs`）**
   - 重写 `sync_return_finance` / `sync_return_accounts`：解除对 `PurchaseSourceUpdate` 与 `direct_return_plan` 的依赖，直接依据 `PayableAccount.over_settled_total` 与 `PayableAccount.over_invoiced_total` 维护采购单下 `PurchaseReturnRefund` 与 `PurchaseReturnInvoice` 待办（> 0 时创建/更新待办摘要，归零时调用 `complete_when_return_settled` 自动完成），并调用 `sync_payment_arrangement`。
2. **供应商退款/留抵校验改造（`erp-reverse-flow/src/reverse_flow/return_settlement.rs`）**
   - 新流程中 `SupplierRefund`（关联采购单退货）解除对 `PurchaseSourceUpdate.return_settlement` 的强制前置依赖：
     - 若存在绑定历史 `settlement_decision_key` 且未完结的旧方案，兼容既有校验；
     - 其余绑定采购单/采购退货单的供应商退款与留抵，直接校验 `PayableAccount.over_settled_total`（扣除同采购单尚未过账的在途退款申请/审批中单据总额），并引用已审批 `PurchaseReturnOrder.supplier_confirmation` 作为确认依据。
3. **跨模块自动结案统一触发器（新增于 `erp-reverse-flow`，并在红票过账 `erp-finance-posting/src/finance_posting/receivable/red_invoice.rs` 通过依赖/回调触发）**
   - **触发点（全覆盖，均在同一数据库事务内执行）**：
     1. 写入 `SalesReturnReduction` / `PurchaseReturnReduction` 后；
     2. 客户退款过账（`customer_refund`）后；
     3. 销项红票过账与进项红票过账（`red_invoice.rs`）后；
     4. 供应商退款 / 留抵过账（`supplier_refund`）后；
     5. 收付款冲正过账（`ReceiptReversal` / `PaymentReversal`）后；
     6. 采购确认「留仓自售」（`keep-in-warehouse`）后；
     7. 履约前改单叠加应收或应付差额后，按更新后的超额余额同步相关待办及退货结案。
   - **精确自动结案判定条件**：
     - **`PurchaseReturnOrder` 自动推进至 `Completed`**（全部满足）：
       1. 状态为 `Returned` 且 `debit_posted_at.is_some()`；
       2. 来源 `PayableAccount.over_settled_total == 0` 且 `over_invoiced_total == 0`；
       3. 不存在关于本采购退货单/本采购单的开放 `PurchaseReturnRefund`、`PurchaseReturnInvoice` 待办（超额归零时须先同事务关闭待办）。
     - **`SalesReturnCase` 自动推进至 `Completed`**（全部满足）：
       - `Reship` 模式：补发执行完毕且客户重新验收闭环（保留既有条件）；
       - `ReturnRefund` 模式公共必要条件：`credit_posted_at.is_some()`，且主 `ReceivableAccount.over_settled_total == 0` 且 `over_invoiced_total == 0`，且不存在开放的 `SalesReturnCustomerRefund`、`SalesReturnRedInvoice`、`SalesReturnWarehouseInspection` 待办；
       - `ReturnRefund` 路线附加条件：
         - `NoPhysicalReturn`：满足公共条件即自动结案；
         - `DirectToSupplier`：满足公共条件且关联直退 `PurchaseReturnOrder` 已提交并获 BPM 审批通过（**不阻塞等待供应商退款完成**，客户侧与供应商侧款票独立闭环）；
         - `CompanyWarehouse`：满足公共条件，且若存在需采购处置的实收采购来源，须 `keep_in_warehouse_confirmed_at.is_some()` 或已关联审批通过的 `PurchaseReturnOrder`（草稿/审批中/驳回不满足结案条件，也不关闭 `PurchaseReturnArrange`），且不存在开放 `PurchaseReturnArrange` 待办；纯现有库存履约或实收为零的退公司仓售后单跳过采购处置，确认红字后直接进入财务款票或自动结案。

### 5.4 A4 收口、旧入口处置与原单进度/结案联动
1. **销售改单硬校验（A4，`erp-order-to-cash/src/sales_change/`）**
   - 在提交预检与 `posting.rs` 生效事务内双保险校验：按稳定 `sales_order_line_id` 汇总累计已履约数量（仓发发货 + 供应商直发 + 非失败电子交付 + 非失败线下服务，**明确剔除补发/重做 `is_reship == true` 批次**）。
   - 硬校验 `改后数量 >= 已履约数量`，低于时返回明确业务错误，引导走销售退货/售后单。
2. **采购改单解耦与旧入口处置清单**
   - `erp-procure-to-pay/src/procure_to_pay/change/posting.rs`：移除对 `return_completion::complete_settled_returns` 的调用；退货单结案不再依赖采购改单。
   - `POST /admin/purchase-orders/{id}/direct-returns`（旧“基于销售改单减量后直退”写入口）：**停写下线**（返回 `BusinessLogicError` 提示改走售后单 `SalesReturnCase` + `PurchaseReturnOrder` 流程；读模型保留历史直退记录兼容显示）。
   - `POST /admin/purchase-orders/{id}/return-finance/sync`：按 `PayableAccount.over_settled_total` / `over_invoiced_total` 同步财务任务及付款安排。请求无需提交处置方案。
   - `ReturnSettlementDecision`（`erp-procurement/src/entity/purchase_order/return_settlement.rs`）：保留结构体反序列化以兼容存量 `purchase_source_updates` 文档，不再要求新业务流程写入。
   - `erp-returns/src/service/direct_return_completion.rs`：保留 `evaluate_sales_return_gross_valuation` 估值能力，淘汰基于 `SalesChangeOrder` 的退货结案判定。
3. **原单履约进度、结案与净供给公式**
   - **销售履约进度（`erp-read-models/src/fulfillment_center/repository.rs::load_customer_acceptance_progress`）**：
     - `净应履约量 = 当前销售版本行数量 - 已过账/已完成 ReturnRefund 销售退货数量`（排除 `Reship` 与 `Draft`/`InApproval`/`Rejected`/`Voided`）。
     - 每行净客户验收量 `>= 净应履约量`（含净应履约量为 0）时 `FulfillmentProgress::Completed`。
   - **销售单结案条件（`erp-sales/src/entity/sales_order/closure.rs::SalesOrderClosureFacts::assess` 及调用方）**：
     - **修复原 `settled_total >= gross_total` 误判漏洞**：改为要求全部未删除应收子账满足 `open_total == 0 && over_settled_total == 0`（超收未退客户时禁止结案销售单）；
     - 存在任何未 `Completed` 且未 `Voided` 的 `SalesReturnCase` 时禁止结案销售单。
   - **采购供给覆盖与入库进度（`erp-read-models/src/purchase_center/{change_bounds,source_impact}.rs`、`erp-procurement`）**：
     - `销售净需求 = 销售当前生效量 - 已确认销售退货量`；
     - `采购净供给 = 采购当前生效量 - 已确认采购退货量`；
     - 仓库入库进度 `receipt_progress` 同步扣减已确认采购退货量。

---

## 六、阶段 4 实施规格：前端全量适配与合同文档收尾

### 6.1 前端（`erp-client`）文件级适配清单
1. **应收与应付视图超收/超付适配**：
   - `erp-client/features/customer-receivables/`（`api/mappers.ts`、`components/scoped-columns.tsx`、列表筛选及详情弹窗）：
     - 增加 `over_settled` 状态映射与徽标（“超收待退”），展示 `over_settled_total`（超收待退客户）与 `over_invoiced_total`（超开待红票），并提供快捷发起退款/红票引导。
   - `erp-client/features/supplier-payables/`（`api/mappers.ts`、列表与详情组件）：
     - 增加 `over_settled` 状态映射与徽标（“超付待退”），展示 `over_settled_total`（超付待供应商退款或留抵）与 `over_invoiced_total`（超收待进项红票）。
2. **销售单与售后工作台净额及闭环操作**：
   - `erp-client/features/sales-orders/` & `erp-client/features/sales-returns/`：
     - 销售订单明细展示「原订 / 已退 / 净有效」；
     - 售后详情/抽屉展示 `creditPostedAmount` / `creditPostedAt`；
     - 补齐 `Processing` 状态下的「确认少收红字过账」（对接 `POST /admin/sales-return-cases/{id}/confirm-credit`）与采购侧「留仓自售确认」（对接 `POST /admin/sales-return-cases/{id}/keep-in-warehouse`）操作入口。
     - 售后详情按当前操作者及单据状态返回 `can_confirm_credit`、`can_keep_in_warehouse` 和可计算的 `default_credit_amount`。提交时在业务事务内复验资格与金额。
3. **采购单详情净额与旧入口清理**：
   - `erp-client/features/purchase-orders/`（`types.ts`、`components/purchase-order-execution-funds.tsx`、`components/purchase-source-update-workspace.tsx`、`components/purchase-order-detail-header.tsx` 等）：
     - 明细展示「原采 / 已退 / 净有效」，资金区适配 `over_settled` 状态；
     - 移除/下线基于销售改单减量直退的旧提交入口及旧“先改单后退货/先提交处置方案”指引文案。
4. **全局过时文案清理**：
   - 修改 `erp-client/features/invoice-requests/components/request-detail.tsx`（原 `pending_finance: "待改单及款票"` 改为 `"待财务款票"`）；
   - 全量检索 `待改单`、`请先发起改单`、`returnSettlement` 等残留文本并按新流程口径清理。

红字过账产生的款票待办使用子账超额余额。办理界面以对应超额和原收付款或蓝票可冲额度中的较小值作为单次金额上限。采购退款和留抵共用超付额度，并扣除审批中已占用的金额。

### 6.2 一期合同文档修订（`docs/erp-phase-1.md`）
- `### 6.3 异常处理单据`：更新销售/采购变更单为履约前商业变更，`SalesReturnCase` 与 `PurchaseReturnOrder` 为 `PROCESS_REQUIRED`。
- `#### 6.5.1 销售变更`、`#### 6.5.2 采购变更`：写明硬校验禁止将数量调减至已履约数量以下，不再承载履约后退货减量。
- `#### 6.5.3 履约异常、补发、退货与拒收`：更新时序图与执行口径，替换“退货后走销售/采购改单”旧表述，写明 BPM 审批 + 红字应收/应付 + 留仓自售 + 自动结案闭环。
- `#### 6.5.4 资金与发票纠错`：补充退货红字导致超收/超付/超票后的抵消闭环说明。

---

## 七、分阶段验收门禁与仓库已知历史基线

### 7.1 各阶段统一验收门禁

| 阶段 | 强制门禁命令 |
| --- | --- |
| **阶段 2** | `cd backend && cargo fmt --all -- --check && cargo clippy --no-deps -p erp-finance -p erp-finance-posting -p erp-read-models -p erp-server --all-targets --locked -- -D warnings` + 对应 crate `env -u ERP_TEST_MONGO_URI cargo test ... --lib --locked`（覆盖 §4.7 全量单测）+ `git diff --check` |
| **阶段 3** | `cd backend && cargo fmt --all -- --check && ./scripts/check-permissions-drift.sh && ./scripts/check-bpm-boundaries.sh` + 受影响 crate（`erp-permissions`、`erp-audit`、`erp-identity`、`erp-returns`、`erp-reverse-flow`、`erp-finance`、`erp-finance-posting`、`erp-fulfillment-execution`、`erp-order-to-cash`、`erp-procure-to-pay`、`erp-sales`、`erp-procurement`、`erp-read-models`、`erp-server`）`cargo clippy --no-deps --all-targets --locked -- -D warnings` 与 `cargo test --lib --locked` + `git diff --check` |
| **阶段 4** | `cd erp-client && npm run format && npm run lint && npm run lint:fixed-decimal && npm run lint:feature-cycles && npm run lint:ui-theme && npm run format:check && npx tsc --noEmit` + `git diff --check` |

### 7.2 仓库已知无关历史基线问题（勿误判为回归）
后续 Agent 在运行全局检查时，若遇到以下 4 类仓库 `HEAD` 上原有的历史存量问题，**无需因之阻塞或顺手大规模重构无关模块**，但必须确保自己改动的代码**不新增任何同类违规或失败**：
1. **`erp-server` 策略白名单快照测试**：`http::handler::access_control::policy_bundle::catalog_tests::generated_policy_whitelist_matches_the_frozen_baseline` 因历史提交 `f036da7ef` 移除 `permission:*` / `user_role:*` 时未同步冻结清单而失败；排查新权限时需使用 `-- --skip generated_policy_whitelist_matches_the_frozen_baseline`，同时确保 `./scripts/check-permissions-drift.sh` 严格通过。
2. **`erp-finance` 2 条存量测试**：`service::receivable::customer_receipt_commit::tests::{prepare_rejects_both_provided, prepare_rejects_version_zero}` 属未修改文件上的存量文案断言失败（其余测试应全部通过）。
3. **`erp-procure-to-pay` 2 条存量测试**：源于历史提交 `19fc794ae` 的 2 条错误文案断言差异；阶段 3 验证 `erp-procure-to-pay` 时需逐一比对失败项是否为原有 2 条。
4. **`./scripts/check-domain-boundaries.sh --cutover` 27 项历史存量与部分 crate 存量 Clippy**：工作区当前存在 27 项原有原始 Mongo 合规存量报错（分布于 `erp-read-models/src/finance/supplier_deposits.rs`、`erp-read-models/src/returns_center/{customer_refund,sales_return}.rs`、`erp-returns/src/service/direct_return_completion.rs`、`erp-sales/src/entity/sales_order/pricing_mode.rs`、`erp-supplier-orders/src/supplier_after_sales/linkage.rs`），以及 `erp-workflow/src/service/approval/decision_apply.rs` 与 `erp-read-models` 存量文件中的 clippy lint。新增或改动代码应保持 0 违规、0 新 lint。
