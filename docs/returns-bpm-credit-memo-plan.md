# 退货/售后单全量接入 BPM 审批与红字应收应付重构方案

> 本文档为员工福利 ERP 逆向业务（销售退货/售后、采购退货、红字应收/应付、超收超付闭环）的四阶段架构设计与实施合同。

## 一、核心背景与已锁定业务口径

### 1.1 现状问题
1. **前置审核缺失**：`SalesReturnCase`（销售退货/售后单）与 `PurchaseReturnOrder`（采购退货单）原政策均为 `NO_APPROVAL`。销售提交售后后不经审批直接向仓储、采购、财务派发待办，并即时释放发货批次待验收额度；其中「补发/重做」路线全程零审批即可出库扣库存并写额外成本。
2. **退货后强制回头改原单**：原设计中退款/红票仅回冲已收已付/已开已收票金额，不冲减应收/应付总额（`gross_total`），必须依赖销售与采购在财务操作后再发起 `SalesChangeOrder` / `PurchaseChangeOrder` 才能调减总额并结案退货单，流程冗长且违背“原单签约事实冻结、逆向单据独立冲减”的 ERP 规范。

### 1.2 已锁定口径（A1–A4）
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

## 三、BPM 审批与双单据状态机设计

### 3.1 BPM 政策与领域动作
- `DocumentType::SalesReturnCase`、`DocumentType::PurchaseReturnOrder` 迁移至 `PROCESS_REQUIRED`，采用 `EntityApprovalSubjectVersion`、`SALES_PURCHASE_SNAPSHOT`（含 `DocumentNo`、`ResponsibleOrgId`、`SubmittedBy`、`SubmittedAt`、`CounterpartyOptional`、`TotalAmount`、`TotalQuantity`、`LineCount`）与 `AllowSubmitterAsApprover`。
- 责任角色分别为 `sales_return_case_approver`、`purchase_return_order_approver`。
- 新增 8 个强类型领域动作（`ApprovalDomainAction::ALL` 由 52 扩充至 60）：
  - `SalesReturnCaseSubmit` / `SalesReturnCaseApprove` / `SalesReturnCaseCancelApproval` / `SalesReturnCaseReject`
  - `PurchaseReturnOrderSubmit` / `PurchaseReturnOrderApprove` / `PurchaseReturnOrderCancelApproval` / `PurchaseReturnOrderReject`

### 3.2 `SalesReturnCase` 状态机与关键字段
- **状态枚举**：`Draft`（草稿）、`InApproval`（审批中）、`Rejected`（已驳回）、`PendingWarehouseAcceptance`（待仓储验收）、`PendingProcurement`（待采购处理）、`PendingFinance`（待财务处理）、`Processing`（处理中）、`Completed`（已完成）、`Voided`（作废）。
- **新增字段（向后兼容 `#[serde(default)]`）**：
  - `approval_subject_version: u32`
  - `credit_amount: Option<Amount>`（`ReturnRefund` 必填，`Reship` 为空）
  - `amount_adjustment_reason: Option<String>`（手工微调金额时必填）
  - `credit_posted_amount: Option<Amount>`、`credit_posted_at: Option<Instant>`
  - 明细行新增 `reference_unit_price_gross: Option<UnitPrice>`、`line_credit_amount: Option<Amount>`。
- **副作用隔离**：`Draft` / `InApproval` / `Rejected` 状态绝不派发仓储/采购/补发/财务待办、不写成本冲减、不写红字应收、**不释放原发货批次待客户验收额度**。只有 BPM 终审通过回调时才释放验收额度并进入执行态流转。

### 3.3 `PurchaseReturnOrder` 状态机与关键字段
- **退货模式枚举**：`CompanyWarehouseToSupplier`、`DirectToSupplier`、`NoPhysicalReturn`（新增）。
- **状态枚举**：`Draft`、`InApproval`、`Rejected`、`PendingExecution`（待执行）、`Returned`（已退货）、`Completed`（已完成）、`Voided`（作废）。
- **新增字段（向后兼容 `#[serde(default)]`）**：
  - `approval_subject_version: u32`
  - `debit_amount: Option<Amount>`
  - `amount_adjustment_reason: Option<String>`
  - `supplier_confirmation: Option<String>`
  - `debit_posted_amount: Option<Amount>`、`debit_posted_at: Option<Instant>`
  - 明细行新增 `reference_unit_cost_gross: Option<UnitPrice>`、`line_debit_amount: Option<Amount>`。
- **终审流转**：
  - `CompanyWarehouseToSupplier` 终审通过 → `PendingExecution`，派发仓储退货出库待办；
  - `DirectToSupplier` / `NoPhysicalReturn` 终审通过 → 直接进入 `Returned`，写成本冲减并推进红字记账与任务同步。

---

## 四、红字应收 / 红字应付账务模型（方案 B 核心）

### 4.1 新增分录类型
- 应收分录 `ReceivableEntryType::SalesReturnReduction`（`sales_return_reduction`，“销售退货红字冲减”，`EntryDirection::Decrease`，`source_document_id` 指向 `sales_return_case_id`）。
- 应付分录 `PayableEntryType::PurchaseReturnReduction`（`purchase_return_reduction`，“采购退货红字冲减”，`EntryDirection::Decrease`，`source_document_id` 指向 `purchase_return_order_id`）。

