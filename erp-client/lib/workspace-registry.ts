import type { LucideIcon } from "lucide-react"
import {
    ActivityIcon,
    AlertTriangleIcon,
    BanknoteIcon,
    BookOpenIcon,
    BoxesIcon,
    Building2Icon,
    ClipboardListIcon,
    CreditCardIcon,
    DatabaseIcon,
    FileCheck2Icon,
    FileSignatureIcon,
    FileSpreadsheetIcon,
    FileStackIcon,
    FileTextIcon,
    FolderTreeIcon,
    GaugeIcon,
    HandshakeIcon,
    HistoryIcon,
    LayoutDashboardIcon,
    ListChecksIcon,
    MailIcon,
    PackageIcon,
    PackageSearchIcon,
    PiggyBankIcon,
    PlugIcon,
    ReceiptIcon,
    RotateCcwIcon,
    RulerIcon,
    ScaleIcon,
    ScrollTextIcon,
    SendIcon,
    ShieldCheckIcon,
    ShoppingBagIcon,
    ShoppingCartIcon,
    TagsIcon,
    TicketIcon,
    UploadIcon,
    UserCheckIcon,
    UserCogIcon,
    UsersIcon,
    WalletCardsIcon,
    WarehouseIcon,
    WorkflowIcon,
} from "lucide-react"

import { hasAnyPermission } from "@/lib/permissions"

/** 页面模式（文档用语；不在 UI 文案中展示代码）。 */
type WorkspaceMode =
    | "M1"
    | "M2"
    | "M3"
    | "M4"
    | "M5"
    | "M6"
    | "M7"
    | "M2+M4"
    | "M2+M5"
    | "M2+M6"
    | "M3+M5"
    | "M3+M4"
    | "M2+M3+M4"
    | "M2+M4+M5"
    | "nested"

export type WorkspaceId =
    | "W01"
    | "W03"
    | "W04"
    | "W05"
    | "W06"
    | "W08"
    | "W09"
    | "W10"
    | "W11"
    | "W12"
    | "W14"
    | "W15"
    | "W16"
    | "W18"
    | "W19"
    | "W20"
    | "W21"
    | "W24"
    | "W26"
    | "W27"
    | "W29"
    | "W30"

/** 侧栏角标键：由 Shell 映射到对应工作面的实时计数，无数据时隐藏。 */
export type WorkspaceNavBadgeKey =
    | "todo-count"
    | "approval-started-unread-count"
    | "copy-unread-count"
    | "background-job-active-count"
    | "selection-actionable-count"
    | "inquiry-feedback-count"
    | "procurement-inquiry-count"

type WorkspaceNavItem = Readonly<{
    id: WorkspaceId
    href: string
    label: string
    icon: LucideIcon
    badge?: WorkspaceNavBadgeKey
    /**
     * 进入该入口所需的模块权限（`resource:action`，OR）。
     * 用户有效权限能覆盖其中任一条时展示；空数组视为无门槛（仅登录态）。
     */
    requiredPermissions: readonly string[]
}>

/** 侧栏主轨一级业务域：5 个核心业务域置顶 + 2 个基础资料/治理域沉底。 */
export type WorkspaceNavDomain =
    | "work"
    | "sales"
    | "procurement"
    | "finance"
    | "analytics"
    | "master-data"
    | "governance"

export type WorkspaceNavGroup = Readonly<{
    label: string
    domain: WorkspaceNavDomain
    items: readonly WorkspaceNavItem[]
}>

export type WorkspaceRouteEntry = Readonly<{
    id: WorkspaceId
    name: string
    mode: WorkspaceMode
    /** Documented main route (may include path params). */
    mainRoute: string
    /** Concrete SPA path used for navigation (params resolved to defaults where needed). */
    navHref: string
    /** Whether this entry is a nested section of another workspace. */
    nestedUnder?: WorkspaceId
}>

