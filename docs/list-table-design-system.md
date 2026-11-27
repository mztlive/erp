# ERP 表格列表页设计系统（List & Table Design System）

> **设计基准标杆**：[`erp-client/features/master-data/pages/products-list-page.tsx`](../erp-client/features/master-data/pages/products-list-page.tsx)（商品列表）  
> **主题体系**：飞书 Universe Design / 纯白通栏工作面（与 [`typography-design-system.md`](./typography-design-system.md)、[`detail-page-design-system.md`](./detail-page-design-system.md)、[`sheet-design-system.md`](./sheet-design-system.md) 100% 同源）  
> **适用范围**：所有桌面端高密度数据列表页（主数据、单据列表、台账、治理记录等）。

---

## 1. 设计理念与五条黄金法则

列表工作面以 **1440px 桌面基准**（兼容 `≤960px` / `≤720px` 矮屏与窄窗）为核心，追求**最高首屏数据占比**与**最低视觉噪声**：

1. **纯白通栏工作面 + 无框通栏表格，靠水平细线建立秩序**
   - 页面铺满纯白底色（`bg-card`），页头、筛选栏、已选条件带、高级筛选托盘、表格首尾列外沿与分页条沿 `--scaffold-px` 严格左/右对齐（断点定义见 [`app/globals.css`](../erp-client/app/globals.css)）。
   - 表格通栏无四周边框，表头覆写为**纯白底色（`--table-header: var(--card)`）**，杜绝灰块表头贴死侧栏粘连。
2. **压扁表头前纵向层数，首屏让位给数据**
   - 视图切换仅 **2~4 个短项**时，内联并入页头同行（`ListWorkspacePage views` 自动切换 `variant="inline"`），同时传 `eyebrow=""`、省略 `description`，页头压缩为 `48px` 单行。
3. **色彩克制与视觉降噪**
   - 整页只保留 **1 个强主蓝焦点**（页头最右「新建」、有未提交变更时升蓝的「查询」、或批量悬浮条主动作）；页头次要动作降级为无框轻按钮（`tier="quiet"`）。
   - 搜索框、常驻筛选、高级筛选胶囊统一无框浅灰柔底；一旦有选中值，统一转为**冰蓝柔底 + 深蓝文字**。
4. **静止态极净扁平，滚动时按需显影**
   - 页头、工具栏、表格、分页均零阴影；吸顶表头与左右冻结列的边界微影仅在真实发生纵/横滚动遮挡（`data-scrolled-top/left/right="true"`）时显现。
5. **视口撑满与表内独立滚动**
   - `ListWorkSurface` 作为 `PageScaffold` 末尾子元素自动撑满剩余视口高度（下限 `min-height: 16rem`），表体独立纵横滚动，表头吸顶、分页吸底；批量操作条悬浮于表格底部正中，零表体跳动。

---

## 2. 列表页视觉与令牌约定

完整色板、字号、间距、圆角与 `--scaffold-px` 响应断点统一消费 [`erp-client/app/globals.css`](../erp-client/app/globals.css) 与 [`typography-design-system.md`](./typography-design-system.md)，本节仅明确列表页专属策略：

- **表头底色区分**：通栏列表工作面表头覆写为纯白（`--card`）；内嵌卡片表格保留 `--table-header` 极浅灰底。
- **交互色职责分工**：表格行 hover 始终使用中性灰（`--row-hover`），**冰蓝（`--sidebar-accent` / `--row-selected`）专留给有值筛选、行选中与预览高亮**。
- **字号与数字**：`<Table>` 默认继承 `13px`（`text-body-compact`），**单元格禁止手写 `text-sm`**；表头/徽章/副身份/单位/分页用 `text-xs`（`12px`）；所有金额、数量、编号、页码、计数挂 `.num`（右对齐列已自动附加）。
- **默认节奏**：默认行高 `density="comfortable"`（`48px`，高密度账表再显式传 `compact` `36px`）；工具栏与页头主控件高 `32px`（`h-control`），二级工具/分页/行内操作链高 `28px`（`h-control-sm`）。