### 4.2 子账超收/超付模型与 MongoDB 原子管道规格
在 `ReceivableAccount` 与 `PayableAccount` 中解除 `settled_total <= gross_total` / `invoiced_total <= invoiceable_total` 的硬阻断，改用全非负 `Amount` 字段表达超收/超付状态：
- `gross_total` / `invoiceable_total`：随红字分录下调（下限 0）；
- `open_total` = `max(gross_total - settled_total, 0)`；
- `over_settled_total` = `max(settled_total - gross_total, 0)`（超收待退客户 / 超付待供应商退款或留抵）；
- `open_invoiceable_total` = `max(invoiceable_total - invoiced_total, 0)`；
- `over_invoiced_total` = `max(invoiced_total - invoiceable_total, 0)`（超开待销项红票 / 超收待进项红票）；
- 新增子账状态 `OverSettled`：当 `over_settled_total > 0` 时为 `OverSettled`；否则 `open_total == 0` 为 `Settled`；否则 `settled_total == 0` 为 `Open`，其余为 `PartiallySettled`。

**共享原子管道（`erp-finance/src/repository/progress.rs`）改造规格**：
1. 正向核销 `apply_settlement`：写守卫保持 `settled_total + amount <= gross_total`（`OverSettled` 时拒绝继续正向核销）；
2. 反向核销 `revert_settlement`（退款/留抵/冲正）：扣减 `settled_total` 后重算 `open_total = max(gross - settled, 0)` 与 `over_settled_total = max(settled - gross, 0)`，优先消减 `over_settled_total`，归零时状态切回 `Settled`，绝不把 `open_total` 错弹回去；
3. 红票过账：扣减 `invoiced_total` 后优先消减 `over_invoiced_total`；
4. 应付在途付款申请守卫：写 `PurchaseReturnReduction` 前校验 `new_gross_total >= settled_total + payment_request_reserved_total`，防止尚未付款的在途付款申请继续按旧总额付款。

---

## 五、四条路线精确时序与自动结案规则

1. **退公司仓**：`SalesReturnCase` BPM 通过 → 仓储入仓验收（`SalesReturnIn` + 成本冲减）→ 足额收货自动写 `SalesReturnReduction` 并按超收/超票派发客户退款或销项红票待办（少收进 `Processing` 待核对）；关联采购若选「留仓自售」则通过专用入口收口，不减采购应付；若选「退回供应商」则建 `PurchaseReturnOrder` → BPM 通过 → 仓储 `PurchaseReturnOut` 出库 → 自动写 `PurchaseReturnReduction` 并按超付/超票同步财务。
2. **客户直退供应商**：`SalesReturnCase` BPM 通过 → 派发 `PurchaseDirectReturn` 待办给采购 → 采购核实供应商收货凭据发起 `PurchaseReturnOrder(DirectToSupplier)` → `PurchaseReturnOrder` BPM 通过 → 同事务写成本冲减 + `PurchaseReturnReduction` + 同步客户侧 `SalesReturnReduction` + 派发双方超收/超付/超票待办。
3. **无实物退回**：`SalesReturnCase` BPM 通过即写 `SalesReturnReduction`（+ 电子/服务成本冲减）并派发财务待办；供应商同步退减走 `PurchaseReturnOrder(NoPhysicalReturn)` BPM 通过写 `PurchaseReturnReduction`。
4. **补发/重做 (`Reship`)**：必经 `SalesReturnCase` BPM 审批通过后才可派发补发/出库与成本写入，不写红字应收/应付。
5. **全自动结案闭环**：每次写红字分录、客户退款过账、销项红票过账、供应商退款/留抵过账、进项红票过账、采购确认留仓自售时，同事务检查并自动将满足条件的 `PurchaseReturnOrder` 与 `SalesReturnCase` 推进至 `Completed`，关闭名下开放待办。

---

## 六、A4 收口与原单进度/结案联动

1. **销售/采购改单收口（A4）**：销售变更提交与生效过账硬校验 `改后数量 >= 已履约数量`（不含补发重做），禁止再借销售改单对已发货商品减量；下线基于“销售改单减量后直退”的旧入口，解除 `PurchaseChangeOrder` 与退货结案耦合。
2. **销售履约进度**：`load_customer_acceptance_progress` 按 `净应履约量 = 原销售数量 - 已确认退货/减量数量` 计算 `Completed`。
3. **销售单结案条件**：`SalesOrderClosureFacts` 要求 `open_total == 0 && over_settled_total == 0` 且不存在未完结/未作废的 `SalesReturnCase`。
4. **采购供给覆盖与入库进度**：`销售净需求 = 销售生效量 - 已确认退货/减量数量`，`采购净供给 = 采购生效量 - 已确认采购退货量`，同步更新采购入库进度计算。

---

## 七、四阶段实施清单与验收门禁

| 阶段 | 核心覆盖模块 | 验证门禁 |
| --- | --- | --- |
| **阶段 1：BPM 审批接入** | `erp-permissions`、`erp-audit`、`erp-identity`、`erp-workflow`、`erp-returns`、`erp-reverse-flow`、`erp-read-models`、`erp-demo-data`、`erp-server`、`scripts`、`erp-client` | `generate-permissions.py`、`check-permissions-drift.sh`、`check-bpm-boundaries.sh`、`check-domain-boundaries.sh --cutover`、后端 `fmt` / `clippy` / `cargo test --lib`、前端 `lint` / `tsc` |
| **阶段 2：红字分录与超收超付子账** | `erp-finance`、`erp-finance-posting` | `cargo clippy` + `cargo test --lib`（全覆盖正常、超收、超付、并发守卫与回冲测试） |
| **阶段 3：退货驱动自动记账、结案与 A4 收口** | `erp-reverse-flow`、`erp-order-to-cash`、`erp-procure-to-pay`、`erp-sales`、`erp-procurement`、`erp-read-models` | 受影响 crate `clippy` + `cargo test --lib`、`check-domain-boundaries.sh --cutover` |
| **阶段 4：前端全量适配与合同收尾** | `erp-client`（净额展示、超收超付提示、留仓操作、清理旧改单文案）、`docs/erp-phase-1.md` | 前端全套 lint/format/tsc、`git diff --check` |