/** 侧栏导航项定义：仅存 route 引用与导航特有字段，id/默认名称/默认 href 派生自 WORKSPACE_ROUTES。 */
type WorkspaceNavItemSpec = Readonly<{
    routeId: WorkspaceId
    icon: LucideIcon
    badge?: WorkspaceNavBadgeKey
    href?: string
    label?: string
    /**
     * 覆盖默认模块权限。默认见 `defaultNavPermissionsFor`。
     * 多资源工作面（如 W14）按具体 href 传入。
     */
    requiredPermissions?: readonly string[]
}>

type WorkspaceNavGroupSpec = Readonly<{
    label: string
    domain: WorkspaceNavDomain
    items: readonly WorkspaceNavItemSpec[]
}>

/**
 * 工作面默认入口权限（对齐各域 list/入口动作）。
 * 与预定义角色种子、handler `#[permission(...)]` 一致；前端仅做展示裁剪，鉴权以服务端为准。
 */
function defaultNavPermissionsFor(
    routeId: WorkspaceId,
    href: string,
): readonly string[] {
    switch (routeId) {
        case "W01":
            return []
        case "W03":
            return ["customer:list"]
        case "W04":
            return ["contract:list"]
        case "W05":
        case "W06":
            return ["sales_order:list"]
        case "W08":
            return ["purchase_order:list"]
        case "W09":
            // 仓储 lane 偏收货；采购 lane 偏交付/代发。任一入口动作即可显示对应菜单。
            if (href.includes("lane=warehouse")) {
                return ["purchase_receipt:list", "delivery:list"]
            }
            return [
                "delivery:list",
                "electronic_delivery:list",
                "service_fulfillment:list",
                "purchase_receipt:list",
            ]
        case "W10":
            return ["stock_balance:list"]
        case "W11":
            return ["receivable_account:list"]
        case "W12":
            return ["payable_account:list"]
        case "W14":
            return masterDataPermissionsForHref(href)
        case "W15":
            return ["customer:list"]
        case "W16":
            return ["cost_entry:list", "sales_order:list"]
        case "W18":
            return ["legacy_import_batch:list"]
        case "W19":
            return [
                "role:list",
                "audit_log:list",
                "permission:list",
                "admin:list",
            ]
        case "W20":
            return ["supplier_api_connection:list"]
        case "W21":
            return ["supplier_offering:list"]
        case "W24":
            return ["approval_process:read"]
        case "W26":
            return ["supplier_fulfillment_order:list"]
        case "W27":
            return ["supplier_settlement_statement:list"]
        case "W29":
            return [
                "integration_error_task:list",
                "reconciliation_difference:list",
            ]
        case "W30":
            return ["purchase_payment_request:list"]
        default:
            return []
    }
}

/** W14 按资源路径映射入口 list 权限。 */
function masterDataPermissionsForHref(href: string): readonly string[] {
    if (href.includes("/master-data/sellable-items")) {
        return ["sellable_sku:list"]
    }
    if (href.includes("/master-data/categories"))
        return ["product_category:list"]
    if (href.includes("/master-data/brands")) return ["product_brand:list"]
    if (href.includes("/master-data/unit-of-measures")) {
        return ["unit_of_measure:list"]
    }
    if (href.includes("/master-data/voucher-categories")) {
        return ["voucher_category_profile:list"]
    }
    if (href.includes("/master-data/companies")) return ["company:list"]
    if (href.includes("/master-data/suppliers")) return ["supplier:list"]
    if (href.includes("/master-data/warehouses")) return ["warehouse:list"]
    // 商品与 SKU
    return ["product:list", "sku:list"]
}

