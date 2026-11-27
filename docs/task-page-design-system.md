# ERP 任务页设计系统（Task Page Design System）

> **设计基准标杆**：
> - **原型 A（决策审查与双屏对照型）**：A1 采购单审批 [`workspace-purchase-approval.tsx`](../erp-client/features/workspace/components/workspace-purchase-approval.tsx)；A2 财务/票据/资金核验（付款申请、回款、开票、退款、红字冲正）
> - **原型 B（业务编制与执行登记型）**：B1 采购供给分配 [`workspace-procurement-task.tsx`](../erp-client/features/workspace/components/workspace-procurement-task.tsx)；B2 单笔执行登记（出纳付款、开票/退货款登记）
> - **领域深度参考（按需阅读）**：采购单审批多行比价与供给分配 L0–L3 配平/地址路由细则见 [`task-page-procurement-reference.md`](./task-page-procurement-reference.md)
>
> **主题体系**：飞书 Universe Design / 纯白通栏工作面（与 [`typography-design-system.md`](./typography-design-system.md)、[`list-table-design-system.md`](./list-table-design-system.md)、[`detail-page-design-system.md`](./detail-page-design-system.md)、[`sheet-design-system.md`](./sheet-design-system.md) 100% 同源）  
> **适用范围**：工作台（`/workspace/*`）所有审批决策、财务核验、业务编制、执行登记、驳回重办、异常排查与速览任务页，以及 `SplitQueue`、`TaskActionSheet`、全屏办理三宿主作业面。

---

## 1. 设计哲学与多场景原型模型

任务页的核心目标是让经办人在**最短认知路径内完成一次高确定性的业务判断或状态推进**。全站共享纯白通栏骨架与语义令牌，内容区按信息重心分为 4 个子原型，严禁拿多行商品表强套财务或单笔登记页：

| 维度 | A1：多行明细对照审查型 | A2：核心要素与凭证核验型 | B1：高密度多行编制配平型 | B2：单笔核验与执行登记型 |
| :--- | :--- | :--- | :--- | :--- |
| **工作台原型** | `archetype="decision"` | `archetype="decision"` | `archetype="action"`（`fullWidth: true`） | `archetype="action"` |
| **信息重心** | 多行 SKU 价格/毛利/条款对照为主 | **主信息、资金账户、税票要素与原始凭证为主**（关联明细 0~3 行） | 多行来源选择、数量守恒配平与拆单预览 | **上部结构化只读依据 + 下部单笔录入表单** |
| **主画布拓扑** | 72/28（可拖至 48/52）常驻可折叠双栏；右轨依页签自动扩宽 | 同 A1 常驻可折叠双栏；强化左字段 ↔ 右回单/合同/发票对照 | 100% 全宽主表；右轨参照单默认折叠（按需 38%） | 上部只读核验区 + 限宽（`max-w-4xl`）表单区；右轨按需展开 |
| **适用场景** | 采购/销售单审批、单据变更 Diff 审批 | 付款/回款/开票/退款/红字冲正审批、供应商准入审核 | 供给分配建采购单、询价处理、货源更新、发货打包、验收、结算复核 | 出纳付款执行、销项开票登记、退货退款/红票登记、付款安排 |

> **另两类原型衔接**：`investigation`（异常排查型）复用 A 类可折叠双栏，主区用结构化故障网格 + 影响对象表，右轨放诊断载荷/重放日志；`informational`（速览/抄送型）采用无右轨精简画布，同样遵守核心信息结构化展示规范。

### 六条核心法则

1. **纯白通栏零套娃，空间让位给业务判断**
   - 作业面铺满 `bg-card`，取消外层灰底与多层 `<Card>` 边框，仅靠 `1px border-border/60` 与 `--scaffold-px`（定义见 [`app/globals.css`](../erp-client/app/globals.css)）建立秩序。
   - 顶栏压至 `56px`（`min-h-14`）、底栏压至 `48px`（`min-h-12`）；全屏双栏审批右轨已承接 `审批记录` 时，自动隐藏顶部重复 `ApprovalRouteStepper`。
2. **首屏即真相：异常前置、合规退后、重提讲变化**
   - 无异常零占位；有风险在最上方以 `border-l-2` 风险聚合条汇总并提供一键定位；多轮重提前置 `WorkspaceApprovalResubmissionBanner` 讲清上轮驳回原话与本轮字段 Diff；核对类清单按严重度降序，所有 `ok` 合规项默认折叠为单行静音条。
