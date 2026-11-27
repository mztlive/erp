# ERP 抽屉与浮层设计系统（Sheet & Overlay Design System）

> **设计基准标杆**：
> - **轨道一 · 只读轻预览（`QuickPreviewSheet`）**：壳 [`erp-client/features/master-data/components/list/sellable-preview-sheet.tsx`](../erp-client/features/master-data/components/list/sellable-preview-sheet.tsx) × 正文 [`erp-client/features/master-data/components/list/master-data-preview.tsx`](../erp-client/features/master-data/components/list/master-data-preview.tsx) / [`master-data-sellable-preview.tsx`](../erp-client/features/master-data/components/list/master-data-sellable-preview.tsx)
> - **轨道二 · 有界轻作业（`TaskActionSheet`）**：[`erp-client/components/business/task-action-sheet.tsx`](../erp-client/components/business/task-action-sheet.tsx)
>
> **主题体系**：飞书 Universe Design / 平面化细线浮层（与 [`docs/typography-design-system.md`](./typography-design-system.md)、[`docs/list-table-design-system.md`](./list-table-design-system.md)、[`docs/detail-page-design-system.md`](./detail-page-design-system.md)、[`docs/task-page-design-system.md`](./task-page-design-system.md) 100% 同源）  
> **适用范围**：`erp-client` 全站右侧滑出抽屉（轻预览、侧边快审/有界轻作业、结构性抽屉）及与 `DialogContent` / `PaperDocument` 的浮层选型边界。

---

## 1. 双轨治理原则（ADR-3）与场景选型矩阵

右侧滑出抽屉实行**双轨治理（ADR-3）**，按场景严格区分「只读轻预览」与「有界轻作业」。业务页面统一复用共享壳，**禁止**通过后代选择器覆盖头、标题、页脚、padding 或字号：

- **轨道一 · 只读轻预览 `QuickPreviewSheet`**（[`components/business/list.tsx`](../erp-client/components/business/list.tsx)）：用于主数据/目录点读、概览指标下钻与只读主记录查看，**严禁接入 `useAppForm`**。
- **轨道二 · 有界轻作业 `TaskActionSheet`**（[`components/business/task-action-sheet.tsx`](../erp-client/components/business/task-action-sheet.tsx)）：固定采用 `size="detail"`（复用 `--spacing-detail` = `768px`，最大 `92vw`），专用于**工作台窄屏分诊快审、库存调整侧边查看/审批、财务应收/应付侧边审批**等有界轻作业；内置固定顶栏（队列步进 / 完整页面入口）、独立滚动正文与固定底栏，**严禁抽屉内套娃抽屉（Sheet-on-Sheet）**。

| 场景 | 选用载体 |
| :--- | :--- |
| 列表里确认「这是谁、现在能不能用、关键数字是多少」 | `QuickPreviewSheet` `size="preview"`（`400px`） |
| 正式单据纸质核对 | `PaperDocument` 浮层（`frame="bare"` 透明 Dialog 壳） |
| 只读对照行项目、双栏或读完整主记录 | `QuickPreviewSheet` `size="detail"`（`768px`） |
| 工作台窄屏快审、库存调整与财务侧边审批（有界轻作业） | `TaskActionSheet`（固定 `size="detail"` `768px`，禁止套娃抽屉） |
| 重型编辑、校验、提交 | 对象中心（详情页）或 `DialogContent`（按 `size` 规范）+ TanStack Form |
| 破坏性确认 / 正式动作确认 | `FormalActionConfirmDialog` |

> **非预览结构抽屉例外**：高级筛选托盘沿用列表工作面通栏外观（保留重置和应用）；移动端导航保留导航结构；极少数非预览结构抽屉（如左侧类目树、抄送规则编辑器、交付工作面等）须登记在 `scripts/check-ui-theme.mjs` 的 `STRUCTURAL_SHEET_ALLOWLIST` 中，其余 `features/**` 文件**严禁裸用 `<SheetContent>`**。

---

## 2. 共享原语、设计令牌与排版契约

共享基础原语位于 [`components/ui/sheet.tsx`](../erp-client/components/ui/sheet.tsx)，宽度、遮罩与内边距全部消费 [`app/globals.css`](../erp-client/app/globals.css) 的语义令牌：

