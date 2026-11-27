# ERP 详情页设计系统（Detail Workspace Design System）

> **设计基准标杆**：
> - 主数据编辑型：[`erp-client/features/master-data/pages/product-detail-page.tsx`](../erp-client/features/master-data/pages/product-detail-page.tsx)（商品详情）
> - 单据双栏型：[`erp-client/features/sales-orders/pages/sales-order-detail-page.tsx`](../erp-client/features/sales-orders/pages/sales-order-detail-page.tsx)（销售单详情）
>
> **主题体系**：飞书 Universe Design / 纯白通栏工作面（与 [`typography-design-system.md`](./typography-design-system.md)、[`list-table-design-system.md`](./list-table-design-system.md) 同源）  
> **适用范围**：桌面端主数据编辑中心（商品、供应商、客户、仓库等）与正式单据详情页（销售单、采购单、合同、供给资料等）。

---

## 1. 设计理念与五条黄金法则

详情页必须与列表页共享「纯白通栏 + 水平细线 + 无框柔底轻控件 + 13px 紧凑节奏」，杜绝进入详情页时跳回「浅灰画布 + 多层白卡套娃」的割裂感。

1. **纯白通栏工作面，彻底消灭「套娃卡片」**
   - `DetailWorkspacePage` 铺满纯白底色（`bg-card`），禁止外层 `surfacePanelClassName` 边框、内层灰底或嵌套 `<Card>`。
   - 页头、分区 Tabs、分区标题、表单首列与内嵌表首列沿 `--scaffold-px` 严格左对齐（断点定义见 [`app/globals.css`](../erp-client/app/globals.css)）。
   - 分区之间仅靠留白（`py-6`）与 `1px` 细线（`border-t border-border/60`）分层；双栏详情的右侧摘要栏以 `1px` 竖细线（`border-l border-border/60`）分隔。
2. **身份头 + 分区 Tabs 一体化吸顶**
   - `DetailWorkspaceChrome` 将返回行、缩略图、18px 标题、主状态、元信息、动作与通栏 Tabs 整合为吸顶头部（`sticky top-0 z-20 bg-card border-b border-border/60`）。
   - 静止态零阴影，仅在页面滚动发生遮挡（`data-scrolled="true"`）时显现微影；通栏 KPI 摘要放 `DetailWorkspaceBody.summary`（不吸顶），不使用已废弃的 `Chrome.summary`。
3. **单栏表单限宽保舒适，双栏主列贴齐竖细线，表格全宽保密度**
   - `DetailWorkspaceSection` 提供两档语义宽度：
     - `width="form"`：单栏下 `max-w-4xl`（约 `896px`），避免宽屏超长输入框；在双栏容器（`[data-slot="detail-workspace-split"]`）中自动解除截断，保持竖线两侧对称留白；
     - `width="full"`：`100%` 铺满，用于 SKU 价格矩阵、单据行项目表、图片画廊等宽内容。
4. **标签克制退后，保存按需浮现（Dirty Save Dock）**
   - 表单标签 `12px`（`text-foreground/75`）退后于 `13px` 输入值；必填星号 `<RequiredMark />` 紧贴标签右侧 `2px`。
   - **创建态**：页头最右保留唯一实心飞书蓝「创建」主按钮。
   - **编辑态**：未修改时页头保持极净（仅放静默次要/危险动作如「停用」）；**发生修改后，页面底部居中平滑上浮 `DetailWorkspaceSaveDock`（`● 已修改 N 项 · 取消修改 / 保存更新`）**，跨 Tab 可见、支持 `Cmd/Ctrl + S`，且不与独立实时保存子 Tab（如「供应商供给」）的「添加」主按钮冲突。
5. **表单柔底轻描边，不可修改用带锁轻表面，内联表静止无框**
   - 表单网格统一使用自包含 `<DetailFormGrid>`（脱离详情页壳置于弹窗/抽屉内同样生效）；编辑态不可修改字段统一使用 [`<ReadOnlyField>`](../erp-client/components/form/read-only-field.tsx) 替代沉重的禁用控件。
   - 内嵌可编辑表格统一使用自包含 `<DetailInlineTable>`（纯白表头、无左右外框、单元格输入静止无框柔底、悬停微深、聚焦亮蓝框光环），禁止再手写原始 `data-slot="detail-form-grid"` / `data-slot="detail-inline-table"` 容器。

---

## 2. 页面架构与垂直解剖（编辑态示例）