3. **核心业务信息结构化呈现（全任务铁律）**
   - **严禁将主单据核心事实（往来方、我方主体、申请人、账户/开户行/联行号/账号、开票抬头/税号、日期、事由等）塞进 `flex-wrap gap-x-5 text-xs` 一行碎字流**。
   - 统一采用纯白无框的 **2~3 列结构化键值网格**（`12px` 柔灰 `dt` + `13px` 正文 `dd`，长文本 `col-span-full` 通栏），银行账户/税票要素按字段拆列成组并配 `SensitiveValue` 权限内显文与复制。
   - **KPI 带宁缺毋滥**：仅放高价值金额/余额/毛利/进度，严禁把「明细行数：1 行」升格为主 KPI 或把复合账户资料硬塞进 KPI 窄格。
4. **渐进式披露与零嵌套弹窗**
   - 80% 常规微调在主画布原地完成；20% 复杂长尾（多地址拆单、多源比价、大幅面预览）下沉至 `Dialog size="full"` / `size="2xl"` / `size="lg"`，并用同层页签切换多视角，**严禁 Dialog 套 Sheet 或弹窗套弹窗**。
5. **双编码与跨区程序化定位**
   - 盈亏与异常不靠单一颜色或微小 `-` 号传意，必须双编码（`赚/亏` 中文前缀 + 语义色 + 图标/量化差值）；所有数字/单号/税号/账号挂 `.num`。
   - 任何「汇总/风险 ↔ 明细行」或「左表 ↔ 右对照轨」关系必须提供程序化一键定位（自动清筛选、切页、滚动并脉冲高亮 `2.2s`），拒绝人工肉眼找行。
6. **低摩擦流转、ADR-1 分级风控与驳回不降级**
   - 底栏提供 `☑ 处理后自动下一项` + 全局键盘引擎；审批遵循 **ADR-1 分级风控**（低风险零弹窗直通 + 3s Toast，高风险弹唯一同源 `FormalActionConfirmDialog`）。
   - `APPROVAL_REWORK` 与只读审批查看必须复用对应单据专用视图，绝不退化进丢字段、错表头的通用简报页。

---

## 2. 共享骨架、空间预算与容器查询

所有任务页统一构建在 [`UnifiedTaskWorkbench`](../erp-client/components/business/unified-task-workbench.tsx) × [`WorkspaceTaskPane`](../erp-client/components/business/workspace-task-pane.tsx) × [`WorkspaceProcessingPane`](../erp-client/components/business/task/workspace-processing-pane.tsx) 之上，深层子组件通过 `WorkspaceTaskFooter` / `WorkspaceTaskPageSlot` Portal 注入底栏与主区：

```text
┌──────────────────────────────────────────────────────────────────────────────────────────────────┐
│ [Sticky Header · 56px] [←返回] 标题(15px) [状态] [单据类型] 单号(.num select-all) · 版本 · 截止   │
│                                                  [第 3/12 项 ↑K ↓J] [辅助动作] [转派] [刷新][?][◧]│
├────────────────────────────────────────────────────────────────┬─────────────────────────────────┤
│ [Main Canvas · bg-card]                                        │ [Context Rail · >= 960px 生效]  │
│  • decision：默认 72%（可拖至 48%）                             │  • 默认 28%（24%~52% 可拖拽记忆）│
│  • action  ：默认 100% 全宽；右轨按需展开（38%）                 │  • 切附件自动扩 42%、对照扩 38% │
│  1. 条件横幅（重提 Diff / 风险聚合条 / 行动指挥卡）              │  • 切回审批记录自动复原原宽     │
│  2. 决策 KPI 带（仅高价值量化指标，严禁凑格）                    │  • <960px 降级为底部区块或弹窗  │
│  3. 结构化核心业务信息区（2~3 列键值网格 · 12px/13px）           │                                 │
│  4. 业务核心层（高密度对照表 / 关联依据表 / 可编辑主表 / 表单）  │                                 │
├────────────────────────────────────────────────────────────────┴─────────────────────────────────┤
│ [Sticky Footer · 48px] [☑ 处理后自动下一项]  实时汇总          [异常定位] [驳回/次要] [唯一主蓝] │
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
```

