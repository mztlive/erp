# ERP 任务页领域参考：采购审批、供给分配与财务核验

> **文档定位**：本文件为 [`task-page-design-system.md`](./task-page-design-system.md) 的**按需领域参考手册**，沉淀采购单审批（A1）、采购供给分配（B1）两类复杂标杆页面的深度交互细则，以及财务/票据审批（A2）的常见核验字段清单。常规任务页先读主规范，仅涉及同类重型多行对照、四级编制配平或财务单据核验时按需查阅本文件。

---

## 1. 采购单审批（原型 A1 标杆）深度参考

**标杆源码**：[`workspace-purchase-approval.tsx`](../erp-client/features/workspace/components/workspace-purchase-approval.tsx)、[`workspace-purchase-comparison-table.tsx`](../erp-client/features/workspace/components/workspace-purchase-comparison-table.tsx)、[`workspace-purchase-comparison-row.tsx`](../erp-client/features/workspace/components/workspace-purchase-comparison-row.tsx)、[`workspace-purchase-source-comparison.tsx`](../erp-client/features/workspace/components/workspace-purchase-source-comparison.tsx)、[`workspace-purchase-delivery-dialog.tsx`](../erp-client/features/workspace/components/workspace-purchase-delivery-dialog.tsx)。

### 1.1 双屏布局解剖

```text
┌──────────────────────────────────────────────────────────────┬───────────────────────────────────┐
│ [Left Main Canvas · 72% · @container/document]               │ [Right Context Rail · 默认 28%]   │
│ 1. [条件] 重提对照横幅 (Round >= 2：diff 胶囊 + 上轮驳回原话)  │ 审批记录 | 附件对照(N) | 采销对照  │
│ 2. [条件] 风险聚合条：负毛利 · 税后倒挂 · 需垫资 [仅看风险 ›]  │ ───────────────────────────────── │
│ 3. [KPI] 采购含税总额 | 对比供给价 | 对比销售价(税前/后) | 账期│ • 附件对照：自动扩至 42%           │
│ 4. [主信息] 供应商评估(跨2列) · 采购类型 · 提交信息            │ • 采销对照：自动扩至 38%           │
│    ────── 来源销售单 (单号/合同徽章 + 右锚定 [采销对照][预览]) │   1) 资金/票税/履约按严重度排序    │
│ 5. [对照表] 阈值筛选/搜索 + 进/销税率列 + 附着式行风险条       │      ✓ 已匹配项折叠为单行静音条    │
│    ▌ 税后倒挂 · 拆笔合并超来源需求 +5 台         [对照本行]    │   2) 覆配进度条 + 成本-毛利结构条  │
│    [整单合计行 · 筛选态注明整单口径]                           │   3) 税前/税后双毛利卡片(税损 pp)  │
│                                                              │   4) 逐行价格链 + [采#N ⌖ 定位]    │
├──────────────────────────────────────────────────────────────┴───────────────────────────────────┤
│ [Footer] [☑ 处理后自动下一项]    [审批意见 / 动态驳回短语]             [驳回]  [🛡 通过审批]     │
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
```

### 1.2 核心领域交互细则
- **共享对账计算模型**：左右两栏共享同一份上提的 `buildPurchaseSourceComparisonModel` 结果，确保主画布 KPI、风险聚合条、明细行风险条、右轨采销对照与高危确认弹窗（`purchaseApprovalRiskReasons`）口径 100% 一致。
- **双口径毛利与税损暴露**：KPI 与对照表同步呈现含税/税后毛利及税损百分点（`税损 -X.Xpp`）；明细表第 5 列并排展示 `进 / 销税率`，仅进项低于销项时标出 `低 Xpp`。
- **附着式行风险条**：健康行保持单行整洁；命中负毛利、税后倒挂、拆笔超需求或品规差异的行去掉底边，紧贴附着 `PurchaseLineRiskStrip`（量化差值 + `对照本行`）。
- **双向定位协议**：左 → 右点 `对照本行` 自动展开右轨切至 `采销对照` 并展开价格公式；右 → 左点 `采#N` 调用 `locateLine(purchaseLineId)` 自动清筛选、翻页、滚动并触发 `2.2s` 脉冲高亮。
- **动态上下文驳回短语**：由 `buildPurchaseDynamicRejectPhrases` 基于实际风险（负毛利、税后倒挂、拆笔超需求、垫资/账期错配、专票抵扣、集采改直发）生成并前置在通用短语之前，总计上限 6 枚。
- **双视角收货地址弹窗（`Dialog size="lg"`）**：单地址显示精简卡 + 一键复制；多地址展示区域 Top 5 胶囊、条件搜索（`>3` 个地址显）、`按收货地址 / 按商品` 双视角，以及单行点入时的上下文筛选横幅。

---

## 2. 采购供给分配（原型 B1 标杆）四级编制参考

**标杆源码**：[`workspace-procurement-task.tsx`](../erp-client/features/workspace/components/workspace-procurement-task.tsx)、[`workspace-procurement-inspector.tsx`](../erp-client/features/workspace/components/workspace-procurement-inspector.tsx)、[`sourcing-product-list.tsx`](../erp-client/features/purchase-orders/components/sourcing-product-list.tsx)、[`sourcing-product-adjust-dialog.tsx`](../erp-client/features/purchase-orders/components/sourcing-product-adjust-dialog.tsx)、[`sourcing-address-editor.tsx`](../erp-client/features/purchase-orders/components/sourcing-address-editor.tsx)、[`purchase-order-create-preview.tsx`](../erp-client/features/purchase-orders/components/purchase-order-create-preview.tsx)。

### 2.1 四级渐进披露流转（L0 → L1 → L2 → L3）