---

## 3. 页面架构与 7 层垂直解剖

### 3.1 视觉版式线框图

```text
┌────────────────────────────────────────────────────────────────────────────────────────────┐
│ [Layer 1] 单行紧凑页头 (48px, bg-card, border-b, px=--scaffold-px)                         │
│  商品列表  │  全部商品 128   当前启用 115   当前停用 13           [↑ 导入] [↓ 导出] [+ 新建] │
├────────────────────────────────────────────────────────────────────────────────────────────┤
│ [Layer 2] 条件告警 / 导出进度条 (无则不渲染，零占位)                                        │
├────────────────────────────────────────────────────────────────────────────────────────────┤
│ [Layer 3] 主筛选与工具栏 (bg-card, px=--scaffold-px)                                       │
│  [🔍 搜索名称、编号或条码  ×] [类型：全部 ▾] [分类：全部 ▾] [▽ 更多筛选 2] [查询]           │
│                                                           ● 待查询 │ 查询中… │ [⊞ 列设置]  │
├ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┤
│ [Layer 4] 折叠已选条件薄底带 (仅展示「更多筛选」中已生效项，无则隐藏)                       │
│  已选条件： [上架：已上架 ×] [品牌：XXX ×]  清空                                            │
├ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┤
│ [Layer 5] 通栏高级筛选展开托盘 (点击「更多筛选」平滑滑出，分组单行胶囊，底部重置/查询)       │
├────────────────────────────────────────────────────────────────────────────────────────────┤
│ [Layer 6A] 纯白吸顶表头 (36px, sticky top-0)                                               │
│ [Layer 6B] 表格主体 (flex-1 独立纵横滚动, 48px 行高, 左冻结选择+名称 / 右冻结操作+预览)     │
│          ╭────────────────────────────────────────────────────────────────────────╮        │
│ [Dock]   │ 已选 [ 5 ] / 128 件 · 可上架 3 件（2 件将跳过） │ 全选本页 [✓ 批量上架 3] │ × │ │
│          ╰────────────────────────────────────────────────────────────────────────╯        │
├────────────────────────────────────────────────────────────────────────────────────────────┤
│ [Layer 6C] 吸底分页条 ([50 ▾] 条/页 · 共 128 条                     第 1/3 页 [«][‹][›][»])│
└────────────────────────────────────────────────────────────────────────────────────────────┘
```

### 3.2 组件与 Portal 协作拓扑

`ListWorkSurface` 通过 `TableToolbarScope`（Context + Portal）解耦筛选表单与表格控件，同页多表时每张表独立作用域，互不串扰：

```mermaid
flowchart TD
    PS["ListWorkspacePage (.erp-list-workspace-page)"] --> LWH["ListWorkspaceHeader (内联 views + tier 动作)"]
    PS --> AL["Alerts / ExportProgress"]
    PS --> LWS["ListWorkSurface (TableToolbarScope)"]

    LWS --> TB["主筛选行 (ListWorkspaceFilterBar + TableToolbarInlineControls)"]
    LWS --> CH["TableToolbarAppliedChipsHost (薄底带槽)"]
    LWS --> FT["TableToolbarFilterTrayHost (通栏托盘槽)"]
    LWS --> DT["ListDataTable / DataTable (layout='flush')"]
    LWS --> DK["ListSelectionDock (底部悬浮勾选胶囊，默认)"]

    TB -.->|Portal: inline-status / foldedChips / ListFilterTray| LWS
    DT -.->|Portal: DataTableViewOptions 列设置| TB
```

---

## 4. 核心区域行为与配置契约

### 4.1 页头与视图页签（`ListWorkspacePage` / `ListWorkspaceHeader`）
- **自动视图排版**：传入结构化 `views` 时，`2~4` 项自动内联页头同行（`variant="inline"`），`≥5` 项自动降级为独立视图行（`variant="bar"`），`<2` 项自动隐藏。
- **动作主次**：页面级操作（导入/导出/新建）全放页头；次要动作传 `tier: "quiet"`，唯一主动作（新建）放最右侧传 `tier: "primary"`。

