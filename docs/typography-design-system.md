# ERP 排版与字号设计系统（Typography Design System）

> **适用范围**：`erp-client` 全站（`app/`、`components/`、`features/`、`lib/`），与 [`list-table-design-system.md`](./list-table-design-system.md)、[`detail-page-design-system.md`](./detail-page-design-system.md)、[`task-page-design-system.md`](./task-page-design-system.md) 及 [`sheet-design-system.md`](./sheet-design-system.md) 100% 同源。  
> **主题体系**：飞书 Universe Design 高效率紧凑桌面排版。  
> **Token 真源**：[`erp-client/app/globals.css`](../erp-client/app/globals.css)（`@theme`）× [`erp-client/lib/theme-tokens.ts`](../erp-client/lib/theme-tokens.ts)（`themeTextNames`）× [`erp-client/scripts/check-ui-theme.mjs`](../erp-client/scripts/check-ui-theme.mjs)。

---

## 1. 设计目标与五条硬约束

建立全站唯一、可由静态门禁自动校验的字号与行高体系，杜绝裸物理字号混用与跨组件层级倒置。

1. **绝不修改根字号（`html` 保持 `16px`），在 `body` 确立桌面默认正文 `13px`**
   - `rem` 始终以 `16px` 为基准，保证所有 `--spacing-*` 与高度断点零漂移。
   - `body` 默认应用 `text-body-compact`（`13px / 20px`）；常规正文、表格单元格与控件文本直接继承 `13px`，**无需处处重复声明 `text-body-compact`**。
2. **语义角色优先，禁用裸物理字号**
   - 桌面管理端非豁免代码仅允许消费 **5 档文本角色** 与 **4 档 KPI 数值角色**。
   - 禁止使用 Tailwind 原始物理字号类（`text-sm`、`text-base`、`text-lg`、`text-xl`、`text-2xl`–`text-9xl`）、任意字号 `text-[...]` 及内联 `style={{ fontSize }}` / `fontSize` prop。
3. **保持 `≥ 2px` 正文以上阶梯，底线 `11px`**
   - 全站最小可读字号为 **`11px`（`text-tiny`）**，禁止 `10px`（`text-2xs`）。
   - 正文之上严格保持清晰阶梯：**`13px` 正文 → `15px` 分区/卡片/弹窗标题 → `18px` 页面主标题 → `20/24/28/40px` KPI 专用数值**。
4. **行高随字号 Token 成对绑定，适配中文阅读**
   - 所有字号 Token 在 `app/globals.css` 的 `@theme` 中成对定义 `--text-<name>` 与 `--text-<name>--line-height`。
   - `text-xs`（`12px`）默认行高统一为 `18px`（`1.125rem`）；**仅单行极紧凑角标或精确排版允许局部覆盖 `leading-none` / `leading-4`**。
5. **豁免边界显式白名单化**
   - 仅第 5 节列出的 **4 类豁免区**允许使用额外字号，并在 `scripts/check-ui-theme.mjs` 中登记路径；其余文件一律受自动化门禁约束。

---

## 2. 权威字号阶梯（唯一真相）

### 2.1 字体栈与数字排版

- **中文正文栈（`--font-sans` / `--font-heading`）**：内置 `@fontsource-variable/noto-sans-sc` + 系统无衬线回退（见 `app/globals.css`）。
- **等宽栈（`--font-mono`）**：用于代码、JSON 载荷、技术标识。
- **业务数字排版（`.num`）**：所有金额、数量、税率、日期时间、单号、SKU 编号、账号、税号、计数角标**必须**加 `.num`（启用 `tabular-nums lining-nums slashed-zero`）；右对齐表格列（`data-align="end"`）已自动附加 `.num`。

### 2.2 文本层级阶梯（5 档）