| 令牌 / 机制 | 默认桌面值 | 矮屏紧凑档（`compact` / `≤960px`） | 规范要求 |
| :--- | :--- | :--- | :--- |
| `--spacing-preview` | `25rem`（`400px`） | 同左 | `size="preview"` 唯一宽源 |
| `--spacing-detail` | `48rem`（`768px`） | 同左（上限 `92vw`） | `size="detail"` 与 `TaskActionSheet` 唯一宽源 |
| `--overlay-sheet` | Light `22%` / Dark `35%` | 同左 | 浅遮罩、`backdrop-blur-none` 不模糊 |
| `--spacing-sheet-inline` | `1.5rem`（`24px`） | `1.25rem`（`20px`） | 对应 `px-sheet-inline`，头/正文/尾严格垂直对齐 |
| `--spacing-sheet-start` / `-end` | `1.75rem` / `1.25rem` | `1.5rem` / `1rem` | `SheetHeader` 上下内边距 |
| `--spacing-sheet-footer` | `0.875rem`（`14px`） | `0.75rem`（`12px`） | `SheetFooter` 竖向内边距 |

**硬性视觉约束：**

1. **禁止覆写宽度与遮罩**：宽度与遮罩只来自 `size`，**严禁**向 `QuickPreviewSheet` / `SheetContent` 传 `contentClassName` 或 `overlayClassName` 修改宽度或遮罩。
2. **正文边距统一 `px-sheet-inline py-5`**：禁止手写 `px-7` / `p-7` 或任意值。
   - `QuickPreviewSheet` `size="preview"`：由壳体内置 `ScrollArea` 与 `px-sheet-inline py-5`，业务正文不再重复加外缘边距。
   - `QuickPreviewSheet` `size="detail"`：正文滚动由业务组件自管，外缘 `px-sheet-inline py-5` 只加一次。
   - `TaskActionSheet`：由壳体统一提供 `px-sheet-inline py-5` 独立滚动正文（承载内置吸底操作栏的作业面按 `bodyClassName` 契约适配）。
3. **关闭按钮防碰撞**：`SheetHeader` 通过 `SheetCloseContext` 在显示关闭按钮时自动追加 `pr-12`（带 `headerMedia` 图文头为 `pr-14`），防止标题与右上角关闭按钮碰撞。
4. **字号严格对齐 5+4 体系**（见 [`docs/typography-design-system.md`](./typography-design-system.md)）：容器正文 `text-body-compact`（`13px`）；默认 `SheetTitle` 为 `text-page-title`（`18px`），带 `headerMedia` 紧凑态降为 `text-section-title`（`15px`）；`SheetDescription` 与 `identity` 为 `text-xs`（`12px`）。抽屉标题绝不超过页面主标题 `18px`。

---

## 3. 轨道一：`QuickPreviewSheet` 信息架构与内容规范

### 3.1 数据加载边界

- 点读前，列表行本身已经要能回答「这是谁、现在能不能用、关键数字是多少」。
- **不为了打开轻预览 Sheet 再请求整份详情**；正文里确有列表行未携带的局部补充块时，仅把该块做成可独立加载、可失败的局部状态，不阻塞抽屉首屏。

### 3.2 头部四插槽固定顺序

顺序恒为 **`identity → title → description → summary`**：

| 插槽 | 放什么 | 约束 |
| :--- | :--- | :--- |
| `identity` | 稳定编号，带人类可读前缀，使用 `.num`（例：`SKU 编号：A-001`） | 不暴露内部不透明 ID |
| `title` | 用户认得的对象名 | 不写「预览」「详情」等泛化前缀/后缀 |
| `description` | 一条次身份，例如规格 | 占位文案（如「无规格」）则省略整个插槽 |
| `summary` | 一个状态徽章 + 一句弱化限定 | 状态用 `BusinessStatusBadge context="preview"` 或 `StatusBadge` / 语义 `Badge` |

### 3.3 正文与页脚

- **正文是短文**：先给出当前列表要回答的那个关键数字（金额 `MoneyValue`、数量 `QuantityValue`、比例 `RateValue`），没有此类数字则直接从资料区起笔。
- **分区与空值**：分区标题用正文级（`13px font-semibold`）；空值统一写 `—` 或「未标注」；名称已在 `title` 展示就不再重复做名称行。
- **窄栏禁入清单**：内部 ID、审计字段、行项目明细表、纸质单据、完整时间线和筛选控件**不进窄栏**（`size="preview"`），统一放到对象中心、`QuickPreviewSheet` `size="detail"` 或 `TaskActionSheet`。
- **页脚布局**：横排右对齐；次要动作为「关闭」，主要动作为「打开{对象}资料」（配 `ArrowUpRightIcon`，`data-icon="inline-end"`）。
  - 右上角关闭按钮（`${baseId}-close`）与页脚关闭按钮必须使用**不同的稳定原生 `id`**。
  - 额外动作不得把 `QuickPreviewSheet` 演变成表单；主按钮禁用时使用 `DisabledActionHint` 说明原因。

