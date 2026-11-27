<!-- BEGIN:nextjs-agent-rules -->

# This is NOT the Next.js you know

This version has breaking changes — APIs, conventions, and file structure may all differ from your training data. Read the relevant guide in `node_modules/next/dist/docs/` (resolved from this file's directory; in monorepos the `next` package may not be visible from the repo root) before writing any code. Heed deprecation notices.

This block is written and re-added by `next dev` — verify at `node_modules/next/dist/server/lib/generate-agent-files.js`. Removing it from a diff only re-creates the uncommitted change; committing it with your work keeps the tree clean.

<!-- END:nextjs-agent-rules -->

# erp-client 开发规范

## 效率要求

非我主动要求时，不要使用 use computer 或 use browser 技能。

## 1. 本项目是纯 SPA

产品形态是客户端 SPA。Next.js App Router 只做路由壳。

- `app/**/page.tsx` 只做 `metadata`、`Suspense` 和 feature 页面组件。业务 UI、表单、列表、弹窗放在 `"use client"` 的 feature 组件里。
- 数据请求与业务状态在 Client Component 中完成。不在 Server Component、layout 或 Route Handler 里查库、调业务 API 再 hydrate。
- 不用 Server Actions 做常规读写，不用 `cookies()` / `headers()` 做页面数据，不用 `export const dynamic` / `revalidate` 服务业务数据，也不用 `fs` 或服务端-only SDK 支撑页面渲染。

## 2. 网络请求走 TanStack Query 和 `@/lib/api`

`QueryProvider` 在 `app/layout.tsx`。默认 `staleTime` 等在 `lib/query-client.ts`。

- 查询用 `useQuery` / `useSuspenseQuery` / `useInfiniteQuery` / `useQueries`，变更用 `useMutation`，缓存读写用 `queryClient`。
- 请求函数放在 `features/<domain>/api.ts`（共享客户端在 `lib/api/`），内部使用 `apiGet` / `apiPost` / `apiPut` / `apiDelete` 等（`lib/api/client.ts`）。调用点只在 `queryFn` / `mutationFn`。
- hook 与 `queryKey` 放在 `features/<domain>/hooks/queries.ts`。根上的 `queries.ts` 只做再导出。`queryKey` 按资源分层（`all` / `list` / `detail`），使用稳定、可序列化结构。
- 写操作成功后 `invalidateQueries` 或乐观更新。组件只消费这些 hook。
- 不用 `useEffect` 加手动请求代替 Query，不在组件里自行维护 loading、error、缓存和重试。

## 3. 表单走 TanStack Form

入口是 `components/form` 的 `useAppForm` / `withForm` / `withFieldGroup`。已注册控件见 `components/form/index.ts`。

- 业务表单用 `useAppForm`。校验用 Zod 或其它 Standard Schema，挂在 `validators.onChange` / `onBlur` / `onSubmit`，或字段的 `validators`。
- `defaultValues` 给全，类型与 schema 的 input 一致。错误走 field `meta.errors`。大表单用 `withForm` / `withFieldGroup`。
- 编辑页用 `useQuery` 的结果做 `defaultValues` 或 `form.reset`。提交在 `onSubmit` 里 `mutate` / `mutateAsync`（第 2 节）。
- 新控件在 `components/form/` 用 `useFieldContext` 绑定，并登记进 `createFormHook`。
- 不引入 `react-hook-form`、`formik`、`final-form`。不用 `useState` / `useReducer` 手写整表字段、校验和提交流（单个无关紧要的 UI toggle 除外）。不用非受控 `<form>` + `FormData` 承载复杂业务表单。

## 4. 数值、模块边界与设计系统

- 金额、数量、税率用 `lib/fixed-decimal.ts`。不用 `Number()`、`parseFloat` 或 epsilon 比较（`lint:fixed-decimal` 自动校验）。
- `features/*` 之间禁止循环 import（`lint:feature-cycles` 自动校验）；组件层严禁反向导入 `features/*`。
- UI 复用 `components/ui`（shadcn / Base UI）与 `components/business`，字号、令牌与浮层门禁由 `npm run lint:ui-theme` 自动校验。
- **双轨抽屉与零套娃红线**：只读轻预览用 `QuickPreviewSheet`（严禁接入 `useAppForm`），有界轻作业用 `TaskActionSheet`（固定 `size="detail"`，严禁抽屉内套娃抽屉）；尺寸与遮罩只来自 `size` 令牌，不传 `contentClassName` / `overlayClassName` 覆写。
- **视口验收基准**：管理端按桌面宽度验收；窄窗口保持导航可打开、页面不横向撑破，新建、导出、登记、调整等核心操作在任何宽度均保留，不做手机只读模式。客户选品页 `app/s/[token]` 按移动端设计，不在此列。

改动界面、布局或新增页面前，按场景先读对应设计系统与组件目录文档：

| 改动场景                                      | 权威文档                                                  |
| :-------------------------------------------- | :-------------------------------------------------------- |
| 字号、行高、排版令牌与主题门禁                | [排版与字号设计系统](../docs/typography-design-system.md) |
| 数据列表、筛选、表格工具栏与列设置            | [表格列表页设计系统](../docs/list-table-design-system.md) |
| 主数据编辑中心、单据详情与只读/内联表         | [详情页设计系统](../docs/detail-page-design-system.md)    |
| 工作台审批、编制配平、执行登记与驳回重办      | [任务页设计系统](../docs/task-page-design-system.md)      |
| 轻预览抽屉、有界轻作业抽屉与浮层选型          | [抽屉与浮层设计系统](../docs/sheet-design-system.md)      |
| 共享业务组件导出、分层边界与组合准则          | [业务组件目录](./components/business/README.md)           |
| 视觉与交互综合验收基线、Dialog 尺寸与门禁清单 | [视觉与交互验收基线](./design-qa.md)                      |

## 5. 用户可见文案

写界面字符串前先看本节。跨页复用的按钮、状态、结果反馈从 `lib/ui-text.ts` 引用；work item、租约、投影、事实、幂等键只出现在代码注释、字段名和设计文档里。

- 不用实现术语：租约、投影、幂等键、work_item、指纹、水位、乐观更新、正式（作前缀）。
- 不直接渲染枚举原值（`POSTED`、`SHIPPED`、`BLOCKED`、`PENDING` 等），新增枚举同步写中文映射；不展示内部 ID（`rsv_*`、`pla_*`、`sv_*`、`wi_*`），用「品名 + 数量 + 业务单号」等业务对象标识。
- 不为单个页面直接改 `components/business` 的默认文案，须加可选 prop 保留原默认值。
- 按钮说动作，状态说结果，错误说下一步；按钮文案与实际行为一致（如关掉自动跳转后不能再写「确认并下一项」）。
- URL 参数与界面控件一一对应：被 `queryFn` 消费却没有控件也无法清除的参数，要么补控件，要么从查询里摘掉。

## 6. 自动化 DOM id

- 所有真实可点击、可聚焦、可输入、可选择、可拖放或可键盘触发的生产 DOM 目标必须使用稳定且唯一的原生 `id`（含 `disabled` 控件）；`data-testid` 只能辅助，不能替代 `id`。
- 静态 ID 用小写 kebab-case（优先 `feature-surface-purpose`）；重复项必须包含稳定业务键，禁止数组 index、随机数、时间戳或 `React.useId`。不安全动态片段统一经 `@/lib/automation-id` 的 `toAutomationIdSegment(value)` 清洗。
- `id` 必须落在最终接收 click/focus/type 的 DOM 元素上（`render` / `asChild` 需确认透传）；修改输入 `id` 时同步更新 `htmlFor`、`aria-describedby`、说明和错误节点。
- 复合组件使用调用方提供的 `id` / `idPrefix` 派生子 ID（`-trigger`、`-clear`、`-option-<key>`、`-close`、`-remove`、分页与表格控件等），确保同页多实例、portal、对话框、抽屉与重复卡片不重复；纯 UI primitive 自行生成额外交互控件时必须提供派生 ID 的 API。

## 7. 权限显隐

- 缺少权限时不挂载对应入口或内容（按钮、菜单项、标签页、表格列、筛选字段及其标签和提示）；账号权限加载完成后按同一权限判断启用所需的查询。
- 列表在构造查询和已选标签前剔除无权使用的筛选，兼容含旧条件的链接；业务状态限制可禁用已授权操作；直接打开受保护页面时保留访问错误反馈。

## 8. 不写单元测试与前端检查

`erp-client` 没有单元测试。vitest、`node --test`、`tests/`、`*.test.ts` / `*.test.tsx` / `*.test.mts` 和只给测试用的夹具都已删除。不要恢复或新增单元测试，除非用户在当次任务里明确要求。根目录 `e2e/` 是流程测试，不在本目录，不要改动。

前端检查用 `npm run lint`、`npm run format:check`、`npx tsc --noEmit`。