function buildWorkspaceNavGroups(
    groups: readonly WorkspaceNavGroupSpec[],
): readonly WorkspaceNavGroup[] {
    return groups.map((group) => ({
        label: group.label,
        domain: group.domain,
        items: group.items.map((spec) => {
            const route = getWorkspaceById(spec.routeId)
            const href = spec.href ?? route.navHref
            return {
                id: spec.routeId,
                href,
                label: spec.label ?? route.name,
                icon: spec.icon,
                requiredPermissions:
                    spec.requiredPermissions ??
                    defaultNavPermissionsFor(spec.routeId, href),
                ...(spec.badge ? { badge: spec.badge } : {}),
            }
        }),
    }))
}

/**
 * 按用户有效权限裁剪侧栏分组。
 * - 无模块权限：不展示入口（erp-ui-design §3.3）
 * - 分组内无可见项时整组隐藏
 * - 权限尚未加载时返回空（fail-closed，避免先闪后藏）
 */
export function filterNavGroupsByPermissions(
    groups: readonly WorkspaceNavGroup[],
    permissions: readonly string[] | undefined | null,
): WorkspaceNavGroup[] {
    if (!permissions) return []
    return groups
        .map((group) => ({
            label: group.label,
            domain: group.domain,
            items: group.items
                .filter((item) =>
                    item.href === "/system/access-audit"
                        ? hasAnyPermission(permissions, ["role:list"]) ||
                          (hasAnyPermission(permissions, ["data_scope:list"]) &&
                              hasAnyPermission(permissions, ["admin:list"]))
                        : hasAnyPermission(
                              permissions,
                              item.requiredPermissions,
                          ),
                )
                .map((item) =>
                    item.href === "/system/access-audit" &&
                    !hasAnyPermission(permissions, ["role:list"])
                        ? { ...item, href: "/system/organization/scopes" }
                        : item.href === "/system/accounts" &&
                            !hasAnyPermission(permissions, ["admin:list"])
                          ? { ...item, href: "/system/organization" }
                          : item,
                ),
        }))
        .filter((group) => group.items.length > 0)
}