### 4.2 主筛选栏、托盘与右侧工具区（`ListWorkspaceFilterBar`）
- **搜索与主筛选**：搜索框（`ListSearchField`）后紧跟最多 **2~3 个最高频常驻维度**，统一使用 `OptionCombobox` / 实体 Combobox（**禁 `Select` / `NativeSelect`**），必传 `filterLabel` 呈现内嵌前缀。
- **防重复计数原则**：`moreCount` 角标与下方 `FilterChip` **仅统计折叠在「更多筛选」托盘里的条件**（通过 `foldedChipKeys` 自动去重），主筛选行已可见条件不重复展示。
- **查询钮与状态降噪**：有未提交修改（`hasPendingChanges`）时顶栏「查询」自动升蓝、右侧亮起 `● 待查询`；托盘展开时顶栏查询钮隐藏，由托盘页脚「查询」作为唯一提交口。**空闲态 `resultStatus` 返回 `null`**，总条数统一由底部分页条承载。
- **高级筛选托盘**：默认 `morePresentation="popover"`（别名 `"tray"`）渲染为通栏平滑展开区，使用 `ListFilterSections` / `ListFilterSection`（语义 `fieldset/legend` 分组）+ `ListWorkspaceFilterField` 单行胶囊；即时筛选页传 `reactive={true}` 自动切换页脚文案与「完成」按钮。
- **工具栏职责与列设置边界**：
  - 查询/筛选归工具栏，新建/导入/导出/登记归页头；
  - 列设置（`DataTableViewOptions`）永久位于工具栏最右侧，**不得放入筛选表单或表头**；卡片视图或 `showColumnVisibility={false}` 时隐藏，空工具栏自动收起；
  - 窄窗口下工具栏自然换行、不横向撑破，核心操作（新建/导出/登记/调整）在任何宽度均保留。

### 4.3 批量勾选悬浮胶囊（`ListWorkSurface` Dock + `ListSelectionBar`）
- 传入 `selectionBar` 默认启用底部居中悬浮胶囊（`list-selection-dock`），零表体下推跳动；推荐配合 `selectionBarOpen={canBatch && selectedCount > 0}` 保持挂载以平滑播放退场动画。
- `ListSelectionBar` 内置 `useFrozenSelectionSnapshot` 冻结退场前非零计数（防闪 `0`）；表格滚动容器自动追加底部留白避免末行被遮挡，分页条同步隐去重复的「已选择 N 条」。
- 批量主动作优先用 `primaryAction` / `ListSelectionBarActionButton`：可执行数为 `0` 时自动降级为 `secondary` 禁用态并附 `title` 解释原因。

---

## 5. 表格契约、列宽与 8 类单元格范式

### 5.1 DataTable 结构契约
- `ListWorkSurface` 内必须使用 `layout="flush"`（推荐使用内置三态空态与失败重试的 `ListDataTable`）；`getRowId` 必须返回稳定不透明 ID，`rowLabel` 提供可读业务名。
- **排序真实性**：`manualSorting` 默认 `true`，仅在传入 `onSortingChange`（或 `manualSorting={false}`）时才渲染排序按钮，杜绝假箭头。
- **系统列与冻结**：开启 `enableRowSelection` 自动左冻结 `__selection`；传入 `onRowPreview` 自动右冻结 `__preview`（行 hover 时显露箭头）。常规列表默认展示 **6~8 列核心信息**，左冻结主身份列 `["name"]`，右冻结 `["actions"]`；低频辅助列设 `defaultColumnVisibility: false`。
- **数字间距保护与分页**：右对齐数值列（`data-align="end"`）与其后的左对齐列之间已由 CSS 自动加宽间距防贴脸；分页条默认 `[20, 50, 100]`（默认 `50`），单页左聚拢且不渲染无意义翻页钮，多页左右分散。