```text
┌────────────────────────────────────────────────────────────────────────────────────────────┐
│ [Sticky Chrome] 纯白通栏吸顶头部 (bg-card, border-b border-border/60, px=--scaffold-px)     │
│  ┌────┐ 商品主标题 18px Semibold  [✓ 当前启用]  (● 有未保存修改)        [停用]  (创建态:[创建])│
│  │44px│ 商品编号：SPU... · 品牌 · 分类 · 类型 · 单位：台               (quiet-danger)        │
│  └────┘                                                                                    │
│  商品资料      供应商供给      图片与详情      变更记录与引用                                │
│  ━━━━━━━━ (2px 蓝条压盖通栏底线，左沿对齐 --scaffold-px)                                    │
├────────────────────────────────────────────────────────────────────────────────────────────┤
│ [Body.summary (可选，不吸顶)] 通栏 KPI 金额摘要带 (DetailWorkspaceMetrics variant="bar")    │
│ [Body.alerts (可选)] 条件告警 / 资料同步差异横幅 (empty:hidden，无告警零占位)                │
├────────────────────────────────────────────────────────────────────────────────────────────┤
│ [Section 1 · width="form"] 基础信息 (无卡片边框，12px 沉稳标签 + 柔底输入，DetailFormGrid)   │
│  基础信息                                                                                  │
│  商品名称* (8 col)                                          商品类型 (4 col · ReadOnlyField)│
│  基础单位* (4 col)              分类* (4 col)               品牌* (4 col)                  │
│  商品描述 (12 col · 舒适宽度)                                                              │
├────────────────────────────────────────────────────────────────────────────────────────────┤
│ [Section 2 · width="full"] 规格与 SKU (1px 细线分隔，DetailInlineTable 全宽无框)            │
│  规格与 SKU  [1 个 SKU]  默认规格                              [修改规格 ∨]  [查看商品库存]  │
│  SKU 名称与规格*        SKU 编码/条码      代发价   集采价   起订量   市场价      状态       │
│  ────────────────────────────────────────────────────────────────────────────────────────  │
│  [48px图] [柔底无框输入]  SKU...-01        [¥ 277]  [¥ 246]  [  30]  [¥ 499]  [✓ 已上架]    │
│                                                                                            │
│                ╭──────────────────────────────────────────────────────────────╮            │
│ [Save Dock]    │ ● 已修改 2 项 · 商品名称、市场价    [取消修改]  [保存更新]    │ (脏态上浮) │
│                ╰──────────────────────────────────────────────────────────────╯            │
└────────────────────────────────────────────────────────────────────────────────────────────┘
```

---

## 3. 字号、色彩与控件规范

字号与令牌严格遵循 [`typography-design-system.md`](./typography-design-system.md)（5+4 体系）与 [`app/globals.css`](../erp-client/app/globals.css)：

- 对象主标题 `text-page-title`（`18px`），分区标题 `text-section-title`（`15px`，**标题下方不再画冗余 `border-b`**），正文与输入值继承 `13px`（金额/数量/编号一律加 `.num`），字段标签/表头/元信息 `text-xs`（`12px`），未保存修改微胶囊 `DetailWorkspaceDirtyBadge` 用 `text-tiny`（`11px`）。

### 控件分级矩阵

| 位置 | 视觉层级 | 标准实现 |
| :--- | :--- | :--- |
| 唯一主动作（创建 / 独立提交 / SaveDock 保存） | 实心飞书蓝 | `DetailWorkspaceActionButton tier="primary"` 或 `LoadingButton size="sm" variant="default" className="px-3.5"`（定高 `h-control` `32px`） |
| 页头次要动作（取消修改 / 导出 / 打印） | 无框轻按钮 | `DetailWorkspaceActionButton tier="quiet"` 或 `Button size="sm" variant="ghost" className={detailWorkspaceStyles.quietButton}` |
| 页头破坏性动作（停用 / 作废 / 删除） | 静默危险轻按钮 | `DetailWorkspaceActionButton tier="quiet-danger"` 或 `Button size="sm" variant="ghost" className={detailWorkspaceStyles.quietDangerButton}`（静止灰字，悬停显柔和红底红字） |
| 分区工具按钮（修改规格 / 批量改价 / 查看库存） | 无框浅灰柔底 | `Button size="sm" variant="ghost" className={detailWorkspaceStyles.subtleButton}`（展开态自动切冰蓝） |
| 状态表达 | 带图标语义徽章 | 统一用 `StatusBadge` / `BusinessStatusBadge`，禁止裸 `<Badge>` 无图标表达状态 |

---

## 4. 复用原语与最小骨架

全部详情工作面原语位于 [`erp-client/components/business/detail-workspace.tsx`](../erp-client/components/business/detail-workspace.tsx)（经 `@/components/business` 再导出），只读字段位于 [`erp-client/components/form/read-only-field.tsx`](../erp-client/components/form/read-only-field.tsx)（经 `@/components/form` 导出并注册至 `useAppForm`）。完整 Props 与细节以组件 TypeScript 定义及标杆页源码为准：