/** Full workspace index (mall phase-2 IDs removed; re-add on redo). */
export const WORKSPACE_ROUTES: readonly WorkspaceRouteEntry[] = [
    {
        id: "W30",
        name: "采购付款申请",
        mode: "M2+M4+M5",
        mainRoute: "/procurement/payment-requests",
        navHref: "/procurement/payment-requests",
    },
    {
        id: "W01",
        name: "今日工作台",
        mode: "M1",
        mainRoute: "/workspace",
        navHref: "/workspace",
    },
    {
        id: "W03",
        name: "客户中心",
        mode: "M4",
        mainRoute: "/sales/customers",
        navHref: "/sales/customers",
    },
    {
        id: "W04",
        name: "合同",
        mode: "M2+M4",
        mainRoute: "/sales/contracts",
        navHref: "/sales/contracts",
    },
    {
        id: "W05",
        name: "销售单",
        mode: "M2+M4+M5",
        mainRoute: "/sales/orders",
        navHref: "/sales/orders",
    },
    {
        // 后端客户验收任务仍使用 destination_workspace_id="W06"，保留嵌套标识供路由校验，不暴露侧栏与静态 mock 单号。
        id: "W06",
        name: "客户验收",
        mode: "nested",
        mainRoute: "/sales/orders/:salesOrderId?section=acceptance",
        navHref: "/sales/orders",
        nestedUnder: "W05",
    },
    {
        id: "W08",
        name: "采购单",
        mode: "M2+M4+M5",
        mainRoute: "/procurement/orders",
        navHref: "/procurement/orders",
    },
    {
        id: "W09",
        name: "收货与发货 / 交付与代发",
        mode: "M1",
        mainRoute:
            "/workspace/tasks?family=fulfillment&type=FULFILLMENT_OPERATION",
        navHref:
            "/workspace/tasks?family=fulfillment&type=FULFILLMENT_OPERATION",
    },
    {
        id: "W10",
        name: "库存台账",
        mode: "M2+M6",
        mainRoute: "/inventory",
        navHref: "/inventory",
    },
    {
        id: "W11",
        name: "客户往来",
        mode: "M2+M5",
        mainRoute: "/finance/customer-accounts",
        navHref: "/finance/customer-accounts",
    },
    {
        id: "W12",
        name: "供应商往来",
        mode: "M2+M5",
        mainRoute: "/finance/supplier-accounts",
        navHref: "/finance/supplier-accounts",
    },
    {
        id: "W14",
        name: "公司商品池、商品、类目、供应商与仓库",
        mode: "M2+M4",
        mainRoute: "/master-data/sellable-items",
        navHref: "/master-data/sellable-items",
    },
    {
        id: "W15",
        name: "客户经营质量",
        mode: "M6",
        mainRoute: "/analytics/customer-quality",
        navHref: "/analytics/customer-quality",
    },
    {
        id: "W16",
        name: "实际经营盈亏",
        mode: "M6",
        mainRoute: "/analytics/profit-loss",
        navHref: "/analytics/profit-loss",
    },
    {
        id: "W18",
        name: "导入与期初",
        mode: "M7",
        mainRoute: "/governance/imports",
        navHref: "/governance/imports",
    },
    {
        id: "W19",
        name: "权限与审计",
        mode: "M2",
        mainRoute: "/system/access-audit",
        navHref: "/system/access-audit",
    },
    {
        id: "W20",
        name: "供应商平台连接与商品库",
        mode: "M2+M4",
        mainRoute: "/supplier-api/connections",
        navHref: "/supplier-api/connections",
    },
    {
        id: "W21",
        name: "供应商供货目录",
        mode: "M2+M4",
        mainRoute: "/procurement/supplier-offerings",
        navHref: "/procurement/supplier-offerings",
    },
    {
        id: "W24",
        name: "审批流程配置",
        mode: "M2+M4",
        mainRoute: "/system/approval-processes",
        navHref: "/system/approval-processes",
    },
    {
        id: "W26",
        name: "供应商订单",
        mode: "M2+M4",
        mainRoute: "/supplier-api/orders",
        navHref: "/supplier-api/orders",
    },
    {
        id: "W27",
        name: "供应商平台结算",
        mode: "M2+M4",
        mainRoute: "/supplier-api/settlements",
        navHref: "/supplier-api/settlements",
    },
    {
        id: "W29",
        name: "外部同步异常与对账",
        mode: "M7",
        mainRoute: "/governance/integration-errors",
        navHref: "/governance/integration-errors",
    },
] as const