### 5.2 `meta.width` 语义列宽档位

禁止在 `ColumnDef` 上写死任意像素宽，统一消费 [`data-table-layout.ts`](../erp-client/components/business/data-table-layout.ts) 语义档位：

| `meta.width` | 默认宽 / 最小宽 | 适用列 |
| :--- | :--- | :--- |
| `flex` | `w-full` / `256px` | **全表至多 1 列**：主身份名称列 |
| `reference` | `320px` / `256px` | 关联单据摘要、长说明 |
| `tracks` | `288px` / `256px` | 多轴并行状态轨道 |
| `amount` | `176px` / `144px` | 金额、价格区间（配 `align: "end", numeric: true`） |
| `default` | `160px` / `128px` | 编号、人名、普通字段 |
| `status` | `128px` / `112px` | 状态徽章、开关列 |
| `quantity` | `128px` / `112px` | 数量、版本号（配 `align: "end", numeric: true`） |
| `rate` | `112px` / `96px` | 税率、比例（配 `align: "end", numeric: true`） |
| `actions` | `128px` / `112px` | **行尾操作列**（配 `align: "end"`，无需再手写 `tableClassName`） |

### 5.3 8 类标准单元格原语（`@/components/business`）

| 单元格类型 | 标准原语与关键约定 |
| :--- | :--- |
| **1. 主身份双行** | `<TableIdentityCell primary={name} secondary={stableNo} numericSecondary />`（首行 13px 中粗，次行 12px 等宽灰字带 `title`） |
| **2. 普通 / 长文本** | `<TableTextCell value={...} clamp={2} />`（继承 13px，空值自动降级 `—`，严禁手写 `text-sm`） |
| **3. 空值 / 未填写** | `<TableEmptyCell />`（淡灰 `—`，禁写 `"-"`/`"无"`）；业务未填写用 `variant="label" label="未填写"` |
| **4. 异步副查询** | `<TableAsyncCell pending={...} failed={...}>`（局部降级「读取中…」「暂不可查」，不阻塞主表） |
| **5. 金额 / 数量** | `meta: { align: "end", numeric: true, width: "amount" \| "quantity" }`；配合 `<MoneyValue display="compact" />` / `<QuantityValue />` |
| **6. 语义状态** | `<BusinessStatusBadge context="list" />`（带图标、禁枚举原值）；**常态健康状态用 `appearance="quiet"` 降噪**，异常/待处理用默认 `badge` 凸显；可点击状态用 `<TableStatusActionCell>` |
| **7. 行内开关** | `<TableSwitchCell canEdit={...} appearance="quiet" intermediateLabel={...} />`（无写权自动降级为只读状态徽章；高风险关闭走二次确认 Dialog） |
| **8. 行尾操作列** | `<TableRowActions maxInline={2} />` + `meta: { align: "end", width: "actions" }`（最多直出 2 个无框轻按钮，行 hover 自动点亮主蓝，溢出与破坏性项收入 `···` 菜单并自动 `stopPropagation`） |

---

## 6. 全生命周期状态与交互协议

### 6.1 加载、刷新、错误与空态决策矩阵

| 状态场景 | 判定条件 | 呈现要求 |
| :--- | :--- | :--- |
| **首屏加载** | `listQuery.isPending` | `ListWorkspacePage loading` 渲染标准骨架 |
| **保留旧数据刷新** | `isFetching && data.length > 0` | 不清空旧行，表头上方显示刷新条（轮询页可关 `showRefreshingBanner={false}`） |
| **表内首次加载** | `isFetching && data.length === 0` | 表体渲染 5 行逐列 `Skeleton` |
| **查询失败（最高优先）** | `isError \|\| !data` | `BusinessFailureState` + 重试按钮，**严禁把接口故障误报成「筛选无结果」** |
| **空态三分类** | `!failed && rows.length === 0` | 按 `noScope`（无数据范围，无按钮）→ `hasActiveFilters`（筛选无结果，提供「清除筛选」）→ `no-data`（首次无资料，有权提供「新建」）依次命中 |