| 组件 / 工具 | 核心职责 |
| :--- | :--- |
| `DetailWorkspacePage` / `DetailWorkspaceSkeleton` | 纯白通栏页壳与纯白加载骨架（防止加载期闪出灰底） |
| `DetailWorkspaceChrome` / `DetailWorkspaceMeta` / `DetailWorkspaceDirtyBadge` | 一体化吸顶头（返回、媒体、18px 标题、状态、元信息、`·` 自动分隔与滚动微影） |
| `DetailWorkspaceActionButton` / `detailWorkspaceStyles` | 动作分级按钮（`primary` / `quiet` / `quiet-danger`）与共享轻样式 |
| `DetailWorkspaceTabs` / `DetailWorkspaceSubTabs` | 贴底通栏一级线型 Tabs（`<2` 项自动隐藏）与分区内二级柔底分段条 |
| `DetailWorkspaceBody` / `DetailWorkspaceSection` | 承载非吸顶 `summary`、告警槽、纵向细线分区（`width="form" \| "full"`）及可选单竖线 `sidebar` 双栏 |
| `DetailWorkspaceMetrics` / `DetailWorkspaceFacts` / `DetailHint` | 容器查询驱动的无框 KPI 带、只读键值信息栅格与业务口径按需浮层 |
| `DetailFormGrid` / `DetailInlineTable` / `ReadOnlyField` | 自包含柔底表单网格（`layout="grid" \| "stack"`）、无框内联编辑表（`frame="inline" \| "scroll" \| "none"`）与带锁只读轻表面 |
| `DetailWorkspaceSaveDock` | 编辑态底部居中悬浮保存胶囊（跨 Tab 可见、退场冻结计数防闪 `0`、`Cmd/Ctrl + S`） |

### 最小页面骨架

```tsx
<DetailWorkspacePage>
    <form id="entity-detail-form" className="flex min-w-0 flex-1 flex-col" onSubmit={onSubmit}>
        <DetailWorkspaceChrome
            title={title}
            back={{ id: "entity-detail-back", label: "返回列表", onClick: onBack }}
            primaryStatus={{ label: "当前启用", tone: "success" }}
            titleExtra={!isCreate && dirty ? <DetailWorkspaceDirtyBadge /> : null}
            meta={<DetailWorkspaceMeta items={[<span key="no" className="num">编号：{stableNo}</span>, categoryLabel]} />}
            secondaryActions={
                !isCreate ? (
                    <DetailWorkspaceActionButton tier="quiet-danger" onClick={onDisable}>
                        停用
                    </DetailWorkspaceActionButton>
                ) : null
            }
            primaryAction={
                isCreate ? (
                    <DetailWorkspaceActionButton tier="primary" type="submit" loading={pending}>
                        创建
                    </DetailWorkspaceActionButton>
                ) : null
            }
            tabs={<DetailWorkspaceTabs value={section} onValueChange={setSection} items={SECTIONS} tabIdPrefix="entity-detail-tab" />}
        />

        <DetailWorkspaceBody summary={summaryBar} alerts={alerts}>
            <DetailWorkspaceSection title="基础信息" width="form">
                <DetailFormGrid>
                    <div className="sm:col-span-8">{/* form.AppField 可编辑字段 */}</div>
                    <ReadOnlyField id="entity-detail-type" className="sm:col-span-4" label="对象类型" value={typeLabel} title="创建后不可修改" />
                </DetailFormGrid>
            </DetailWorkspaceSection>

            <DetailWorkspaceSection title="明细表" width="full" actions={sectionActions}>
                <DetailInlineTable frame="scroll">{/* 金额/数量列 data-align="end" + .num */}</DetailInlineTable>
            </DetailWorkspaceSection>
        </DetailWorkspaceBody>

        {!isCreate ? (
            <DetailWorkspaceSaveDock
                open={dirty}
                changeCount={changes.length}
                summary={changes.join("；")}
                saving={pending}
                enableSaveShortcut={!anyDialogOpen}
                onSave={onRequestSave}
                actions={
                    <DetailWorkspaceActionButton tier="quiet" disabled={pending} onClick={onReset}>
                        取消修改
                    </DetailWorkspaceActionButton>
                }
            />
        ) : null}
    </form>
</DetailWorkspacePage>
```

---

## 5. 验收清单（QA Checklist）

- [ ] **零套娃与单基准对齐**：整页纯白通栏，无外层灰底与多层卡片边框；头、Tabs、分区、表单与内联表首列严格对齐 `--scaffold-px`；加载期用 `DetailWorkspaceSkeleton` 无灰闪。
- [ ] **吸顶与保存解耦**：头部滚后显微影；创建态页头仅 1 个主蓝按钮，编辑态页头极净、脏态由底部 `DetailWorkspaceSaveDock` 承接并支持 `Cmd/Ctrl + S`。
- [ ] **动作克制与状态规范**：次要与破坏性按钮均为无框轻按钮；状态统一带图标 `StatusBadge`；必填星号紧贴标签右侧 `2px`。
- [ ] **表单与内联表原语**：表单使用 `<DetailFormGrid>`（单栏受 `max-w-4xl` 约束、双栏贴齐竖线），不可改字段用 `<ReadOnlyField>`，内联编辑表用 `<DetailInlineTable>`（右对齐数值带 `.num`），零手写 `data-slot`。
- [ ] **工程契约**：遵循 [`erp-client/AGENTS.md`](../erp-client/AGENTS.md) §6–§7（稳定原生 `id`、权限显隐、无障碍 `<h2>`）并通过 `npm run lint:ui-theme`。