| 档位 | Token / Tailwind 类 | 字号 / 行高 | 推荐字重 | 标准使用场景 | 明确禁止 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **微标** | `text-tiny` | `11px / 16px` | `font-medium` / `font-semibold` | **仅限 1–6 字非正文微件**：计数角标、`Kbd`、60px 窄轨短签、分组 Eyebrow、未保存/待查询微胶囊、口径副标 | 完整句子、段落说明、表单正文、表格常规单元格 |
| **辅助 / 标签** | `text-xs` | `12px / 18px` | 标签/表头/徽章 `font-medium`；说明 `font-normal` | 表单 `Label` / `FieldDescription` / `FieldError`、表头 `<th>`、`StatusBadge` / `Badge`、`FilterChip`、元信息行、次身份编号、单位、分页条、`Tooltip`、时间戳、`dt` | 主名称、主输入值、单据核心事实值 `dd`、页面主操作文案 |
| **核心正文（默认）** | `text-body-compact` *(继承 `body`)* | `13px / 20px` | 正文 `font-normal`；主名称/强调 `font-medium`；块内子标题 `font-semibold` | **全站默认工作面字号**：表格单元格、输入/下拉控件、按钮、导航项、视图/分区 Tab、菜单、弹窗/抽屉/卡片/告警正文、描述列表值 `dd`、行操作链 | 写 `text-sm`；表格与常规容器内重复声明 |
| **二级结构标题** | `text-section-title` | `15px / 22px` | `font-semibold tracking-tight` | 分区标题 `<h2>`（`DetailWorkspaceSection`）、任务页头标题、`CardTitle`、`DialogTitle`、`AlertDialogTitle`、`DrawerTitle`、`PopoverTitle`、`EmptyTitle`、带图 `QuickPreviewSheet` 紧凑标题 | 用 `text-base` / `text-lg` / `text-xl` 替代 |
| **页面主标题** | `text-page-title` | `18px / 26px` | `font-semibold tracking-tight` | 列表/详情页面唯一主标题 `<h1>`（`ListWorkspaceHeader`、`DetailWorkspaceChrome`）、无图默认 `SheetTitle` | 用 `text-lg`–`text-2xl`；任何浮层标题不得超过 `18px` |

> **`h3` / 块内子标题**：分区（`15px`）内再细分小块标题时，使用 **`13px`（继承正文）+ `font-semibold text-foreground`**，不引入 `14px` 档位。

### 2.3 关键指标 / KPI 数值阶梯（4 档，仅限 `.num` 数值）

专用于重点汇总金额、统计数字与经营看板指标，**必须配合 `.num font-semibold tracking-tight`**，严禁用于普通中文标题：

| 档位 | Token / Tailwind 类 | 字号 / 行高 | 标准使用场景 |
| :--- | :--- | :--- | :--- |
| **紧凑指标** | `text-value-compact` | `20px / 28px` | `MetricItem density="compact"`、任务页次级决策 KPI、侧栏汇总数字 |
| **分区汇总** | `text-value-section` | `24px / 32px` | `MoneyValue size="section"`、`MetricItem density="default"`、任务页主 KPI、角色工作台单行 KPI |
| **页面摘要** | `text-value-summary` | `28px / 36px` | `MoneyValue size="summary"`、大卡片主汇总金额 |
| **首屏主值** | `text-value-hero` | `40px / 44px` | `MoneyValue size="hero"`、单据/看板唯一视觉焦点总额 |

### 2.4 Token 注册与 `tailwind-merge` 同步

- 完整 CSS 变量定义以 [`erp-client/app/globals.css`](../erp-client/app/globals.css) `@theme` 为唯一真源（不在文档重复抄录）。
- 新增或修改自定义 `--text-*` 时，须同步维护 [`erp-client/lib/theme-tokens.ts`](../erp-client/lib/theme-tokens.ts) 的 `themeTextNames`（排除 Tailwind 内置名 `xs`），避免 `tailwind-merge` 将语义字号类与颜色类互相覆盖。

---

## 3. 禁用字号与替代映射