> `DataTableBody` 已通过 `sticky left-0` + 容器查询确保宽表横向滚动时 `emptyState` / `errorState` 始终居中不漂移。

### 6.2 筛选草稿、URL 同步与提交协议
1. **视图页签即时生效**：点击立即写 URL、重置页码至第一页、清空跨页勾选。
2. **结构化条件统一提交**：搜索框与筛选均写本地 Draft，点「查询」或回车一次性校验并写回 URL、收起托盘、重置页码；按 `Esc` 收起托盘仅回滚托盘低频草稿；点 Chip `×` 或「清空」立即生效。
3. **URL 一一对应**：URL 中每个筛选参数必须对应可见控件或 Chip；深链带参打开仅显示已生效 Chip，**不自动弹出**高级筛选托盘。

### 6.3 跨页选择、批量确认与后台任务投递
- 跨页选择统一复用 [`useListSelection`](../erp-client/hooks/use-list-selection.ts)（按 `stableId` 存 Map，`resetKey` 随筛选/视图变化自动清空，最新行回显防过期快照）。
- 批量执行弹窗先预览分流（执行项 / 跳过项及原因）；全部成功清空选择，**部分失败仅保留失败项勾选态**支持一键重试。
- 导入等异步重任务提交后不阻塞本页，调用 `launchNavDelivery("background-task", triggerEl)` 投递至「后台任务」并弹带「查看任务」跳转的 Toast。

### 6.4 键盘导航与焦点管理

| 按键 | 行为规范 |
| :--- | :--- |
| `/` | `useListPageChrome()` 全局聚焦搜索框（输入控件内、带修饰键、或 Dialog/Sheet 打开时自动屏蔽） |
| `↑` / `↓` | 聚焦数据行时在相邻行间移动焦点 |
| `Enter` | 数据行触发 `onRowOpen`（回落 `onRowPreview`）；筛选表单内触发提交查询 |
| `Space` | 可选行切换勾选（行内交互控件自动拦截不冒泡） |
| `Esc` | 收起高级筛选托盘并回滚低频草稿；无浮层且有批量勾选时清空已选 |
| 焦点归还 | 点击行/操作前记录 `lastFocusedRowId`，抽屉/弹窗关闭后焦点还回 `[data-row-id="…"]` |

---

## 7. DOM ID 约定、复用骨架与验收清单

权限显隐与通用自动化 `id` 规则严格遵循 [`erp-client/AGENTS.md`](../erp-client/AGENTS.md) §6–§7（无权入口整段不渲染、URL 自动剔除无权筛选条件、动态片段用 `toAutomationIdSegment()` 清洗）。

### 7.1 列表专属 DOM ID 命名模式（`prefix = "{domain}-{entity}-list"`）

| 区域 | ID 模式 | 派生说明 |
| :--- | :--- | :--- |
| 页头视图与动作 | `{prefix}-metrics-preset-{key}`、`{prefix}-import` / `-export` / `-create` | 通过 `ListWorkspacePage` `views` / `actions` 传入 |
| 搜索与筛选栏 | `{prefix}-toolbar-search-input`（自动派生 `-clear`）、`{prefix}-toolbar-{field}`、`{prefix}-toolbar-filter-trigger`（兼容默认 `-more`）、`{prefix}-toolbar-query` | `ListWorkspaceFilterBar` `idPrefix="{prefix}-toolbar"` 自动派生；新页面推荐 `idConvention="standard"` |
| 已选条件与托盘 | `{prefix}-toolbar-chip-{key}`（自动派生 `-clear`）、`-clear-filters`、`-more-panel`、`-reset`、`-more-apply`（`reactive` 为 `-more-done`） | 由 `ListWorkspaceFilterBar` + `ListFilterTray` 自动派生 |
| 批量悬浮条 | `{prefix}-selection-select-page`、`-clear`、`-batch-{action}` | `ListSelectionBar` `idPrefix="{prefix}-selection"` 自动派生 |
| 表格、行动作与空/错态 | `{prefix}-table`（自动派生选择/列设置/分页子 ID）、`{domain}-{entity}-{id}-{action}`、`{prefix}-row-{id}-more`、`{prefix}-retry` / `-empty-clear-filters` / `-empty-create` | `ListDataTable` 传 `actionIdPrefix={PREFIX}` 按本规范派生 |

