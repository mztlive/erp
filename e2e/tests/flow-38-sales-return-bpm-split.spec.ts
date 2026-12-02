/**
 * 流程: [flow-38 / T16] 销售售后接入原采购负责人动态 BPM 审批与按原采购单自动拆单
 * 文档: docs/sales-return-bpm-procurement-split-plan.md §7.3 T16
 * 账号: admin / xiaoshou / lisiyong / caigou / caigoushenpi + 临时采购账号 caigou_b
 *
 * 覆盖核心闭环:
 * 1. BPM 流程配置器配置 `sales_return_case`：「单据原采购负责人（AUTO_SKIP）」→「申请人的部门负责人」，
 *    验证全节点 AUTO_SKIP 防空流拦截，并发布新版本；
 * 2. 建立含 2 条商品行的实物销售单，分别由采购 A（caigou）与采购 B（caigou_b）生成 PO-A / PO-B
 *    并执行供应商直发与客户全量验收；
 * 3. 销售在销售单售后弹窗一次勾选 2 条不同采购单商品，实时预览 2 张拆单卡片，
 *    分别独立微调红字金额并填写调额说明，通过 POST /admin/sales-return-cases/batch 原子提交；
 * 4. 动态审批独立流转：采购 A 驳回分单 A（仅分单 A 进入 rejected，分单 B 保持 in_approval），
 *    采购 B 查阅分单 B 详情与同批关联后审批通过，销售部门负责人（lisiyong）队列无分单 A 且终审通过分单 B
 *    进入 pending_procurement 并为采购 B 派发 PURCHASE_DIRECT_RETURN 执行待办。
 */
import { randomUUID } from "node:crypto"
import { fileURLToPath } from "node:url"
import { basename } from "node:path"

import { toAutomationIdSegment } from "../../erp-client/lib/automation-id"
import { expect, test, type Browser, type Page } from "../helpers/test"
import { DEV_PASSWORD } from "../helpers/accounts"
import { API_BASE, apiGet, apiToken } from "../helpers/api"
import {
    analyticsCommand,
    analyticsDate,
    uploadAnalyticsEvidence,
} from "../helpers/financial-analytics"
import {
    fillFirstDeliveryParcel,
    openFulfillmentTaskForSource,
} from "../helpers/fulfillment"
import { openLoggedInWorkspace } from "../helpers/login"
import { ensureDefaultProcurementOwner } from "../helpers/procurement"
import { confirmSupplyAllocation, expandSourcingEditor } from "../helpers/sourcing"
import {
    UI_TIMEOUT,
    approveCurrentDocument,
    chooseOption,
    expectToast,
    openFulfillmentWorkspaceForm,
    openWorkspaceTask,
    selectWorkspaceFamily,
} from "../helpers/ui"
import { workPage } from "../helpers/workspace-page"

test.describe.configure({ mode: "default" })

const FLOW_TIMEOUT = 15 * 60 * 1000
const VISIBLE = { timeout: UI_TIMEOUT }
const SKU_A_NO = "TEA-SF-LJ-250"
const SKU_B_NO = "TEA-SF-PE-500"
const DIRECT_OPTION = /杭州狮峰茶叶有限公司.* · 代发直发/
const ACCEPTANCE_EVIDENCE_PATH = fileURLToPath(
    new URL("../fixtures/sample-contract.pdf", import.meta.url),
)

type ApiEnvelope<T> = {
    success?: boolean
    errorMessage?: string
    data?: T
}

type AdminAccount = {
    id: string
    account: string
    name: string
    role_ids: string[]
}

type OrgUnitRow = {
    id: string
    name: string
    kind: string
    enabled: boolean
    leader?: { user_id: string } | null
}

type OrgState = {
    version: number
    units: OrgUnitRow[]
    memberships: Array<{ user_id: string; org_unit_id: string; valid_from: number; valid_to?: number | null }>
}

type PersonScopeView = {
    policy_version: number
    items: Array<{ resource: string; action: string }>
    businesses: Array<{
        resource: string
        dimensions: string[]
        default_self: boolean
        configurable_actions: string[]
    }>
}

type ResponsibilityRule = {
    id: string
    rule_type: string
    sku_id?: string | null
    owner_user_ids: string[]
    strategy: string
    status: string
    version: number
}

type DefinitionNode = {
    node_name: string
    display_order: number
    assignee_source: string
    assignee_user_id: string | null
    additional_assignee_user_ids?: string[]
    missing_assignee_policy?: string | null
    fallback_assignee_user_id?: string | null
}

type Definition = {
    definition_id: string
    name: string
    status: string
    definition_lock_version: number
    nodes: DefinitionNode[]
    copy_rules?: unknown[]
}

type SalesReturnCaseViewDto = {
    id: string
    return_no: string
    status: string
    source_purchase_order_id?: string | null
    source_purchase_order_no?: string | null
    source_procurement_owner_user_id?: string | null
    source_procurement_owner_name?: string | null
    application_batch_id?: string | null
    credit_amount?: string | null
    amount_adjustment_reason?: string | null
    sibling_cases: Array<{
        id: string
        return_no: string
        status: string
        source_purchase_order_id?: string | null
    }>
}

type BatchCreateViewDto = {
    application_batch_id?: string | null
    cases: SalesReturnCaseViewDto[]
}