/** Shell navigation groups covering every navigable W main route. */
export const WORKSPACE_NAV_GROUPS: readonly WorkspaceNavGroup[] =
    buildWorkspaceNavGroups([
        {
            label: "工作",
            domain: "work",
            items: [
                {
                    routeId: "W01",
                    label: "我的工作台",
                    icon: LayoutDashboardIcon,
                    requiredPermissions: [],
                },
            ],
        },
        {
            label: "待办与审批",
            domain: "work",
            items: [
                {
                    routeId: "W01",
                    href: "/workspace/tasks",
                    label: "待我处理",
                    icon: ListChecksIcon,
                    badge: "todo-count",
                    requiredPermissions: ["work_item:list"],
                },
                {
                    routeId: "W01",
                    href: "/workspace/approvals",
                    label: "我发起的审批",
                    icon: SendIcon,
                    badge: "approval-started-unread-count",
                    requiredPermissions: ["approval_instance:read"],
                },
                {
                    routeId: "W01",
                    href: "/workspace/history",
                    label: "处理记录",
                    icon: HistoryIcon,
                    requiredPermissions: ["work_item:list"],
                },
                {
                    routeId: "W01",
                    href: "/workspace/copies",
                    label: "抄送给我",
                    icon: MailIcon,
                    badge: "copy-unread-count",
                    requiredPermissions: [],
                },
            ],
        },
        {
            label: "销售",
            domain: "sales",
            items: [
                {
                    routeId: "W03",
                    icon: UsersIcon,
                },
                {
                    routeId: "W04",
                    icon: FileSignatureIcon,
                },
                {
                    routeId: "W04",
                    href: "/sales/contract-templates",
                    label: "合同模板与申请",
                    icon: FileCheck2Icon,
                    requiredPermissions: [
                        "contract_template:list",
                        "contract_template:manage",
                        "contract_application:list",
                    ],
                },
                {
                    routeId: "W05",
                    label: "销售单",
                    icon: ShoppingCartIcon,
                },
                {
                    routeId: "W05",
                    href: "/sales/returns",
                    label: "售后与异常",
                    icon: RotateCcwIcon,
                    requiredPermissions: [
                        "sales_return_case:list",
                        "purchase_return_order:list",
                    ],
                },
                {
                    routeId: "W05",
                    href: "/sales/inquiries",
                    label: "销售询价",
                    icon: FileSpreadsheetIcon,
                    badge: "inquiry-feedback-count",
                    requiredPermissions: ["sales_inquiry:list"],
                },
                {
                    routeId: "W05",
                    href: "/sales/selection",
                    label: "选品册",
                    icon: BookOpenIcon,
                    badge: "selection-actionable-count",
                    requiredPermissions: ["sales_selection_booklet:list"],
                },
            ],
        },
        {
            label: "采购与库存",
            domain: "procurement",
            items: [
                {
                    routeId: "W08",
                    icon: ClipboardListIcon,
                },
                {
                    routeId: "W08",
                    href: "/sales/returns?tab=purchase",
                    label: "采购退货",
                    icon: RotateCcwIcon,
                    requiredPermissions: ["purchase_return_order:list"],
                },
                {
                    routeId: "W08",
                    href: "/procurement/inquiries",
                    label: "采购询价",
                    icon: PackageSearchIcon,
                    badge: "procurement-inquiry-count",
                    requiredPermissions: ["procurement_inquiry:list"],
                },
                {
                    routeId: "W30",
                    icon: CreditCardIcon,
                },
                {
                    routeId: "W21",
                    label: "供应商供货目录",
                    icon: ShoppingBagIcon,
                },
                {
                    routeId: "W10",
                    icon: WarehouseIcon,
                },
            ],
        },
        {
            label: "财务",
            domain: "finance",
            items: [
                {
                    routeId: "W11",
                    icon: ReceiptIcon,
                },
                {
                    routeId: "W11",
                    href: "/finance/customer-accounts/invoice-requests",
                    label: "开票申请",
                    icon: FileTextIcon,
                    requiredPermissions: ["sales_invoice_request:list"],
                },
                {
                    routeId: "W12",
                    icon: BanknoteIcon,
                },
                {
                    routeId: "W12",
                    href: "/finance/supplier-deposits",
                    label: "供应商预存款",
                    icon: PiggyBankIcon,
                    requiredPermissions: ["supplier_deposit:list"],
                },
                {
                    routeId: "W12",
                    href: "/finance/responsibilities",
                    label: "财务责任配置",
                    icon: UserCheckIcon,
                    requiredPermissions: [
                        "finance_responsibility:list",
                        "finance_responsibility:manage",
                    ],
                },
            ],
        },
        {
            label: "经营分析",
            domain: "analytics",
            items: [
                {
                    routeId: "W15",
                    icon: GaugeIcon,
                },
                {
                    routeId: "W16",
                    icon: ScaleIcon,
                },
            ],
        },
        {
            label: "商品目录",
            domain: "master-data",
            items: [
                {
                    routeId: "W14",
                    href: "/master-data/sellable-items",
                    label: "公司商品池",
                    icon: BoxesIcon,
                },
                {
                    routeId: "W14",
                    href: "/master-data/products",
                    label: "商品列表",
                    icon: PackageIcon,
                },
                {
                    routeId: "W14",
                    href: "/master-data/categories",
                    label: "商品分类",
                    icon: FolderTreeIcon,
                },
                {
                    routeId: "W14",
                    href: "/master-data/brands",
                    label: "品牌",
                    icon: TagsIcon,
                },
                {
                    routeId: "W14",
                    href: "/master-data/unit-of-measures",
                    label: "计量单位",
                    icon: RulerIcon,
                },
                {
                    routeId: "W14",
                    href: "/master-data/voucher-categories",
                    label: "卡券类目",
                    icon: TicketIcon,
                },
            ],
        },
        {
            label: "主体与规则",
            domain: "master-data",
            items: [
                {
                    routeId: "W14",
                    label: "我方公司",
                    icon: Building2Icon,
                    href: "/master-data/companies",
                },
                {
                    routeId: "W14",
                    href: "/master-data/suppliers",
                    label: "供应商与资质",
                    icon: HandshakeIcon,
                },
                {
                    routeId: "W14",
                    href: "/master-data/warehouses",
                    label: "仓库",
                    icon: WarehouseIcon,
                },
                {
                    routeId: "W14",
                    href: "/master-data/procurement-responsibilities",
                    label: "采购责任规则",
                    icon: UserCogIcon,
                    requiredPermissions: [
                        "procurement_responsibility:list",
                        "procurement_responsibility:manage",
                    ],
                },
            ],
        },
        {
            label: "供应商平台",
            domain: "governance",
            items: [
                {
                    routeId: "W20",
                    href: "/supplier-api/connections",
                    label: "平台连接设置",
                    icon: PlugIcon,
                },
                {
                    routeId: "W26",
                    icon: FileTextIcon,
                },
                {
                    routeId: "W27",
                    icon: WalletCardsIcon,
                },
            ],
        },
        {
            label: "数据与任务",
            domain: "governance",
            items: [
                {
                    routeId: "W18",
                    icon: UploadIcon,
                },
                {
                    routeId: "W18",
                    href: "/governance/background-jobs",
                    label: "批量任务记录",
                    badge: "background-job-active-count",
                    icon: ActivityIcon,
                    requiredPermissions: ["background_job:list"],
                },
                {
                    routeId: "W29",
                    label: "同步异常与对账",
                    icon: AlertTriangleIcon,
                },
            ],
        },
        {
            label: "系统管理",
            domain: "governance",
            items: [
                {
                    routeId: "W19",
                    href: "/system/accounts",
                    label: "组织与人员",
                    icon: FileStackIcon,
                    requiredPermissions: ["admin:list", "org_unit:list"],
                },
                {
                    // 权限配置与审计查询的查询口径、时间语义与导出策略都不同，
                    // 拆成两个入口；两者同属 W19 工作面。
                    routeId: "W19",
                    label: "角色与权限",
                    icon: ShieldCheckIcon,
                    requiredPermissions: ["role:list", "data_scope:list"],
                },
                {
                    routeId: "W24",
                    icon: WorkflowIcon,
                },
                {
                    routeId: "W19",
                    href: "/system/audit",
                    label: "审计查询",
                    icon: ScrollTextIcon,
                    requiredPermissions: ["audit_log:list", "audit_event:list"],
                },
                {
                    routeId: "W19",
                    href: "/system/demo-master-data",
                    label: "示例业务数据",
                    icon: DatabaseIcon,
                    requiredPermissions: ["demo_master_data:read"],
                },
                {
                    routeId: "W19",
                    href: "/system/test-data",
                    label: "测试数据管理",
                    icon: FileStackIcon,
                    requiredPermissions: ["test_data:read"],
                },
            ],
        },
    ])

export function getWorkspaceById(id: WorkspaceId): WorkspaceRouteEntry {
    const found = WORKSPACE_ROUTES.find((route) => route.id === id)
    if (!found) throw new Error(`Unknown workspace ${id}`)
    return found
}