### 7.2 分层复用与最小骨架

- **跨站复用**：`@/components/business`（单元格原语、`ListWorkspacePage`、`ListWorkSurface`、`ListWorkspaceFilterBar`、`ListFilterSections`、`ListSelectionBar`、`ListDataTable`、`OptionCombobox`）+ `@/hooks/use-list-selection`。
- **业务域仅负责**：`features/<domain>/` 内的 TanStack Query、URL 参数同步、权限映射、列定义与业务弹窗。完整可运行实现直接参照标杆 [`products-list-page.tsx`](../erp-client/features/master-data/pages/products-list-page.tsx)：

```tsx
<ListWorkspacePage
    title="单据列表"
    views={{ ariaLabel: "单据状态筛选", items: viewItems }} // 2~4 项自动内联页头
    actions={[
        { id: `${PREFIX}-export`, actionKey: "export", label: "导出", icon: DownloadIcon, tier: "quiet", onClick: onExport },
        { id: `${PREFIX}-create`, actionKey: "create", label: "新建", icon: PlusIcon, tier: "primary", hidden: !canCreate, onClick: onCreate },
    ]}
    loading={listQuery.isPending}
    surface={{
        ariaLabel: "单据列表",
        toolbar: <ListWorkspaceFilterBar idPrefix={`${PREFIX}-toolbar`} idConvention="standard" foldedChipKeys={MORE_CHIP_KEYS} ... />,
        selectionBarOpen: canBatch && selection.selectedCount > 0,
        selectionBar: canBatch ? <ListSelectionBar idPrefix={`${PREFIX}-selection`} ... /> : undefined,
        table: <ListDataTable id={`${PREFIX}-table`} actionIdPrefix={PREFIX} entityName="单据" columns={columns} ... />,
    }}
/>
```

### 7.3 验收清单（QA Checklist）

- [ ] **通栏、纯白与单行页头**：沿 `--scaffold-px` 严格对齐，表头纯白无外框；2~4 项视图内联页头（`eyebrow=""` 无冗余描述），次要动作 `tier="quiet"`、仅主动作实心蓝。
- [ ] **筛选与去重**：统一 `OptionCombobox`（禁 `Select`/`NativeSelect`）；主筛选可见条件不重复计入 `moreCount` 或 `FilterChip`；空闲态 `resultStatus` 不重复报总数；深链带参不自动弹托盘。
- [ ] **工具栏隔离与窄窗**：列设置唯一居右，卡片视图/空工具栏隐藏，多表独立 `TableToolbarScope`；窄窗自然换行且不隐藏核心操作。
- [ ] **表格密度、单元格与冻结**：`layout="flush"`，正文继承 `13px`（无 `text-sm`），数字右对齐 `.num`，空值淡灰 `—`，常态健康状态 `appearance="quiet"`，行操作最多直出 2 项；左冻结选择+名称、右冻结操作+预览，滚后显微影。
- [ ] **悬浮批量条**：默认 `list-selection-dock` 零表体跳动，退场不闪 `0`，`Esc` 清空，分页条不重复显示已选数，切视图/筛选自动清空已选。
- [ ] **全状态、键盘与门禁**：错误态优先于空态且三态空态完备、横滚不漂移；`/` `↑/↓` `Enter` `Space` `Esc` 与焦点归还完好；通过 `npm run lint:ui-theme`。