async function apiCommand<T>(
    method: "POST" | "PUT",
    path: string,
    token: string,
    body: unknown,
): Promise<T> {
    const response = await fetch(`${API_BASE}${path}`, {
        method,
        headers: {
            Authorization: `Bearer ${token}`,
            "Content-Type": "application/json",
        },
        body: JSON.stringify(body),
        signal: AbortSignal.timeout(UI_TIMEOUT),
    })
    const text = await response.text()
    const parsed = text ? (JSON.parse(text) as ApiEnvelope<T>) : null
    if (!response.ok || parsed?.success === false) {
        throw new Error(
            `API ${method} ${path} 失败（HTTP ${response.status}）: ${parsed?.errorMessage ?? text}`,
        )
    }
    return parsed?.data as T
}

async function uiWrite<T>(
    page: Page,
    method: "POST" | "PUT",
    pathname: string,
    trigger: () => Promise<void>,
): Promise<T> {
    const [response] = await Promise.all([
        page.waitForResponse(
            (candidate) =>
                candidate.request().method() === method &&
                new URL(candidate.url()).pathname === pathname,
            { timeout: 60_000 },
        ),
        trigger(),
    ])
    const text = await response.text()
    const parsed = text ? (JSON.parse(text) as ApiEnvelope<T>) : null
    expect(
        response.ok() && parsed?.success !== false,
        `${method} ${pathname} 失败（HTTP ${response.status()}）: ${parsed?.errorMessage ?? text}`,
    ).toBe(true)
    return parsed?.data as T
}

async function orgChange(
    token: string,
    change: Record<string, unknown>,
    reason: string,
    retries = 3,
): Promise<void> {
    for (let attempt = 0; ; attempt += 1) {
        const state = await apiGet<OrgState>(token, "/admin/org-units")
        try {
            await apiCommand("POST", "/admin/org-units/change", token, {
                expected_version: state.version,
                idempotency_key: `f38-org-${randomUUID()}`,
                reason,
                change,
            })
            return
        } catch (error) {
            const msg = error instanceof Error ? error.message : String(error)
            if (attempt < retries && (msg.includes("关系刚生效") || msg.includes("组织范围已变化"))) {
                await new Promise((resolve) => setTimeout(resolve, 1100))
                continue
            }
            throw error
        }
    }
}

async function syncProcurementPersonScopes(
    adminToken: string,
    userId: string,
): Promise<void> {
    let view = await apiGet<PersonScopeView>(adminToken, `/admin/person-data-scopes/${encodeURIComponent(userId)}`)
    for (const business of view.businesses) {
        const actions = business.configurable_actions.filter(
            (action) => !view.items.some((scope) => scope.resource === business.resource && scope.action === action),
        )
        if (!actions.length) continue
        const internal = business.dimensions.length === 1 && business.dimensions[0] === "internal_org"
        const company = business.resource === "sales_order" || !internal
        if (!company && business.default_self) continue
        const term = {
            scope_type: company ? "company" : "self_owned",
            target_dimension: business.dimensions[0],
            target_mode: null,
            include_descendants: null,
            scope_targets: [],
        }
        await apiCommand("PUT", `/admin/person-data-scopes/${encodeURIComponent(userId)}`, adminToken, {
            resource: business.resource,
            actions,
            grants: [{ actions, terms: [term] }],
            expected_policy_version: view.policy_version,
        })
        view = await apiGet<PersonScopeView>(adminToken, `/admin/person-data-scopes/${encodeURIComponent(userId)}`)
    }
}

function nodePayload(node: DefinitionNode) {
    return {
        node_name: node.node_name,
        display_order: node.display_order,
        assignee_source: node.assignee_source,
        assignee_user_id: node.assignee_user_id,
        additional_assignee_user_ids: node.additional_assignee_user_ids ?? [],
        missing_assignee_policy: node.missing_assignee_policy ?? null,
        fallback_assignee_user_id: node.fallback_assignee_user_id ?? null,
    }
}

async function sourceApproveAndShipDirect(
    browser: Browser,
    buyerIdentity: string | { account: string; password: string },
    salesOrderId: string,
    salesOrderNo: string,
    trackingNo: string,
): Promise<{ purchaseOrderId: string; purchaseNo: string }> {
    const proc = await openLoggedInWorkspace(browser, buyerIdentity)
    await openWorkspaceTask(proc.page, "采购供给分配", salesOrderNo, "procurement")
    await expect(workPage(proc.page).getByRole("heading", { name: "供给分配" })).toBeVisible(VISIBLE)
    await expandSourcingEditor(proc.page)
    const sourcingOption = workPage(proc.page)
        .locator('[id^="procurement-orders-create-row-"][id$="-sourcing-option"]')
        .first()
    await expect(sourcingOption).toBeVisible(VISIBLE)
    await chooseOption(proc.page, sourcingOption, DIRECT_OPTION, "代发直发")
    await workPage(proc.page).locator("#sourcing-product-adjust-done").click()
    await workPage(proc.page).locator("#procurement-orders-create-preview").click()
    await expect(
        workPage(proc.page).getByRole("dialog", { name: "预览供给分配", exact: true }),
    ).toBeVisible(VISIBLE)
    const allocation = await confirmSupplyAllocation(proc.page)
    expect(allocation.orders).toHaveLength(1)
    const po = allocation.orders[0]!

    const approver = await openLoggedInWorkspace(browser, "caigoushenpi")
    await openWorkspaceTask(approver.page, "采购单审批", po.purchase_no, "approval")
    await approveCurrentDocument(approver.page)

    const buyerToken = await apiToken(buyerIdentity)
    await expect
        .poll(
            async () =>
                (await apiGet<{ status: string }>(buyerToken, `/admin/purchase-orders/${po.purchase_order_id}`))
                    .status,
            VISIBLE,
        )
        .toBe("EFFECTIVE")

    const buyerShip = await openLoggedInWorkspace(browser, buyerIdentity)
    await openFulfillmentTaskForSource(buyerShip.page, {
        salesOrderId,
        purchaseOrderId: po.purchase_order_id,
        operation: "SUPPLIER_DIRECT",
    })
    const dialog = await openFulfillmentWorkspaceForm(buyerShip.page)
    await fillFirstDeliveryParcel(buyerShip.page, trackingNo, "顺丰速运")
    const shipped = buyerShip.page.waitForResponse(
        (response) =>
            response.request().method() === "POST" &&
            /^\/admin\/deliveries\/[^/]+\/post$/.test(new URL(response.url()).pathname),
        { timeout: 60_000 },
    )
    await dialog.locator("#fulfillment-operations-work-surface-confirm").click()
    const shipResp = await shipped
    expect(shipResp.ok(), await shipResp.text()).toBe(true)
    await expect(dialog).toBeHidden(VISIBLE)

    return { purchaseOrderId: po.purchase_order_id, purchaseNo: po.purchase_no }
}