| 禁止项（桌面非豁免区） | 规范替代方案 |
| :--- | :--- |
| `text-2xs`（`10px`） | 极小角标/窄轨短签改用 `text-tiny`（`11px`）；可读文案改用 `text-xs`（`12px`） |
| `text-sm`（`14px`） | 常规正文直接删除（继承 `body` `13px`）；显式覆盖写 `text-body-compact` |
| `text-base`（`16px`） | 分区/卡片/弹窗标题改用 `text-section-title`（`15px`）；仅 `<Input>`/`<Textarea>` 保留 iOS 防缩放特例 |
| `text-lg` / `text-xl`（`18/20px`） | 页面/默认抽屉标题用 `text-page-title`（`18px`）；二级标题用 `text-section-title`（`15px`）；紧凑 KPI 用 `text-value-compact`（`20px`） |
| `text-2xl`–`text-9xl` | KPI/汇总金额用 `text-value-section` / `text-value-summary` / `text-value-hero`；普通标题降级至 `text-page-title` 或 `text-section-title` |
| `text-[...]` 与内联 `fontSize` | 改用对应语义 Token 类（全仓禁止，含 `components/`） |

---

## 4. 共享组件字号契约矩阵

| 组件 / 槽位 | 规范字号 | 字重与约束 |
| :--- | :--- | :--- |
| `body` 根正文 | `text-body-compact` (`13px`) | `font-normal` |
| 页面主标题 `<h1>`（`ListWorkspaceHeader` / `DetailWorkspaceChrome`） | `text-page-title` (`18px`) | `font-semibold tracking-tight` |
| 页面副标题 / 元信息（`DetailWorkspaceMeta` 等） | `text-xs` (`12px`) | `font-normal text-muted-foreground` |
| 分区标题 `<h2>`（`DetailWorkspaceSection` 等） | `text-section-title` (`15px`) | `font-semibold tracking-tight` |
| `Card` / `Dialog` / `AlertDialog` / `Drawer` / `Popover` | 容器 `text-body-compact` (`13px`)；标题 `text-section-title` (`15px`)；描述 `text-xs` (`12px`) | 确认弹窗以说明为正文时可用 `13px` |
| `Sheet` / `QuickPreviewSheet` / `TaskActionSheet` | 容器 `text-body-compact` (`13px`)；默认 `SheetTitle` `text-page-title` (`18px`)；带 `headerMedia` 紧凑态 `text-section-title` (`15px`)；描述 `text-xs` (`12px`) | 抽屉标题绝不超过页面主标题 `18px` |
| 表单原语（`Label` / `FieldLabel` / `FieldDescription` / `FieldError`） | `text-xs` (`12px`)；`FieldLegend(legend)` `text-section-title` (`15px`)；`FormError` / `FormValidationSummary` `text-body-compact` (`13px`) | 标签退后于 `13px` 输入值（`text-foreground/75`） |
| 输入与下拉控件（`Input` / `Textarea` / `Combobox` / `CommandInput` / `InputGroup*`） | 桌面统一 `text-body-compact` (`13px`)；`Input` / `Textarea` 保留 `text-base md:text-body-compact` 防 iOS 缩放 | 输入值、前后缀与选项同字号 |
| `Button` | `default` / `sm` / `lg`：`text-body-compact` (`13px`)；`xs`：`text-xs` (`12px`) | `font-medium` |
| `Table` / `DataTable` | `<table>`：`text-body-compact` (`13px`)；`<th>` / `<caption>`：`text-xs` (`12px`) | 单元格直接继承 `13px`，严禁写 `text-sm` |
| `Tabs` | `TabsTrigger`：`text-body-compact` (`13px`)；`TabsContent` 继承 `13px` | 标签头与内容区字号对齐 |
| `Alert` & `Toast` | 标题 `text-body-compact font-medium` (`13px`)；描述 `text-xs` (`12px`)（单段纯文字提示可用 `13px`） | 描述绝不大于标题 |
| `Badge` / `StatusBadge` / `FilterChip` / `Kbd` | 徽章与 Chip 统一 `text-xs` (`12px`)；`Kbd` / 计数角标 / Eyebrow / 未保存微胶囊 `text-tiny` (`11px`) | 避免 `11px` / `12px` 徽章混用 |
| `DescriptionList` / `DetailWorkspaceFacts` / `WorkspaceFactGrid` | `dt`：`text-xs font-medium text-muted-foreground` (`12px`)；`dd`：`text-body-compact text-foreground` (`13px`) | 键轻值重，对齐表单字号 |
| `Empty` 空状态 | `EmptyTitle`：`text-section-title` (`15px`)；`EmptyDescription`：`text-body-compact` (`13px`) | 不抢页面主标题层级 |
| `Sidebar` & `Topbar` | 窄轨短签/角标 `text-tiny` (`11px`)；分组标题/辅助信息 `text-xs` (`12px`)；菜单项/页签 `text-body-compact` (`13px`) | 收敛为清晰 3 档 |
| `MoneyValue` / `MetricItem` | 按尺寸消费 `text-value-compact/section/summary/hero`；标签与单位 `text-xs` (`12px`) | 必须带 `.num` |