```mermaid
flowchart LR
    L0["L0 轻检查器 (768px 零横滚 · 共享 Query 与草稿)"] -->|"进入完整作业面调整"| L1["L1 全宽 7 列可编辑主表"]
    L1 -->|"80% 常规：行内选源 / 改量 / 改交期 / 单行变形批量"| L1
    L1 -->|"按需展开 38% 销售单参考轨 (窄屏回退弹窗)"| RefRail["来源销售单参考轨"]
    L1 -->|"20% 复杂：多源拆单 / 多地址路由 / 跨源比价"| L2["L2 全屏双栏精调 (Dialog size='full')"]
    L2 -->|"连续切上下项 / 单品快照撤销 / 自动存草稿"| L1
    L1 -->|"预览分单结果"| L3["L3 分单预览弹窗 (Dialog size='2xl')"]
    L3 -->|"异常项一键「回改 / 纳入」"| L1
    L3 -->|"确认建单与预留 (幂等核对 + autoNext)"| Done["任务完成"]
```

### 2.2 各层级关键模式
- **L0 轻检查器**：在 `SplitQueue` / `TaskActionSheet` 中共享 `useCreationBasesQuery` 与 `localStorage` 草稿（监听 `storage` 实时同步），以 `@container/procurement-inspector` 呈现 4 项实时状态指标与候选速览，底部一键升格至 L1。
- **L1 7 列零横滚主表与微编辑**：
  - 固定左 `batchSelect` + `product`、中部 `source` + `quantity` + `pricing` + `delivery`、固定右 `statusActions`；低频列（`sales-prices`/`tax`/`payment`）默认收纳于列设置。
  - **行内选源器（`SourcingInlineOptionPicker`）**：候选项 `>=5` 自动显搜索，并列展示路径徽章、询价来源、可用量、交期、含税价与毛利，底置 `拆分 / 精调` 逃生口。
  - **上下文目标仓传播**：入仓来源下方选目标仓后，若存在其他入仓行即浮现 `同步目标仓到其余 N 个入仓项`。
  - **多源行折叠**：已拆多源商品折叠为 `已拆 N 个来源` 按钮，点击展开轻量只读子表查看配比。
  - **单行变形批量命令**：勾选 `≥1` 行原地变形为 `bg-info-soft/50`，提供 `更换供应商`（预览覆盖率与影响清单）、`设目标仓`、`改交期`（附“不超过最晚交付日”安全选项）与参与状态切换（与 Checkbox 严格解耦）。
- **L2 全屏双栏自适应精调（`SourcingProductAdjustDialog`）**：
  - **数据驱动右栏拓扑**：有直发且有地址 → 常驻地址路由分配表；仅入仓/库存且有地址 → 地址只读概览；无收货地址 → 右栏自动承接全宽候选比价池，消灭右侧空洞。
  - **实时守恒配平与一键自愈**：顶部 `SourcingAllocationSummary` 展示 `已分配 / 总需求` 与同源色堆叠条，失衡时提供 `自动缩减多余直发 -X` / `直发自动补配 +X`；单源卡提供 `填余量` / `调至` 微按钮与 `最低价 / 比最低贵 ¥X` 锚点。
  - **基数自适应地址路由（`SourcingAddressEditor`）**：1 个直发目标用单枚切换胶囊；2~3 个目标用同源序号色分段胶囊；`>=4` 个目标切紧凑下拉；多件地址支持 `SplitIcon` 拆量与 `按低价自动分` / `按量凑单`；存在无法配送地址时提供 **`在左侧找可配低价方案`** 跨栏注入区域过滤。
  - **连续作业底栏**：`[上一商品 | X/N | 下一商品]`、`[下一待调整 M]`、`[撤销此商品修改]`（切品自动快照）。
- **L3 预提交分单预览（`PurchaseOrderCreatePreviewDialog`）**：
  - 左轨固定展示拟建采购单卡、库存预留卡、价格倒挂与暂不分配清单（每条异常均带 **`回改 / 纳入`** 一键跳回对应商品）；
  - 右侧同层三视角页签切换 **`采购单纸面 | 收货地址明细 | 分单总览`**（零 Dialog-on-Sheet），底部提供供应商版 PNG 与地址表 Excel ZIP 下载。

---

## 3. 财务与票据核验常见字段清单

在遵循 [`task-page-design-system.md §4.2`](./task-page-design-system.md#42-财务--票据核验型a2与通用兜底契约) 结构化分组网格与语义化列头的前提下，四类高频财务单据的信息完整度参考如下：

| 单据类型 | 核心信息分组（2~3 列结构化网格） | 关联业务依据与金额带 |
| :--- | :--- | :--- |
| **付款申请** | **付款与收款账户**（我方付款主体、付款方式、希望付款日、收款户名、开户行、联行号、收款账号显文/复制）+ **申请信息**（供应商、申请人、付款条件、申请说明） | 金额带（本次申请 / 采购可申请余额 / 本申请已付待付）+ 来源采购与应付依据（采购单、履约/验收、商品摘要、总额/已付/余额/本次申请） |
| **回款审批** | **到账与账户信息**（客户、到账日期、银行流水显文/复制、收/付款账户、提交人、备注） | 拟核销明细（关联销售单、本次拟核销金额、待核销余额与配平率） |
| **开票审批** | **开票抬头与税务要素**（购方抬头、购方税号带复制、销方主体、销方税号、开票类型、约定税点、开票时点、付款条件、申请事由） | 可开票额度与票款进度 + 关联销售单/回款/历史开票依据 |
| **退款 / 红字冲正** | **往来与原单依据**（往来单位、原关联单据号、结算/退款方式、冲正/退款原因、提交人） | 本次金额 / 原单金额 / 冲正后余额 + 原单核销明细 |