- **容器查询铁律**：因任务页运行于大屏、分栏检查器与 768px 抽屉中，**禁止仅用视口断点（`md:`/`lg:`/`xl:`）切内层栅格**，一律消费命名容器查询（`@container/workspace` `960px` 切换双栏、`@container/document`、`@container/decision-kpi`、`@container/facts`）。
- **页头信息纪律**：单行 `56px`，标题固定 `text-section-title`（`15px`，不做 20px+ 巨型横幅），`DetailWorkspaceMeta` 不与主画布重复渲染无意义冗余字段。
- **底栏分工**：左槽放 `autoNext` 与汇总，右槽按「异常定位 → 次要/驳回 → 唯一主蓝 CTA」从左至右递增权重，整个底栏**至多 1 个实心飞书蓝按钮**。

---

## 3. 排版补充与高信噪比视觉编码

排版与色板以 [`typography-design-system.md`](./typography-design-system.md)（5+4 体系）和 [`app/globals.css`](../erp-client/app/globals.css) 为唯一真源，任务页仅明确以下特化规则：

- **字号层级分工**：全页至多 1 个 `text-value-section`（`24px / 32px`）顶级主 KPI；次级 KPI 用 `text-value-compact`（`20px / 28px`）；任务页头标题用 `text-section-title`（`15px`）；**所有单据核心业务事实值（`dd`）必须使用 `13px` 正文，严禁降为 `12px`**；口径副标/序号标签用 `text-tiny`（`11px`）。
- **表面分层**：主画布/头/底/右轨用 `bg-card`；KPI 带、圆角表头、合计行与静止内联输入用 `bg-surface-sunken`；L2/L3 弹窗侧栏用 `bg-sidebar`；勾选变形批量条与定位高亮用 `bg-info-soft/50 border-info-border/70`。
- **三类信息编码原语（`components/business/task/`）**：
  1. **盈亏双编码（`ProfitValue`）**：显式中文前缀 + 语义色 + 零值降噪（`赚 ¥120.00` / `亏 ¥50.00` / `¥0.00`）。
  2. **同源路径与多源色标（`source-palette.ts` × `FulfillmentRouteBadge`）**：4 类履约路径（`stock` 青绿、`warehouse` 橙、`direct_dropship` 蓝、`direct_bulk` 紫）与 5 档多源序号色（`chart-1..5`），顶部配平条、来源卡、地址过滤与行内归属按钮必须共用 `sourceAccentForIndex(index)`。
  3. **零图表库纯 CSS 微可视化（`micro-visualizations.tsx`）**：用 `4px~8px` 高的 `CoverageRatioBar`（覆配覆盖进度条）与 `CostMarginBar`（成本-毛利结构条）紧贴数值，拒绝重型图表库占位大卡。

---

## 4. 原型 A（决策审查）与驳回待处理规范

### 4.1 决策审查六大标准模式
1. **A1 条件顶栏**：第 `>=2` 轮提交前置 `WorkspaceApprovalResubmissionBanner`；有风险才渲染 `TaskRiskSummaryBar`（`border-l-2`，含分类计数与一键定位/切轨按钮）。
2. **A2 决策 KPI 栏（`DecisionKpiBar`）**：内置 `@container/decision-kpi` 按有效项自适应 `1~4` 列（3 列中屏自动通栏防死格）；计算类指标必须附口径副标（`text-tiny`）、`?` 公式 Tooltip 与覆盖脚注。
3. **A3 结构化核心业务信息区（`WorkspaceFactGroup` + `WorkspaceFactGrid`）**：纯白无框 2~3 列键值网格；长文本 `col-span-full` + `whitespace-pre-wrap`；带业务归属与操作按钮的关联单据不混入扁平 `<dl>`，以 `1px` 细线独立成节，左信息/右锚定动作按钮；宽复合字段跨列配平，已在 KPI 展示的字段按条件去重（但不破坏财务成组核对完整性）。
4. **A4 阈值化高密度明细表**：筛选栏仅在「行数 `>8` / 存在风险 / 筛选态」出现，分页仅在「过滤后 `>20` 行」出现；筛选态表尾保持**整单合计**并注明口径；风险行采用双层结构（去主行底边紧贴附着 `border-l-2` 量化风险条 + 联动入口）。
5. **A5 智能扩宽双向右轨（`WorkspaceApprovalContextRail`）**：单层线型页签（零嵌套 Tab：`审批记录 | 附件对照 | 来源对照 | 单据全动态`）；宽记忆至 `localStorage`，切附件自动扩至 `42%`、切对照扩至 `38%`，切回记录若期间未手动拖拽则自动复原；支持左 ↔ 右双向程序化定位与 `2.2s` 脉冲高亮。
6. **A6 ADR-1 内联决策栏（`ApprovalActionBar`）**：默认 `48px` 单行，点意见/驳回或按 `R` 原地向上展开 `ReasonTextareaField`（UTF-8 字节实时计数，BPM 上限 `512` 字节）与动态上下文驳回短语（上限 6 枚）；右侧固定肌肉记忆顺序 `[驳回]` → `[通过审批]`（高危带盾牌图标走唯一 `FormalActionConfirmDialog`）。