function minusDecimal(value: string, delta: string): string {
    const toCents = (raw: string) => {
        const [whole = "0", frac = ""] = raw.trim().split(".")
        return BigInt(whole) * 100n + BigInt((frac + "00").slice(0, 2))
    }
    const diff = toCents(value) - toCents(delta)
    const sign = diff < 0n ? "-" : ""
    const abs = diff < 0n ? -diff : diff
    return `${sign}${abs / 100n}.${(abs % 100n).toString().padStart(2, "0")}`
}

test("[flow-38 / T16] 售后接入原采购负责人动态审批与按原采购单自动拆单", async ({
    browser,
}) => {
    test.setTimeout(FLOW_TIMEOUT)
    const stamp = Date.now().toString(36).toUpperCase()

    const admin = await openLoggedInWorkspace(browser, "admin")
    const adminToken = await apiToken("admin")
    const [initialAdmins, initialRules] = await Promise.all([
        apiGet<AdminAccount[]>(adminToken, "/admin/admins"),
        apiGet<{ items: ResponsibilityRule[] }>(adminToken, "/admin/procurement-responsibility-rules", {
            page_size: 200,
        }),
    ])
    const caigouAcc = initialAdmins.find((row) => row.account === "caigou")
    expect(caigouAcc, "应存在 caigou 账号").toBeTruthy()
    const defaultRule = initialRules.items.find(
        (row) => row.rule_type === "DEFAULT_DISPATCHER" && row.status === "active",
    )
    if (defaultRule && !defaultRule.owner_user_ids.includes(caigouAcc!.id)) {
        await apiCommand(
            "PUT",
            `/admin/procurement-responsibility-rules/${encodeURIComponent(defaultRule.id)}`,
            adminToken,
            {
                rule_type: "DEFAULT_DISPATCHER",
                owner_user_ids: [caigouAcc!.id],
                strategy: defaultRule.strategy || "ROUND_ROBIN",
                status: "active",
                version: defaultRule.version,
            },
        )
    }
    await ensureDefaultProcurementOwner(admin.page)
    const salesToken = await apiToken("xiaoshou")
    const procAToken = await apiToken("caigou")

    const [admins, orgState, companies, skus, existingRules, versions] = await Promise.all([
        apiGet<AdminAccount[]>(adminToken, "/admin/admins"),
        apiGet<OrgState>(adminToken, "/admin/org-units"),
        apiGet<{ items: Array<{ id: string; party_no: string; legal_name: string }> }>(
            adminToken,
            "/admin/companies",
            { status: "active", page_size: 100 },
        ),
        apiGet<{
            items: Array<{
                sku_id: string
                sku_revision_id: string
                sku_no: string
                name: string
                base_unit_code: string
                base_unit_name?: string
                sales_visible_price_gross?: string
                bulk_price_gross?: string
            }>
        }>(salesToken, "/admin/sellable-skus", { page_size: 100 }),
        apiGet<{ items: ResponsibilityRule[] }>(adminToken, "/admin/procurement-responsibility-rules", {
            page_size: 200,
        }),
        apiGet<Definition[]>(adminToken, "/admin/approval-processes/sales_return_case/versions"),
    ])

    const salesAccount = admins.find((row) => row.account === "xiaoshou")
    const salesLeader = admins.find((row) => row.account === "lisiyong")
    const procAccountA = admins.find((row) => row.account === "caigou")
    const activeDeptIdOf = (userId: string) =>
        orgState.memberships.find((row) => row.user_id === userId && row.valid_to == null)?.org_unit_id
    const salesDept = orgState.units.find(
        (row) => row.enabled && row.id === activeDeptIdOf(salesAccount?.id ?? ""),
    ) ?? orgState.units.find((row) => row.enabled && row.name === "销售部")
    const procurementDept = orgState.units.find(
        (row) => row.enabled && row.id === activeDeptIdOf(procAccountA?.id ?? ""),
    ) ?? orgState.units.find((row) => row.enabled && row.name === "采购部")
    const company =
        companies.items.find((row) => row.party_no === "FSY" || row.legal_name === "北京福尚云科技有限公司") ??
        companies.items[0]
    const skuA = skus.items.find((row) => row.sku_no === SKU_A_NO)
    const skuB = skus.items.find((row) => row.sku_no === SKU_B_NO)
    const originalPublishedSummary = versions.find((row) => row.status === "PUBLISHED")
    const originalPublished = originalPublishedSummary
        ? await apiGet<Definition>(
              adminToken,
              `/admin/approval-process-definitions/${encodeURIComponent(originalPublishedSummary.definition_id)}`,
          )
        : undefined

    expect(salesAccount, "应存在 xiaoshou 账号").toBeTruthy()
    expect(salesLeader, "应存在 lisiyong 账号").toBeTruthy()
    expect(salesDept, "应存在销售部").toBeTruthy()
    expect(procurementDept, "应存在采购部").toBeTruthy()
    expect(company, "应存在可用我方公司主体").toBeTruthy()
    expect(skuA, `应存在可售 SKU ${SKU_A_NO}`).toBeTruthy()
    expect(skuB, `应存在可售 SKU ${SKU_B_NO}`).toBeTruthy()

    const originalSalesDeptLeader = salesDept!.leader?.user_id ?? null
    const previousRuleForSkuB = existingRules.items.find(
        (rule) => rule.status === "active" && rule.rule_type === "SKU" && rule.sku_id === skuB!.sku_id,
    )

    // 创建第二个采购账号 caigou_b，加入采购部并配置人员范围与 SKU_B 责任规则
    const buyerBAccount = `caigou_b_${stamp.toLowerCase()}`
    const buyerBName = `采购乙${stamp.slice(-4)}`
    await apiCommand("POST", "/admin/admins", adminToken, {
        account: buyerBAccount,
        password: DEV_PASSWORD,
        name: buyerBName,
        role_ids: ["role-procurement"],
    })
    const buyerB = (await apiGet<AdminAccount[]>(adminToken, "/admin/admins")).find(
        (row) => row.account === buyerBAccount,
    )
    expect(buyerB, "应成功创建临时采购账号").toBeTruthy()

    await orgChange(
        adminToken,
        { operation: "transfer_member", user_id: buyerB!.id, org_unit_id: procurementDept!.id },
        "T16 将临时采购账号加入采购部",
    )
    await syncProcurementPersonScopes(adminToken, buyerB!.id)

    if (originalSalesDeptLeader !== salesLeader!.id) {
        await orgChange(
            adminToken,
            { operation: "set_leader", org_unit_id: salesDept!.id, user_id: salesLeader!.id },
            "T16 绑定销售部负责人以验证 APPLICANT_DEPARTMENT_LEADER",
        )
    }

    let createdRule: ResponsibilityRule | null = null
    if (previousRuleForSkuB) {
        await apiCommand(
            "PUT",
            `/admin/procurement-responsibility-rules/${encodeURIComponent(previousRuleForSkuB.id)}`,
            adminToken,
            {
                rule_type: "SKU",
                sku_id: skuB!.sku_id,
                owner_user_ids: [buyerB!.id],
                strategy: "ROUND_ROBIN",
                status: "active",
                version: previousRuleForSkuB.version,
            },
        )
    } else {
        createdRule = await apiCommand<ResponsibilityRule>(
            "POST",
            "/admin/procurement-responsibility-rules",
            adminToken,
            {
                rule_type: "SKU",
                sku_id: skuB!.sku_id,
                owner_user_ids: [buyerB!.id],
                strategy: "ROUND_ROBIN",
                status: "active",
            },
        )
    }

    const buyerBCred = { account: buyerBAccount, password: DEV_PASSWORD }
    const buyerBToken = await apiToken(buyerBCred)
    let testFailed = false

    try {
        await test.step("1. BPM 流程配置器配置「原采购负责人(AUTO_SKIP) → 销售部门负责人」并验证全节点自动跳过拦截", async () => {
            await admin.page.goto("/system/approval-processes/sales_return_case")
            await workPage(admin.page).locator("#governance-approval-processes-detail-create-draft").click()
            const dialog = workPage(admin.page).getByRole("dialog", { name: "新建审批草稿" })
            await expect(dialog).toBeVisible(VISIBLE)
            await dialog
                .locator("#governance-approval-processes-detail-create-draft-dialog-name")
                .fill(`E2E 售后原采购审批 ${stamp}`)
            await dialog
                .locator("#governance-approval-processes-detail-create-draft-dialog-draft-source-empty")
                .click()
            const draft = await uiWrite<Definition>(
                admin.page,
                "POST",
                "/admin/approval-process-definitions/drafts",
                () =>
                    dialog
                        .locator("#governance-approval-processes-detail-create-draft-dialog-submit")
                        .click(),
            )
            expect(draft.status).toBe("DRAFT")

            // 添加第 1 节点：单据原采购负责人（默认 AUTO_SKIP）
            await workPage(admin.page).locator("#governance-approval-processes-detail-editor-empty-add").click()
            const nameInput = () =>
                workPage(admin.page)
                    .locator('[id^="governance-approval-processes-detail-editor-nodes-node-"][id$="-name"]')
                    .first()
            const sourceCombobox = () =>
                workPage(admin.page)
                    .locator('[id^="governance-approval-processes-detail-editor-nodes-node-"][id$="-source"]')
                    .first()

            await nameInput().fill("原采购负责人确认")
            await chooseOption(admin.page, sourceCombobox(), /单据原采购负责人/)
            await expect(
                workPage(admin.page).locator('[id$="-missing-policy-auto-skip"]').first(),
            ).toHaveAttribute("data-checked", "")

            // 全节点 AUTO_SKIP 防空流校验：前端提示且保存按钮禁用
            await expect(
                workPage(admin.page).getByText(
                    "不能将全部审批节点都设为自动跳过，请至少保留一个有效人工审批节点。",
                    { exact: true },
                ),
            ).toBeVisible(VISIBLE)
            await expect(
                workPage(admin.page).locator("#governance-approval-processes-detail-editor-save"),
            ).toBeDisabled(VISIBLE)

            // 添加第 2 节点：申请人的部门负责人
            await workPage(admin.page)
                .locator("#governance-approval-processes-detail-editor-flow-add-node")
                .click()
            await nameInput().fill("销售部门负责人终审")
            await chooseOption(admin.page, sourceCombobox(), /申请人的部门负责人/)

            const saveBtn = workPage(admin.page).locator("#governance-approval-processes-detail-editor-save")
            await expect(saveBtn).toBeEnabled(VISIBLE)
            const saved = await uiWrite<Definition>(
                admin.page,
                "PUT",
                `/admin/approval-process-definitions/${draft.definition_id}/nodes`,
                () => saveBtn.click(),
            )
            expect(saved.nodes).toHaveLength(2)
            await expectToast(admin.page, "草稿已保存")

            const publishBtn = workPage(admin.page).locator("#governance-approval-processes-detail-publish")
            await expect(publishBtn).toBeEnabled(VISIBLE)
            await publishBtn.click()
            const publishDialog = workPage(admin.page).getByRole("dialog", { name: "发布审批流程" })
            await expect(publishDialog).toBeVisible(VISIBLE)
            const published = await uiWrite<Definition>(
                admin.page,
                "POST",
                `/admin/approval-process-definitions/${draft.definition_id}/publish`,
                () =>
                    publishDialog
                        .locator("#governance-approval-processes-detail-publish-dialog-confirm")
                        .click(),
            )
            expect(published.status).toBe("PUBLISHED")
            expect(published.nodes.map((n) => n.assignee_source)).toEqual([
                "DOCUMENT_PROCUREMENT_OWNER",
                "APPLICANT_DEPARTMENT_LEADER",
            ])
            expect(published.nodes[0]?.missing_assignee_policy).toBe("AUTO_SKIP")
        })

        // 2. 创建 2 行销售单 → caigou 建 PO-A 并直发、buyerB 建 PO-B 并直发 → xiaoshou 全量客户验收
        let salesOrderId = ""
        let salesOrderNo = ""
        let poA = { purchaseOrderId: "", purchaseNo: "" }
        let poB = { purchaseOrderId: "", purchaseNo: "" }

        await test.step("2. 建立双商品行销售单，分别由两采购生成直发 PO 并完成客户全量验收", async () => {
            const customer = await analyticsCommand<{ customer_id: string }>(
                salesToken,
                "/admin/customer-profiles",
                {
                    idempotency_key: `f38-cust-${stamp}`,
                    legal_name: `E2E拆单客户-${stamp}`,
                    unified_credit_code: null,
                    default_payment_term_id: "POSTPAY_NET15",
                    effective_from: analyticsDate(),
                    change_reason: "T16 多采购单拆单E2E",
                },
            )
            const evidenceId = await uploadAnalyticsEvidence(salesToken)
            const supplyPriceA = skuA!.bulk_price_gross ?? skuA!.sales_visible_price_gross ?? "650.00"
            const supplyPriceB = skuB!.bulk_price_gross ?? skuB!.sales_visible_price_gross ?? "320.00"
            const dueAt = Math.floor(Date.now() / 1000) + 21 * 86400

            const createdOrder = await analyticsCommand<{ id: string; order_no: string }>(
                salesToken,
                "/admin/sales-orders",
                {
                    order_no: `XS-F38-${stamp}`,
                    business_type: "GOODS_SERVICE",
                    contract_id: null,
                    customer_id: customer.customer_id,
                    idempotency_key: `f38-so-${stamp}`,
                    intent: "SUBMIT",
                    evidence_file_asset_ids: [evidenceId],
                    draft: {
                        editor_user_id: salesAccount!.id,
                        requested_contract_revision_id: null,
                        no_contract_terms: {
                            settlement_party_id: company!.id,
                            payment_term_code: "POSTPAY_NET15",
                            payment_term_name: "货到 15 天",
                            invoice_type: "增值税专用发票",
                            tax_point: "0.13",
                        },
                        lines: [
                            {
                                line_no: 1,
                                line_type: "GOODS_SERVICE",
                                sales_tax_rate: "0.13",
                                item_name_snapshot: skuA!.name,
                                spec_snapshot: "250g",
                                unit_snapshot: skuA!.base_unit_name || "盒",
                                goods: {
                                    sku_id: skuA!.sku_id,
                                    sku_revision_id: skuA!.sku_revision_id,
                                    welfare_scenario: "ANNUAL_GIFT_BAG",
                                    fulfillment_due_at: dueAt,
                                    quantity: "2",
                                    base_unit_code: skuA!.base_unit_code,
                                    unit_price_gross: "1288.00",
                                    procurement_supply_price_gross: supplyPriceA,
                                    procurement_price_basis: "BULK",
                                    pricing_mode: "MANUAL",
                                    delivery_allocations: [
                                        {
                                            recipient: "王收货A",
                                            phone: "13800138038",
                                            region_code: "110105",
                                            address: "朝阳区拆单测试路 1 号",
                                            quantity: "2",
                                        },
                                    ],
                                },
                            },
                            {
                                line_no: 2,
                                line_type: "GOODS_SERVICE",
                                sales_tax_rate: "0.13",
                                item_name_snapshot: skuB!.name,
                                spec_snapshot: "500g",
                                unit_snapshot: skuB!.base_unit_name || "盒",
                                goods: {
                                    sku_id: skuB!.sku_id,
                                    sku_revision_id: skuB!.sku_revision_id,
                                    welfare_scenario: "ANNUAL_GIFT_BAG",
                                    fulfillment_due_at: dueAt,
                                    quantity: "2",
                                    base_unit_code: skuB!.base_unit_code,
                                    unit_price_gross: "568.00",
                                    procurement_supply_price_gross: supplyPriceB,
                                    procurement_price_basis: "BULK",
                                    pricing_mode: "MANUAL",
                                    delivery_allocations: [
                                        {
                                            recipient: "王收货B",
                                            phone: "13800138039",
                                            region_code: "110105",
                                            address: "朝阳区拆单测试路 2 号",
                                            quantity: "2",
                                        },
                                    ],
                                },
                            },
                        ],
                    },
                },
            )
            salesOrderId = createdOrder.id
            salesOrderNo = createdOrder.order_no

            const procA = await openLoggedInWorkspace(browser, "caigou")
            await openWorkspaceTask(procA.page, "销售单审批", salesOrderNo, "approval")
            await approveCurrentDocument(procA.page)
            await expect
                .poll(
                    async () =>
                        (await apiGet<{ commercial_status: string }>(salesToken, `/admin/sales-orders/${salesOrderId}`))
                            .commercial_status,
                    VISIBLE,
                )
                .toBe("EFFECTIVE")

            poA = await sourceApproveAndShipDirect(
                browser,
                "caigou",
                salesOrderId,
                salesOrderNo,
                `SF38A${stamp.slice(-6)}`,
            )
            poB = await sourceApproveAndShipDirect(
                browser,
                buyerBCred,
                salesOrderId,
                salesOrderNo,
                `SF38B${stamp.slice(-6)}`,
            )

            // 客户全量验收
            const sales = await openLoggedInWorkspace(browser, "xiaoshou")
            await openWorkspaceTask(sales.page, "客户验收登记", salesOrderNo, "fulfillment")
            const taskRegion = workPage(sales.page).getByRole("region", { name: "当前工作台任务" })
            const fileInput = taskRegion.locator('input[type="file"]').first()
            await expect(fileInput).toBeEnabled(VISIBLE)
            await fileInput.setInputFiles(ACCEPTANCE_EVIDENCE_PATH)
            await expect(
                taskRegion
                    .locator('[data-slot="attachment-title"]')
                    .filter({ hasText: basename(ACCEPTANCE_EVIDENCE_PATH) })
                    .first(),
            ).toBeVisible(VISIBLE)
            const reviewBtn = taskRegion.locator('button[id$="-review-submit"]').first()
            await expect(reviewBtn).toBeEnabled(VISIBLE)
            await reviewBtn.click({ position: { x: 24, y: 14 } })
            const confirmBtn = taskRegion.locator('button[id$="-confirm"]').first()
            await expect(confirmBtn).toBeEnabled(VISIBLE)
            const posted = sales.page.waitForResponse(
                (response) =>
                    response.request().method() === "POST" &&
                    new URL(response.url()).pathname === "/admin/customer-acceptances/commit",
                { timeout: 60_000 },
            )
            await confirmBtn.click({ position: { x: 24, y: 14 } })
            const acceptResp = await posted
            expect(acceptResp.ok(), await acceptResp.text()).toBe(true)
        })

        // 3. 销售勾选双采购单明细，预览 2 张拆单卡片并分别独立调额后提交
        let caseA!: SalesReturnCaseViewDto
        let caseB!: SalesReturnCaseViewDto
        let expectedCreditA = ""
        let expectedCreditB = ""

        await test.step("3. 售后弹窗按原采购单自动拆出 2 张卡片，独立调额并批量送审", async () => {
            const sales = await openLoggedInWorkspace(browser, "xiaoshou")
            await sales.page.goto(`/sales/orders/${salesOrderId}?section=returns`)
            const openBtn = workPage(sales.page).locator("#sales-return-cases-open-create")
            await expect(openBtn).toBeVisible(VISIBLE)
            await openBtn.click()

            const dialog = workPage(sales.page).getByRole("dialog", {
                name: "登记履约异常 / 售后处理单",
                exact: true,
            })
            await expect(dialog).toBeVisible(VISIBLE)
            await expect(dialog.locator("#sales-return-create-quantity")).not.toHaveValue("", VISIBLE)

            // 全选 2 条已验收履约明细
            const toggles = dialog.locator('input[id^="sales-return-create-line-toggle-"]')
            await expect(toggles).toHaveCount(2, VISIBLE)
            for (let idx = 0; idx < 2; idx += 1) {
                const toggle = toggles.nth(idx)
                if (!(await toggle.isChecked())) {
                    await toggle.check()
                }
            }

            const routeInput = dialog.locator("#sales-return-create-route")
            if ((await routeInput.inputValue()).trim() !== "客户直退供应商") {
                await chooseOption(sales.page, routeInput, "客户直退供应商")
            }

            const splitPreview = dialog.locator("#sales-return-create-split-preview")
            await expect(splitPreview).toBeVisible(VISIBLE)
            await expect(splitPreview.getByText("将自动拆分为 2 张售后审批单", { exact: true })).toBeVisible(VISIBLE)

            const cards = splitPreview.locator(
                '[id^="sales-return-create-group-"]:not([id*="credit"]):not([id*="amount-reason"]):not([id*="owner-warning"])',
            )
            await expect(cards).toHaveCount(2, VISIBLE)

            const orderedPos = [poA, poB].sort((left, right) =>
                left.purchaseNo < right.purchaseNo ? -1 : left.purchaseNo > right.purchaseNo ? 1 : 0,
            )
            const creditsByPo = new Map<string, { adjusted: string; reason: string }>()
            const deltas = ["50.00", "30.00"]
            const reasons = ["与客户协商分单1折让50元", "与客户协商分单2折让30元"]

            for (let idx = 0; idx < 2; idx += 1) {
                const card = cards.nth(idx)
                const po = orderedPos[idx]!
                await expect(card).toContainText(po.purchaseNo)
                const creditInput = card.locator('input[id^="sales-return-create-group-credit-"]')
                const defaultCredit = await creditInput.inputValue()
                const adjusted = minusDecimal(defaultCredit, deltas[idx]!)
                await creditInput.fill(adjusted)
                await card
                    .locator('textarea[id^="sales-return-create-group-amount-reason-"]')
                    .fill(reasons[idx]!)
                creditsByPo.set(po.purchaseOrderId, { adjusted, reason: reasons[idx]! })
            }

            expectedCreditA = creditsByPo.get(poA.purchaseOrderId)!.adjusted
            expectedCreditB = creditsByPo.get(poB.purchaseOrderId)!.adjusted

            await dialog.locator("#sales-return-create-reason").fill("客户验收后发现两批次均有破损，按原采购单拆单直退")
            const submitBtn = dialog.locator("#sales-return-create-submit")
            await expect(submitBtn).toContainText("拆分并提交（2 张）")

            const createdBatch = await uiWrite<BatchCreateViewDto>(
                sales.page,
                "POST",
                "/admin/sales-return-cases/batch",
                () => submitBtn.click(),
            )
            expect(createdBatch.application_batch_id).toBeTruthy()
            expect(createdBatch.cases).toHaveLength(2)

            const resultDialog = workPage(sales.page)
                .getByRole("dialog", {
                    name: "已自动拆分为 2 张售后处理单",
                    exact: true,
                })
                .and(workPage(sales.page).locator('[data-slot="dialog-content"]'))
            await expect(resultDialog).toBeVisible(VISIBLE)
            await expect(resultDialog.locator("#sales-return-create-batch-result-list")).toBeVisible(VISIBLE)
            await expect(
                resultDialog.locator("#sales-return-create-batch-result-list > li"),
            ).toHaveCount(2, VISIBLE)

            const foundA = createdBatch.cases.find((item) => item.source_purchase_order_id === poA.purchaseOrderId)
            const foundB = createdBatch.cases.find((item) => item.source_purchase_order_id === poB.purchaseOrderId)
            expect(foundA, "拆单结果应包含 PO-A 对应售后单").toBeTruthy()
            expect(foundB, "拆单结果应包含 PO-B 对应售后单").toBeTruthy()
            caseA = foundA!
            caseB = foundB!

            expect(caseA.status).toBe("in_approval")
            expect(caseB.status).toBe("in_approval")
            expect(caseA.credit_amount).toBe(expectedCreditA)
            expect(caseB.credit_amount).toBe(expectedCreditB)
            expect(caseA.amount_adjustment_reason).toBe(creditsByPo.get(poA.purchaseOrderId)!.reason)
            expect(caseB.amount_adjustment_reason).toBe(creditsByPo.get(poB.purchaseOrderId)!.reason)

            await resultDialog.locator("#sales-return-create-batch-result-close").click()
            await expect(resultDialog).toBeHidden(VISIBLE)
        })

        // 4. 采购 A 驳回 caseA；采购 B 只读查看并审批通过 caseB；销售部门负责人 lisiyong 终审通过 caseB
        await test.step("4. 采购 A 驳回不影响采购 B；采购 B 与销售部门负责人依次通过分单 B", async () => {
            const procA = await openLoggedInWorkspace(browser, "caigou")
            await openWorkspaceTask(procA.page, /审批/, caseA.return_no, "approval")
            const taskRegionA = workPage(procA.page).getByRole("region", { name: "当前工作台任务" })
            await expect(taskRegionA).toContainText(poA.purchaseNo)
            await expect(taskRegionA).toContainText("同批拆分单")

            const rejectBtn = workPage(procA.page).locator('[id$="-reject"]').first()
            await expect(rejectBtn).toBeVisible(VISIBLE)
            await rejectBtn.click()
            const rejectReason = workPage(procA.page).locator('[id$="-inline-reason-textarea"]')
            await expect(rejectReason).toBeVisible(VISIBLE)
            await rejectReason.fill("供应商A拒收直退，驳回该分单")
            await expect(rejectBtn).toHaveText("确认驳回", VISIBLE)
            await uiWrite(procA.page, "POST", "/admin/approval-decisions", () => rejectBtn.click())

            await expect
                .poll(
                    async () =>
                        (await apiGet<SalesReturnCaseViewDto>(procAToken, `/admin/sales-return-cases/${caseA.id}`))
                            .status,
                    VISIBLE,
                )
                .toBe("rejected")
            const caseBStillInApproval = await apiGet<SalesReturnCaseViewDto>(
                buyerBToken,
                `/admin/sales-return-cases/${caseB.id}`,
            )
            expect(caseBStillInApproval.status).toBe("in_approval")
            expect(caseBStillInApproval.sibling_cases.some((s) => s.id === caseA.id)).toBe(true)

            const procB = await openLoggedInWorkspace(browser, buyerBCred)
            await openWorkspaceTask(procB.page, /审批/, caseB.return_no, "approval")
            const taskRegionB = workPage(procB.page).getByRole("region", { name: "当前工作台任务" })
            await expect(taskRegionB).toContainText(poB.purchaseNo)
            await expect(taskRegionB).toContainText("同批拆分单")
            await approveCurrentDocument(procB.page)

            const leader = await openLoggedInWorkspace(browser, "lisiyong")
            await leader.page.goto("/workspace/tasks")
            await selectWorkspaceFamily(leader.page, "approval")
            await expect(
                workPage(leader.page).locator('[data-row-id]').filter({ hasText: caseA.return_no }),
            ).toHaveCount(0)
            await openWorkspaceTask(leader.page, /审批/, caseB.return_no, "approval")
            await approveCurrentDocument(leader.page)

            await expect
                .poll(
                    async () =>
                        (await apiGet<SalesReturnCaseViewDto>(buyerBToken, `/admin/sales-return-cases/${caseB.id}`))
                            .status,
                    VISIBLE,
                )
                .toBe("pending_procurement")

            const finalCaseA = await apiGet<SalesReturnCaseViewDto>(
                salesToken,
                `/admin/sales-return-cases/${caseA.id}`,
            )
            expect(finalCaseA.status).toBe("rejected")

            const buyerBTasks = await apiGet<{
                items: Array<{ status: string; work_item_type: string; route_context?: { sales_return_case_id?: string } }>
            }>(buyerBToken, "/admin/work-items", {
                scope: "mine",
                work_item_type: "PURCHASE_DIRECT_RETURN",
                page: 1,
                page_size: 50,
            })
            expect(
                buyerBTasks.items.some(
                    (item) =>
                        item.status === "OPEN" && item.route_context?.sales_return_case_id === caseB.id,
                ),
            ).toBe(true)
            expect(
                buyerBTasks.items.some(
                    (item) =>
                        item.status === "OPEN" && item.route_context?.sales_return_case_id === caseA.id,
                ),
            ).toBe(false)
        })
    } catch (error) {
        testFailed = true
        throw error
    } finally {
        const cleanupErrors: unknown[] = []
        if (createdRule) {
            try {
                await apiCommand(
                    "PUT",
                    `/admin/procurement-responsibility-rules/${encodeURIComponent(createdRule.id)}`,
                    adminToken,
                    {
                        rule_type: "SKU",
                        sku_id: skuB!.sku_id,
                        owner_user_ids: createdRule.owner_user_ids,
                        strategy: createdRule.strategy,
                        status: "disabled",
                        version: createdRule.version,
                    },
                )
            } catch (error) {
                cleanupErrors.push(error)
            }
        } else if (previousRuleForSkuB) {
            try {
                const liveRules = await apiGet<{ items: ResponsibilityRule[] }>(
                    adminToken,
                    "/admin/procurement-responsibility-rules",
                    { page_size: 200 },
                )
                const current = liveRules.items.find((row) => row.id === previousRuleForSkuB.id)
                if (current) {
                    await apiCommand(
                        "PUT",
                        `/admin/procurement-responsibility-rules/${encodeURIComponent(current.id)}`,
                        adminToken,
                        {
                            rule_type: "SKU",
                            sku_id: skuB!.sku_id,
                            owner_user_ids: previousRuleForSkuB.owner_user_ids,
                            strategy: previousRuleForSkuB.strategy,
                            status: previousRuleForSkuB.status,
                            version: current.version,
                        },
                    )
                }
            } catch (error) {
                cleanupErrors.push(error)
            }
        }

        if (originalSalesDeptLeader !== salesLeader!.id) {
            try {
                await orgChange(
                    adminToken,
                    {
                        operation: "set_leader",
                        org_unit_id: salesDept!.id,
                        user_id: originalSalesDeptLeader,
                    },
                    "T16 还原销售部原负责人",
                )
            } catch (error) {
                cleanupErrors.push(error)
            }
        }

        if (originalPublished) {
            try {
                const liveVersions = await apiGet<Definition[]>(
                    adminToken,
                    "/admin/approval-processes/sales_return_case/versions",
                )
                const active = liveVersions.find((row) => row.status === "PUBLISHED")
                if (
                    active?.definition_id !== originalPublished.definition_id ||
                    liveVersions.some((row) => row.status === "DRAFT")
                ) {
                    const existingDraft = liveVersions.find((row) => row.status === "DRAFT")
                    let restore = existingDraft
                        ? await apiGet<Definition>(
                              adminToken,
                              `/admin/approval-process-definitions/${existingDraft.definition_id}`,
                          )
                        : await apiCommand<Definition>(
                              "POST",
                              "/admin/approval-process-definitions/drafts",
                              adminToken,
                              {
                                  document_type: "sales_return_case",
                                  name: originalPublished.name,
                                  draft_source: "EMPTY",
                                  idempotency_key: randomUUID(),
                              },
                          )
                    restore = await apiCommand<Definition>(
                        "PUT",
                        `/admin/approval-process-definitions/${restore.definition_id}/nodes`,
                        adminToken,
                        {
                            expected_definition_lock_version: String(restore.definition_lock_version),
                            nodes: originalPublished.nodes.map(nodePayload),
                            copy_rules: originalPublished.copy_rules ?? [],
                            idempotency_key: randomUUID(),
                        },
                    )
                    await apiCommand<Definition>(
                        "POST",
                        `/admin/approval-process-definitions/${restore.definition_id}/publish`,
                        adminToken,
                        {
                            expected_definition_lock_version: String(restore.definition_lock_version),
                            idempotency_key: randomUUID(),
                        },
                    )
                }
            } catch (error) {
                cleanupErrors.push(error)
            }
        }

        if (cleanupErrors.length > 0) {
            if (testFailed) {
                console.error("T16 清理失败（已保留主测试错误）:", cleanupErrors)
            } else {
                throw new AggregateError(cleanupErrors, "T16 清理失败")
            }
        }
    }
})