---

## 5. 四类显式豁免区（Allowed Exceptions）

仅以下 4 类场景在 `scripts/check-ui-theme.mjs` 中显式豁免桌面管理端白名单：

1. **移动端防 iOS 自动缩放输入特例**
   - 位置：`erp-client/components/ui/input.tsx`、`erp-client/components/ui/textarea.tsx`
   - 规则：允许 `text-base md:text-body-compact`（`< 768px` 保持 `16px` 防 iOS 聚焦放大，桌面端为 `13px`）。
2. **纸质正式打印单据（Print Surface）**
   - 位置：`erp-client/components/business/paper-document.tsx`（非紧凑打印分支）
   - 规则：面向 A4 打印核对，允许 `text-sm` / `text-base` / `text-lg` / `text-3xl`。
3. **移动端客户选品页（Mobile Public Surface）**
   - 位置：`erp-client/app/s/[token]/**`、`erp-client/features/sales-selection/pages/public-selection-page.tsx`、`erp-client/features/sales-selection/components/public-selection-*.tsx`
   - 规则：C 端移动基线 `text-sm`（`14px`），允许 `text-sm`–`text-2xl`；**仍禁 `text-2xs` 与 `text-[...]`**。`features/sales-selection/` 下后台管理页**不豁免**。
4. **品牌登录展示页（Auth Showcase Surface）**
   - 位置：`erp-client/features/auth/components/login-stage.tsx`、`login-stage-art.tsx`、`login-form.tsx`、`erp-client/features/supplier-portal/pages/login-page.tsx`
   - 规则：允许 `text-sm` / `text-2xl` / `text-3xl`；**仍禁 `text-2xs` 与 `text-[...]`**。`features/supplier-portal/` 其余工作台页面**不豁免**。

---

## 6. 语义标题与无障碍契约

| 语义标签 | 桌面默认视觉角色 | 允许特例 |
| :--- | :--- | :--- |
| `<h1>` | 列表/详情页 `text-page-title`（`18px`）；任务页紧凑页头 `text-section-title`（`15px`） | 第 5 节豁免区 |
| `<h2>` | `text-section-title`（`15px`），优先由 `DetailWorkspaceSection` 渲染 | 轻预览 Sheet 等紧凑内部分组可用 `13px font-semibold` |
| `<h3>` | 继承正文 `13px font-semibold text-foreground`；次级分组标签可用 `text-xs font-medium text-muted-foreground` | 禁止大于所在分区的 `<h2>` |

---

## 7. 自动化护栏（`npm run lint:ui-theme`）

由 [`erp-client/scripts/check-ui-theme.mjs`](../erp-client/scripts/check-ui-theme.mjs) 对 `app/`、`components/`、`features/` 非测试源码与 CSS 执行零白名单强校验：

1. **字号白名单校验**：非豁免文件仅允许 5+4 语义字号类，拦截裸物理字号（`text-sm`–`text-9xl`）、`text-2xs`、任意值 `text-[...]` 与内联 `fontSize`。
2. **表格与列定义专项校验**：所有 `*column*` / `*table*` 文件（豁免 `paper-document.tsx`）禁止 `text-sm`。
3. **行高覆盖守卫**：局部行高覆写仅放行 `leading-none` / `leading-4` 等紧凑特例。
4. **令牌注册一致性**：校验 `app/globals.css` 自定义 `--text-*` 与 `lib/theme-tokens.ts` `themeTextNames` 双向同步。