---

## 4. 轨道二：`TaskActionSheet` 有界轻作业规范

`TaskActionSheet` 为工作台队列窄屏分诊、侧边快审与轻量审批提供统一三段式容器（与 [`docs/task-page-design-system.md §6.1`](./task-page-design-system.md#61-三宿主同构适配规范) 三宿主同构）：

1. **固定顶栏**：包含可选队列步进条（`positionLabel` + `上一项`/`下一项`）、`完整页面` 升格入口（`onOpenFullPage`）、`headerActions`、`SheetTitle`、`SheetDescription` 与 `badges`。传入 `idPrefix` 时自动派生 `-close`、`-prev`、`-next`、`-open-full-page`。
2. **独立滚动正文**：容器 `min-h-0 flex-1 overflow-y-auto overscroll-contain px-sheet-inline py-5`，`768px` 内**严禁出现横向滚动条**，确保核心状态与主 CTA 在首屏可见；重型编制/编辑通过「完整页面」一键升格至全屏办理页。
3. **固定底栏**：左槽 `footerLeading` 放状态/辅助信息，右槽 `footerActions` 放决策/提交主操作（遵循 ADR-1 动作排序）。
4. **零嵌套浮层**：严禁 `Sheet → Sheet` 或 `Dialog → Sheet` 套娃；需要在抽屉内展示多维度对照或单据动态时，使用同层分段切换或直接升格全屏页。

---

## 5. 交互、焦点归还与快捷键契约

- **触发与高亮**：列表行预览统一通过 `DataTable` 的 `onRowPreview` 打开，并同步设置 `highlightedRowId`。
- **焦点归还**：打开抽屉前将目标行稳定 ID 记入 `lastFocusedRowId`；关闭时通过 `finalFocus` 把焦点还回 `[data-row-id="…"]`，选择器对业务 ID 统一做 `CSS.escape`。
- **快捷键屏蔽**：抽屉打开期间，页面级 `/` 聚焦搜索框等底层单键快捷键必须暂停（与 [`docs/list-table-design-system.md §6.4`](./list-table-design-system.md#64-键盘导航与焦点管理) 一致）。

---

## 6. 自动化护栏与验收清单

### 6.1 静态门禁（`scripts/check-ui-theme.mjs`）

运行 `npm run lint:ui-theme` 自动校验以下规则：
- **Rule-1**：禁止 `<SheetContent>` / `<DialogContent>` 手写 `max-w-*`、`w-[...]` 或 `vh`/`svh` 高度。
- **Rule-5A**：`features/**` 除 `STRUCTURAL_SHEET_ALLOWLIST` 显式登记的 5 处结构抽屉外，禁止裸用 `<SheetContent>`。
- **Rule-5B**：抽屉文件内禁止手写 `px-7` / `p-7` 等非标准边距，强制使用 `px-sheet-inline`。
- **属性禁令**：禁止向 `QuickPreviewSheet` 传递 `contentClassName` / `overlayClassName`。

### 6.2 视觉与交互验收清单（QA Checklist）

- [ ] **双轨边界清晰**：只读预览用 `QuickPreviewSheet` 且零 `useAppForm`；侧边快审/轻作业用 `TaskActionSheet`（固定 `size="detail"` `768px`）且零抽屉套娃。
- [ ] **尺寸与边距合规**：未覆写宽度与遮罩；头/正文/尾沿 `px-sheet-inline` 严丝合缝对齐；无 `px-7` 手写补丁；带关闭按钮时标题无碰撞。
- [ ] **插槽与字号精准**：`QuickPreviewSheet` 遵守 `identity → title → description → summary` 顺序，占位次身份自动省略；标题不超 `18px`，数字挂 `.num`。
- [ ] **交互与自动化完好**：`onRowPreview` 高亮行，关闭后焦点准确归还 `[data-row-id="…"]`；抽屉打开时 `/` 不抢焦点；右上角与页脚关闭按钮具备不同稳定原生 `id`。