### 4.2 财务 / 票据核验型（A2）与通用兜底契约
- **信息完整度与语义化列头**：财务/票据审批必须分组拆列呈现完整收付款账户（含联行号与 `SensitiveValue` 显文/复制）或购销税票要素；关联依据表列头严格按单据类型语义化，严禁硬编码商品列头（具体四类财务单据核验字段见 [`task-page-procurement-reference.md`](./task-page-procurement-reference.md#3-财务与票据核验常见字段清单)）。
- **通用兜底摘要（`ApprovalSubmittedSummary`）底线**：暂未建专用页的单据同样必须用 2~3 列结构化网格（12px/13px）、覆盖常见金额字段、无有效金额时不把「明细行数」升格为 KPI、通用明细表头使用中性语义。

### 4.3 驳回待处理任务页（`APPROVAL_REWORK`）规范

定位为原提交人的**「异常分诊 + 定向修复」工作台（Triage & Fix）**，首屏 5 秒内必须回答 4 个问题：**Q1 谁打回/为何打回 → Q2 前提是否仍成立 → Q3 具体做什么 → Q4 改完变了什么/流向谁**。

1. **唯一「行动指挥卡」与三态势分流（禁多红/黄框堆叠打架）**（`WorkspaceReworkCommandCard`）：
   - **态势 A（正常可修改重提）**：无硬阻塞 → 提示按意见修改后重提，底栏主 CTA「重新提交审批」，次出口「放弃本次办理」。
   - **态势 B（需先补外部主数据 / 可调超额）**：如缺联行号、原账户失效或超额 → 呈现带状态与原地直达入口的精简检查清单（如 `去维护供应商账户 ↗` + `刷新校验` + 监听 `focus`/`visibilitychange` 自动同步最新主数据）。
   - **态势 C（业务前提已失效 / 余额清零）**：仲裁为最高优先结论，**直接展开核销/占用明细证据**（禁止藏进折叠区），锁定非必要长表单，将「放弃本次办理」提升为主出口（若有同往来方可用单据可提供次级「更换单据」）。
2. **默认紧凑只读核验态 + 按需局部编辑**：
   - 轻/中量单据默认复用 A2 结构化只读视图，异常字段原地亮灯，各业务分区右上提供轻量 `[修改]` 仅展开需改区块并标出 `已修改`；重型多行单据保留 A1 诊断台，通过底栏 `修改或重新提交 ↗` 进入专业编辑页。
3. **重提收口解耦与永不锁死的双出口契约**：
   - 严禁把重提说明框与审批路线卡常驻摊在主画布底部，也禁在 KPI 带放“暂未修改”占位格；统一收口至点击主按钮后的 **`FormalActionConfirmDialog`**（汇总对比上轮 Diff + 带快捷短语的重提说明 + 下轮审批路线预览）。
   - 任何开放的 `APPROVAL_REWORK` 任务，只要当前登录人是原提交人且具详情资格（`work_item:detail`），**必须始终有权执行「放弃本次办理（`ABANDON_REWORK`）」**，不得错误绑定主管权限（`work_item:manage`）。

---

## 5. 原型 B（编制配平 B1 × 执行登记 B2）规范

### 5.1 B1：高密度多行编制配平核心原则
- **四级渐进披露（L0 → L1 → L2 → L3）**：重编辑任务提供同 Query 缓存与同 `localStorage` 草稿的零横滚 **L0 轻检查器**一键升格至 **L1 全宽主表**（`fullWidth: true`，按需展开参考右轨 `38%`，窄屏回退预览弹窗）；20% 多源拆单/多地址精调进 **L2 全屏双栏弹窗**（`Dialog size="full"`，支持连续切上下项与单品快照撤销）；提交前进 **L3 分单预览弹窗**（`Dialog size="2xl"`，同层页签切换零套娃 + 异常项一键「回改」闭环）。
- **7 列零横滚与单行上下文变形工具栏**：L1 默认核心列控制在 ~7 列（`1200~1440px` 零横滚，低频列入列设置）；工具栏在「默认筛选态」与「`≥1` 勾选批量态（`bg-info-soft/50`）」间**原地单行变形**，严禁堆叠第二行批量栏导致表格跳动。
- **勾选与业务参与双轨解耦（铁律）**：左侧 Checkbox 永远只控瞬态 UI 批量勾选，绝不直接切换「是否纳入本次提交」；排除项用 `opacity-60` 与状态列显式区隔。高频重复字段提供**上下文传播**与**原地配平自愈**按钮（采购供给完整落地细则见 [`task-page-procurement-reference.md`](./task-page-procurement-reference.md)）。

### 5.2 B2：单笔核验与执行登记型
适用于出纳付款执行、开票登记、退货退款/红票登记与付款安排：
1. **上部**：待执行余额/进度 KPI 带 + A3 结构化只读执行依据（账户/联行号/税号支持显文与一键复制）；
2. **下部**：`border-t border-border/60 pt-5` 分隔的限宽（`max-w-4xl`）录入表单，遵循 [`detail-page-design-system.md`](./detail-page-design-system.md) 柔底表单网格，提交经 `WorkspaceTaskFooter` 落入 `48px` 底栏；
3. **右侧**：默认折叠的凭证/原单对照轨（`allowOnFullWidth: true`，`38%`），窄屏回退预览弹窗。

---

## 6. 多载体流转、键盘效率引擎与健壮性契约

### 6.1 三宿主同构适配规范

| 宿主载体 | 宽度范围 | 渲染与页头策略 |
| :--- | :--- | :--- |
| **分栏队列检查器（`SplitQueue`）** | `420px ~ 680px` | 轻审/速览直接渲染（`framed={false}`）；重编制渲染专属 L0 轻检查器；启用 `WorkspaceInspectorModeProvider` 抑制重复大标题 |
| **轻作业抽屉（`TaskActionSheet`）** | `768px` | 遵循 [`sheet-design-system.md`](./sheet-design-system.md) ADR-3 双轨规范，禁横向滚动条，重编辑一键升格全屏 |
| **全屏任务页（`/workspace/[id]`）** | `>= 960px` 双栏 | `WorkspaceTaskPageProvider` 启用 `56px` 头、`48px` 底、可拖拽右轨、队列步进器与 `autoNext` |

### 6.2 工作台键盘效率引擎（[`use-workspace-hotkeys.ts`](../erp-client/hooks/use-workspace-hotkeys.ts)）

| 快捷键 | 行为 |
| :--- | :--- |
| `J` / `K` | 队列下一项 / 上一项 |
| `A` / `R` | 通过审批（走 ADR-1）/ 原地展开并聚焦驳回意见与动态短语 |
| `P` / `H` / `]` | 切右轨至附件对照（扩 `42%`）/ 切至审批记录 / 折叠展开右轨 |
| `?` / `Ctrl/Cmd+Enter` | 呼出快捷键速查卡 / 提交当前表单或决策 |

**三条强制安全守卫**：① 多 Tab/iframe 活跃帧检测（`isWorkspaceFrameActive()`）；② IME 组词（`isComposing`）或焦点在可编辑控件内时单键热键放行，仅留显式组合键；③ 打开 Dialog/Popover/Command 时暂停底层单键。

### 6.3 健壮性与工程契约
- **草稿与撤销**：重编制任务未提交草稿自动持久化并经 `storage` 事件在 L0/L1 间同步，提供全局撤销与单品快照撤销。
- **幂等与 `OUTCOME_UNKNOWN`**：不可逆写接口绑定幂等键（`IdempotencySlot` / `FormalCommandKeyLedger`）；响应未知时锁定意图与幂等键，切换主按钮为「核对提交结果」防重复建单；命中并发冲突提供「刷新最新数据」。
- **数值、字节、权限与 DOM ID**：金额/差价严格走 `FixedDecimal`（零浮点）；驳回/审批原因按 `lib/validation/reason-length.ts` 实时计数；权限降级与稳定原生 DOM `id` 遵循 [`erp-client/AGENTS.md`](../erp-client/AGENTS.md) §6–§7。

---

## 7. 共享原语清册与验收清单

以下原语均由 `@/components/business`（含 `components/business/task/`）与 `@/hooks/use-workspace-hotkeys` 统一导出，各业务域仅保留绑定 Query/Mutation 的薄适配层（完整 Props 见组件 TS 定义，组装代码直接参照文首标杆页）：

| 层级 | 核心原语 | 源码位置 |
| :--- | :--- | :--- |
| **骨架与适配** | `UnifiedTaskWorkbench`、`WorkspaceTaskPane`、`WorkspaceTaskFooter`、`WorkspaceProcessingPane`、`WorkspaceInspectorModeProvider` | `components/business/unified-task-workbench.tsx`、`workspace-task-pane.tsx`、`task/workspace-processing-pane.tsx` |
| **页头与元信息** | `WorkspaceCompactTaskHeader`、`WorkspaceTaskIdentityHeader`、`WorkspaceTaskHeaderActions`、`WorkspaceDocumentBadge`、`WorkspaceHotkeyCheatSheetButton` | `components/business/task/workspace-task-identity-header.tsx`、`workspace-task-context.tsx`、`workspace-document-badge.tsx` |
| **核心信息与敏感显文** | `WorkspaceFactGroup`、`WorkspaceFactGrid`、`WorkspaceFactItem`、`SensitiveValue` | `components/business/detail-workspace.tsx`、`feedback.tsx` |
| **KPI 与风险聚合** | `DecisionKpiBar`、`DecisionKpiCell`、`TaskRiskSummaryBar` | `components/business/task/decision-kpi-bar.tsx`、`task-risk-summary-bar.tsx` |
| **审批右轨与决策** | `WorkspaceApprovalContextRail`、`UnifiedMaterialViewer`、`ApprovalRouteStepper`、`ApprovalActionBar`、`WorkspaceApprovalResubmissionBanner`、`ApprovalLineFilterBar`、`ApprovalLinePagination` | `components/business/task/*`、`unified-material-viewer.tsx` |
| **驳回重办** | `WorkspaceReworkCommandCard` | `components/business/task/workspace-rework-command-card.tsx` |
| **双编码与微可视化** | `ProfitValue`、`FulfillmentRouteBadge`、`source-palette.ts`、`CoverageRatioBar`、`CostMarginBar` | `components/business/task/*` |
| **快捷键与纸面** | `useWorkspaceHotkeys`、`PaperDocumentViewport` | `hooks/use-workspace-hotkeys.ts`、`components/business/paper-document-viewport.tsx` |

### 验收清单（QA Checklist）

- [ ] **骨架与空间**：使用 `UnifiedTaskWorkbench` / `WorkspaceProcessingPane`，纯白通栏零套娃，头 `56px` / 底 `48px`；全屏双栏审批不重复显示顶部 `ApprovalRouteStepper`；`768px` 抽屉与检查器零横滚且内层栅格全走 `@container/*`。
- [ ] **结构化主信息与 KPI 克制**：主单据事实全部 2~3 列键值网格（12px/13px，长文本通栏，账户/税票拆列+显文复制），零 `12px flex-wrap` 碎字流；无异常零占位；严禁低价值计数凑 KPI；明细列头语义化。
- [ ] **右轨与定位闭环**：A 类右轨默认 `28%`、拖拽记忆、切对照自动扩宽并复原；风险项与对照行支持一键清筛选/切页/滚动/`2.2s` 脉冲高亮；B 类默认全宽、参考轨按需展开。
- [ ] **驳回待处理合规**：复用业务专用视图，唯一「行动指挥卡」三态势分流，默认紧凑只读+按需局部编辑，阻塞证据默认展开，重提 Diff/说明/路线收口至确认弹窗，原提交人始终保有「放弃本次办理」出口。
- [ ] **编制解耦与零嵌套弹窗**：勾选与业务参与解耦，单行上下文变形工具栏零跳动；L2/L3 弹窗内用同层页签切换，严禁 Dialog-on-Sheet 或弹窗套弹窗。
- [ ] **双编码与风控流转**：盈亏双编码 + `.num`；遵守 ADR-1 低风险直通 / 高风险单层确认、UTF-8 字节实时计数、`autoNext` 及全套快捷键守卫（活跃帧/IME/浮层）。
- [ ] **健壮性与门禁**：`FixedDecimal` 零浮点、幂等键与 `OUTCOME_UNKNOWN` 恢复、草稿同步、稳定原生 `id`、权限降级，且通过 `npm run lint:ui-theme`。
