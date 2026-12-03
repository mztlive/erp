/**
 * F1 — Topnav Task Box & Real-Time SSE Tracking (18 tests, Tiers 1–2).
 *
 * Derived strictly from `ORIGINAL_REQUEST.md` R1/R4 and `PROJECT.md § Interface Contracts`.
 * Asserts host-shell controls (`#workspace-topbar-tasks-*`, `#workspace-tasks-*`) on outer `page`
 * and workspace tab interactions via `workPage(page)`.
 */
import { expect, test, type Page } from "../helpers/test"
import {
    createTaskCenterMock,
    makeAdoptionBatchTask,
    makeBatchWriteTask,
    makeBusinessTask,
    makeContractImportTask,
    makeExportTask,
    makePreviewImportTask,
    makeRowImportTask,
    makeSelectionPrepareTask,
    type TaskCenterMock,
} from "../helpers/task-center-mock"
import { workPage } from "../helpers/workspace-page"

const VISIBLE = { timeout: 20_000 }

function toAutomationIdSegment(value: unknown): string {
    let normalized: string

    try {
        normalized = String(value ?? "")
            .normalize("NFKD")
            .toLowerCase()
            .replace(/[\u0300-\u036f]/g, "")
    } catch {
        return "item"
    }

    return (
        normalized.replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "") ||
        "item"
    )
}

function cardId(id: string): string {
    return `#workspace-task-card-${toAutomationIdSegment(id)}`
}

async function stubCommonWorkspaceRoutes(mock: TaskCenterMock): Promise<void> {
    await mock.on("GET", /^\/admin\/customers(?:\/all-authorized)?$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [],
            total: 0,
            page: 1,
            page_size: 20,
            scope_version: "mock-v1",
            scope_summary: "Mock scope",
            as_of: new Date().toISOString(),
            ownership_basis: "customer_assignment_owner",
            empty_reason: null,
            owner_options: [],
        })
    })
    await mock.on("GET", /^\/admin\/sales-orders$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [],
            total: 0,
            page: 1,
            page_size: 20,
            scope_version: "mock-v1",
            policy_version: 1,
            organization_version: 1,
            scope_summary: "Mock sales orders",
            as_of: new Date().toISOString(),
            ownership_basis: "document_sales_owner",
            empty_reason: null,
            owner_options: [],
        })
    })
    await mock.on("GET", /^\/admin\/(?:salespeople|procurement-people|business-people)(?:\/selected)?$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [],
            total: 0,
            page: 1,
            page_size: 20,
            scope_version: "mock-people-v1",
            as_of: new Date().toISOString(),
            empty_reason: null,
        })
    })
    await mock.on("GET", /^\/admin\/org-units$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            version: 1,
            units: [],
            memberships: [],
            management: [],
            people: [],
            roles: [],
            scope_version: "mock-org-v1",
            as_of: new Date().toISOString(),
            empty_reason: null,
            scope_summary: "Mock org",
            ownership_basis: "org_unit",
        })
    })
    await mock.on("GET", /^\/admin\/products$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [],
            total: 0,
            page: 1,
            page_size: 100,
            empty_reason: null,
        })
    })
    await mock.on("GET", /^\/admin\/(?:product-categories|product-brands|suppliers|unit-of-measures|sellable-skus)$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [],
            total: 0,
            page: 1,
            page_size: 100,
            empty_reason: null,
        })
    })
    await mock.on("GET", /^\/account\/regions$/, async (_route, ctx) => {
        await ctx.fulfillJson([])
    })
    await mock.on("GET", /^\/admin\/sales-selection-books\/[^/]+$/, async (route, ctx) => {
        const id = decodeURIComponent(ctx.url.pathname.split("/").pop() ?? "sel-1")
        await ctx.fulfillJson({
            id,
            book_no: `XB-${id}`,
            customer_id: "cust-1",
            customer_name: "选品测试客户",
            form: "SINGLE_SKU",
            selection_form: "SINGLE_SKU",
            submit_mode: "BY_QUANTITY",
            source_kind: "FILTER",
            status: "PENDING_PUBLISH",
            access_password_set: true,
            display_count: 0,
            removed_count: 0,
            missing_image_count: 0,
            items: [],
            tiers: [],
            version: 1,
            created_at: Math.floor(Date.now() / 1000),
        })
    })
}

async function openTaskBox(page: Page) {
    const trigger = page.locator("#workspace-topbar-tasks-trigger")
    await expect(trigger).toBeVisible(VISIBLE)
    await expect(trigger).toHaveAttribute(
        "data-workspace-nav",
        "topnav-background-tasks",
    )
    const popover = page.locator("#workspace-tasks-popover")
    if (!(await popover.isVisible().catch(() => false))) {
        await trigger.click()
    }
    await expect(popover).toBeVisible(VISIBLE)
    await expect(popover).toHaveAttribute("data-slot", "workspace-tasks-popover")
    return popover
}

test("[F1-T1-01] topnav task trigger renders in WorkspaceTopNav and shows empty state in popover", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const trigger = page.locator("#workspace-topbar-tasks-trigger")
        await expect(trigger).toBeVisible(VISIBLE)
        await expect(trigger).toHaveAttribute(
            "data-workspace-nav",
            "topnav-background-tasks",
        )
        await expect(page.locator("#workspace-topbar-tasks-badge")).toHaveCount(0)

        const popover = await openTaskBox(page)
        await expect(popover.locator("#workspace-tasks-filter-all")).toBeVisible()
        await expect(popover.locator("#workspace-tasks-filter-active")).toBeVisible()
        await expect(popover.locator("#workspace-tasks-filter-attention")).toBeVisible()
        await expect(popover.locator('[data-task-id]')).toHaveCount(0)
        await expect(popover).toContainText(/暂无.*任务|没有.*任务|空/)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T1-02] #workspace-topbar-tasks-badge boundaries: 0 hidden, 1, 9, and >99 (99+)", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const badge = page.locator("#workspace-topbar-tasks-badge")
        await expect(badge).toHaveCount(0)
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: 10_000 })
            .toBeGreaterThan(0)

        // Boundary = 1
        mock.upsertTask(makeExportTask({ id: "b-1", status: "running" }))
        mock.pushSseRefresh(["jobs"])
        await expect(badge).toBeVisible(VISIBLE)
        await expect(badge).toHaveText("1")

        // Boundary = 9 (5 active + 4 attention)
        for (let i = 2; i <= 5; i += 1) {
            mock.upsertTask(makeExportTask({ id: `b-${i}`, status: "running" }))
        }
        for (let i = 6; i <= 9; i += 1) {
            mock.upsertTask(
                makeContractImportTask({ id: `b-${i}`, status: "review_pending" }),
            )
        }
        mock.pushSseRefresh(["jobs"])
        await expect(badge).toHaveText("9")

        // Boundary = 105 (> 99 -> 99+)
        for (let i = 10; i <= 105; i += 1) {
            mock.upsertTask(makeRowImportTask({ id: `b-${i}`, status: "running" }))
        }
        mock.pushSseRefresh(["jobs"])
        await expect(badge).toHaveText("99+")
    } finally {
        await mock.dispose()
    }
})

test("[F1-T1-03] badge counts active + attention tasks while excluding quiet succeeded tasks", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeExportTask({ id: "cnt-active", status: "running" }),
            makeContractImportTask({ id: "cnt-attn", status: "review_pending" }),
            makeExportTask({
                id: "cnt-done-1",
                status: "succeeded",
                business_effect_status: "none_readonly",
                needs_attention: false,
            }),
            makeRowImportTask({
                id: "cnt-done-2",
                status: "succeeded",
                business_effect_status: "fully_applied",
                needs_attention: false,
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const badge = page.locator("#workspace-topbar-tasks-badge")
        await expect(badge).toBeVisible(VISIBLE)
        await expect(badge).toHaveText("2")

        const popover = await openTaskBox(page)
        await expect(popover.locator('[data-task-id]')).toHaveCount(4)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T1-04] filter tabs #workspace-tasks-filter-all, -active, -attention filter Tier A + Tier B accurately", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeExportTask({ id: "flt-exp-run", status: "running" }),
            makeSelectionPrepareTask({ id: "flt-sel-run", status: "running" }),
            makeContractImportTask({
                id: "flt-ctr-rev",
                status: "review_pending",
            }),
            makeBatchWriteTask({
                id: "flt-bat-attn",
                status: "partially_succeeded",
                failed_count: 1,
                unknown_count: 2,
            }),
            makeRowImportTask({
                id: "flt-imp-ok",
                status: "succeeded",
                failed_count: 0,
                unknown_count: 0,
                business_effect_status: "fully_applied",
                needs_attention: false,
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const popover = await openTaskBox(page)
        await popover.locator("#workspace-tasks-filter-all").click()
        await expect(popover.locator('[data-task-id]')).toHaveCount(5)

        await popover.locator("#workspace-tasks-filter-active").click()
        await expect(popover.locator('[data-task-id]')).toHaveCount(2)
        await expect(popover.locator(cardId("flt-exp-run"))).toBeVisible()
        await expect(popover.locator(cardId("flt-sel-run"))).toBeVisible()
        await expect(popover.locator(cardId("flt-ctr-rev"))).toHaveCount(0)

        await popover.locator("#workspace-tasks-filter-attention").click()
        await expect(popover.locator('[data-task-id]')).toHaveCount(2)
        await expect(popover.locator(cardId("flt-ctr-rev"))).toBeVisible()
        await expect(popover.locator(cardId("flt-bat-attn"))).toBeVisible()
        await expect(popover.locator(cardId("flt-exp-run"))).toHaveCount(0)
        await expect(popover.locator(cardId("flt-imp-ok"))).toHaveCount(0)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T1-05] non-admin without background_job:list sees own Tier A + Tier B tasks with zero /admin/background-jobs calls", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        profile: {
            userid: "sales-op-1",
            account: "xiaoshou1",
            name: "销售操作员",
            role_ids: ["role-sales"],
            permissions: [
                "customer:list",
                "sales_order:list",
                "sales_selection_booklet:list",
                "contract:list",
            ],
        },
        initialTasks: [
            makeExportTask({ id: "na-exp", status: "running" }),
            makeRowImportTask({
                id: "na-imp",
                domain_job_type: "CUSTOMER_IMPORT",
                title: "客户档案批量导入",
                status: "succeeded",
                business_effect_status: "fully_applied",
                needs_attention: false,
            }),
            makeSelectionPrepareTask({ id: "na-sel", status: "running" }),
            makeContractImportTask({ id: "na-ctr", status: "review_pending" }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const popover = await openTaskBox(page)
        await expect(popover.locator(cardId("na-exp"))).toBeVisible()
        await expect(popover.locator(cardId("na-imp"))).toBeVisible()
        await expect(popover.locator(cardId("na-sel"))).toBeVisible()
        await expect(popover.locator(cardId("na-ctr"))).toBeVisible()

        await expect(
            popover.locator("#workspace-tasks-open-background-jobs"),
        ).toHaveCount(0)
        await expect(
            popover.locator("#workspace-tasks-open-my-transfers"),
        ).toBeVisible()

        const adminJobCalls = mock.requests.filter((r) =>
            r.pathname.startsWith("/admin/background-jobs"),
        )
        expect(adminJobCalls).toHaveLength(0)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T1-06] admin with background_job:list sees both standalone links and navigates cleanly", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        profile: { permissions: ["*:*"] },
        initialTasks: [makeExportTask({ id: "adm-exp", status: "running" })],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const popover = await openTaskBox(page)
        const bgLink = popover.locator("#workspace-tasks-open-background-jobs")
        const transferLink = popover.locator("#workspace-tasks-open-my-transfers")
        await expect(bgLink).toBeVisible()
        await expect(transferLink).toBeVisible()

        await bgLink.click()
        await expect(page).toHaveURL(/\/governance\/background-jobs/, VISIBLE)
        await expect(popover).toHaveCount(0)

        const reopened = await openTaskBox(page)
        await reopened.locator("#workspace-tasks-open-my-transfers").click()
        await expect(page).toHaveURL(/\/account\/data-transfers/, VISIBLE)
        await expect(reopened).toHaveCount(0)
        await expect(
            workPage(page).locator("#my-transfers-table"),
        ).toBeVisible(VISIBLE)

        const withTransfer = await openTaskBox(page)
        await withTransfer.locator("#workspace-task-card-adm-exp-detail").click()
        const openSourceBtn = page.locator("#background-jobs-export-adm-exp-open-source")
        await expect(openSourceBtn).toBeVisible(VISIBLE)
        await openSourceBtn.click()
        await expect(page).toHaveURL(/\/master-data\/sellable-items/, VISIBLE)
        await expect(page.locator("#workspace-task-detail-sheet-done-adm-exp")).toHaveCount(0)
        await expect(page.locator("#workspace-tasks-popover")).toHaveCount(0)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-07] SSE pending -> running -> succeeded transitions update open popover and badge without reload", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeExportTask({
                id: "sse-life-1",
                status: "pending",
                is_active: true,
                stage: "queued",
                stage_label: "排队等待导出",
                can_download: false,
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")
        await page.waitForFunction(() => true)

        let documentLoads = 0
        page.on("load", () => {
            documentLoads += 1
        })

        const badge = page.locator("#workspace-topbar-tasks-badge")
        await expect(badge).toHaveText("1", VISIBLE)

        const popover = await openTaskBox(page)
        const card = popover.locator(cardId("sse-life-1"))
        await expect(card).toHaveAttribute("data-task-status", "pending")
        await expect(card).toContainText("排队等待导出")

        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: 10_000 })
            .toBeGreaterThan(0)

        await page.evaluate(() => {
            ;(window as unknown as { __sseNoReloadToken?: string }).__sseNoReloadToken =
                "alive"
        })
        let postSseNavigations = 0
        page.on("framenavigated", (frame) => {
            if (frame === page.mainFrame()) postSseNavigations += 1
        })

        mock.transitionTask(
            "sse-life-1",
            {
                status: "running",
                stage: "generating",
                stage_label: "正在写入 Excel 工作表",
            },
            { pushSse: true, topics: ["jobs"] },
        )

        await expect(card).toHaveAttribute("data-task-status", "running", VISIBLE)
        await expect(card).toContainText("正在写入 Excel 工作表")
        await expect(badge).toHaveText("1")

        mock.transitionTask(
            "sse-life-1",
            {
                status: "succeeded",
                stage: "completed",
                stage_label: "导出文件已就绪",
                can_download: true,
                business_effect_status: "none_readonly",
            },
            { pushSse: true, topics: ["jobs"] },
        )

        await expect(card).toHaveAttribute("data-task-status", "succeeded", VISIBLE)
        await expect(card).toContainText("导出文件已就绪")
        await expect(badge).toHaveCount(0, VISIBLE)
        expect(documentLoads).toBe(0)
        expect(postSseNavigations).toBe(0)
        const reloadToken = await page.evaluate(
            () =>
                (window as unknown as { __sseNoReloadToken?: string })
                    .__sseNoReloadToken,
        )
        expect(reloadToken).toBe("alive")
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-08] SSE running -> review_pending and partially_succeeded transitions update attention badge live", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeContractImportTask({
                id: "sse-ctr-1",
                status: "running",
                is_active: true,
                stage: "ocr",
                stage_label: "正在识别合同条款",
                needs_attention: false,
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: 10_000 })
            .toBeGreaterThan(0)

        const popover = await openTaskBox(page)
        const card = popover.locator(cardId("sse-ctr-1"))
        await expect(card).toHaveAttribute("data-task-status", "running")

        mock.transitionTask(
            "sse-ctr-1",
            {
                status: "review_pending",
                stage: "review_pending",
                stage_label: "识别完成，待人工核对确认",
                business_effect_status: "not_yet_applied",
                needs_attention: true,
            },
            { pushSse: true, topics: ["jobs"] },
        )

        await expect(card).toHaveAttribute(
            "data-task-status",
            "review_pending",
            VISIBLE,
        )
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "not_yet_applied",
        )
        await expect(page.locator("#workspace-topbar-tasks-badge")).toHaveText("1")

        await popover.locator("#workspace-tasks-filter-attention").click()
        await expect(card).toBeVisible()
    } finally {
        await mock.dispose()
    }
})

test('[F1-T2-09] SSE "selection" refresh topic updates SalesSelectionPrepareTask progress and completion live', async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeSelectionPrepareTask({
                id: "sse-sel-1",
                status: "running",
                stage: "SNAPSHOT",
                stage_label: "正在生成选品快照",
                processed_count: 10,
                total_count: 50,
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: 10_000 })
            .toBeGreaterThan(0)

        const popover = await openTaskBox(page)
        const card = popover.locator(cardId("sse-sel-1"))
        await expect(card).toHaveAttribute("data-task-source", "sales_selection_prepare")
        await expect(card).toContainText("正在生成选品快照")

        mock.transitionTask(
            "sse-sel-1",
            {
                status: "running",
                stage: "IMAGES",
                stage_label: "正在处理陈列图片",
                processed_count: 35,
            },
            { pushSse: true, topics: ["selection"] },
        )
        await expect(card).toContainText("正在处理陈列图片", VISIBLE)

        mock.transitionTask(
            "sse-sel-1",
            {
                status: "succeeded",
                stage: "WRITE",
                stage_label: "选品册已生成",
                processed_count: 50,
                success_count: 50,
                business_effect_status: "fully_applied",
            },
            { pushSse: true, topics: ["selection"] },
        )
        await expect(card).toHaveAttribute("data-task-status", "succeeded", VISIBLE)
        await expect(card).toContainText("选品册已生成")
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-10] SSE error fallback polling updates active task and recovers when SSE reconnects", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeExportTask({
                id: "sse-fb-1",
                status: "running",
                stage_label: "正在生成导出文件",
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: 10_000 })
            .toBeGreaterThan(0)

        const popover = await openTaskBox(page)
        const card = popover.locator(cardId("sse-fb-1"))
        await expect(card).toHaveAttribute("data-task-status", "running")

        // Force SSE into 503 error mode & sever open streams
        mock.setSseErrorMode(true)
        mock.closeSseConnections()

        // Mutate without SSE push — controlled polling while popover is open must catch up
        mock.transitionTask(
            "sse-fb-1",
            {
                status: "succeeded",
                stage: "completed",
                stage_label: "导出文件已就绪",
                can_download: true,
            },
            { pushSse: false },
        )
        await expect(card).toHaveAttribute("data-task-status", "succeeded", {
            timeout: 20_000,
        })

        // Recover SSE and verify live push works again
        mock.setSseErrorMode(false)
        mock.upsertTask(makeExportTask({ id: "sse-fb-2", status: "running" }))
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: 20_000 })
            .toBeGreaterThan(0)
        mock.pushSseRefresh(["jobs"])
        await expect(popover.locator(cardId("sse-fb-2"))).toBeVisible(VISIBLE)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-11] useHostPopoverDismiss: clicking inside active workspace iframe dismisses #workspace-tasks-popover", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [makeExportTask({ id: "dismiss-1", status: "running" })],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/sales/orders")
        await expect(
            workPage(page).getByRole("heading", { name: /销售单/ }).first(),
        ).toBeVisible(VISIBLE)

        const popover = await openTaskBox(page)
        await expect(popover).toBeVisible()

        // Click inside the active workspace iframe document
        await workPage(page).locator("main, h1, body").first().click()
        await expect(popover).toHaveCount(0, VISIBLE)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-12] Escape key and outside host click dismiss #workspace-tasks-popover", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [makeExportTask({ id: "esc-1", status: "running" })],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const popover = await openTaskBox(page)
        await page.keyboard.press("Escape")
        await expect(popover).toHaveCount(0, VISIBLE)

        await openTaskBox(page)
        await page.locator('[data-slot="workspace-top-nav"]').click({
            position: { x: 20, y: 20 },
        })
        await expect(page.locator("#workspace-tasks-popover")).toHaveCount(0, VISIBLE)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-13] multi-tab workspace navigation preserves topnav task box state and live SSE badge", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [makeExportTask({ id: "tab-exp-1", status: "running" })],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/master-data/products")
        await expect(
            workPage(page).getByRole("heading", { name: "商品列表", exact: true }),
        ).toBeVisible(VISIBLE)
        await expect(page.locator("#workspace-topbar-tasks-badge")).toHaveText("1")

        // Open a second tab via visible sidebar link to /master-data/sellable-items
        await page
            .locator("#workspace-sidebar-nav-master-data-sellable-items")
            .click()
        await expect(page).toHaveURL(/\/master-data\/sellable-items/, VISIBLE)
        await expect(
            workPage(page).getByRole("heading", { name: /公司商品池/ }).first(),
        ).toBeVisible(VISIBLE)

        // Switch back to first tab via WorkspaceTabBar if multiple tabs exist
        const tabs = page.locator('[role="tab"]')
        const tabCount = await tabs.count()
        if (tabCount >= 2) {
            await tabs.first().click()
        }

        // Push SSE update while switching tabs
        mock.upsertTask(makeContractImportTask({ id: "tab-ctr-2", status: "review_pending" }))
        mock.pushSseRefresh(["jobs"])
        await expect(page.locator("#workspace-topbar-tasks-badge")).toHaveText("2", VISIBLE)

        const popover = await openTaskBox(page)
        await expect(popover.locator(cardId("tab-exp-1"))).toBeVisible()
        await expect(popover.locator(cardId("tab-ctr-2"))).toBeVisible()
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-14] owner-scoped cancel inside popover calls POST /account/background-jobs/:id/cancel and shows partial commit", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        profile: {
            userid: "op-cancel-1",
            account: "operator1",
            name: "导入操作员",
            role_ids: ["role-ops"],
            permissions: ["product:create", "product:list"],
        },
        initialTasks: [
            makeRowImportTask({
                id: "cancel-job-1",
                status: "running",
                can_cancel: true,
                processed_count: 42,
                success_count: 40,
                total_count: 100,
                business_effect_status: "partially_applied",
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const popover = await openTaskBox(page)
        const card = popover.locator(cardId("cancel-job-1"))
        const cancelBtn = card.getByRole("button", { name: /取消|终止/ }).first()
        await expect(cancelBtn).toBeVisible(VISIBLE)
        await cancelBtn.click()

        // Confirm dialog if present (AlertDialog / Dialog)
        const confirmBtn = page
            .locator('[role="alertdialog"], [role="dialog"]')
            .getByRole("button", { name: /确认|确定取消|取消任务/ })
            .first()
        if (await confirmBtn.isVisible({ timeout: 500 }).catch(() => false)) {
            await confirmBtn.click()
        }

        await expect
            .poll(
                () =>
                    mock.requests.some(
                        (r) =>
                            r.method === "POST" &&
                            r.pathname === "/account/background-jobs/cancel-job-1/cancel",
                    ),
                { timeout: 10_000 },
            )
            .toBe(true)

        await expect(card).toHaveAttribute("data-task-status", "cancelled", VISIBLE)
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "partially_applied",
        )
        await expect(card.getByRole("button", { name: /取消|终止/ })).toHaveCount(0)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-15] cancel failure responses (422 / 403 / 404) surface feedback without corrupting popover state", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeRowImportTask({
                id: "err-cancel-422",
                status: "running",
                can_cancel: true,
            }),
            makeRowImportTask({
                id: "err-cancel-403",
                status: "running",
                can_cancel: true,
            }),
            makeRowImportTask({
                id: "err-cancel-404",
                status: "running",
                can_cancel: true,
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await mock.on(
            "POST",
            /^\/account\/background-jobs\/[^/]+\/cancel$/,
            async (_route, ctx) => {
                if (ctx.url.pathname.includes("err-cancel-422")) {
                    await ctx.fulfillError(422, "任务已接近完成，当前不允许取消", "JOB_NOT_CANCELLABLE")
                } else if (ctx.url.pathname.includes("err-cancel-403")) {
                    await ctx.fulfillError(403, "无权取消他人的后台任务", "FORBIDDEN")
                } else {
                    await ctx.fulfillError(404, "后台任务不存在", "NOT_FOUND")
                }
            },
        )
        await page.goto("/workspace")

        const cases = [
            { id: "err-cancel-422", msg: /不允许取消/ },
            { id: "err-cancel-403", msg: /无权/ },
            { id: "err-cancel-404", msg: /不存在/ },
        ]
        for (const item of cases) {
            const popover = await openTaskBox(page)
            const card = popover.locator(cardId(item.id))
            await card.getByRole("button", { name: /取消|终止/ }).first().click()
            const confirmBtn = page
                .locator('[role="alertdialog"], [role="dialog"]')
                .getByRole("button", { name: /确认|确定取消|取消任务/ })
                .first()
            if (await confirmBtn.isVisible({ timeout: 500 }).catch(() => false)) {
                await confirmBtn.click()
            }
            const toastOrAlert = page
                .locator('[data-slot="toast"], [role="alert"], #workspace-tasks-popover')
                .filter({ hasText: item.msg })
                .first()
            await expect(toastOrAlert).toBeVisible(VISIBLE)
            await expect(card).toHaveAttribute("data-task-status", "running")
        }
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-16] task cards expose stable data-task-* attributes across Tier A & Tier B and deep-link to target_route", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeExportTask({ id: "attr-job", status: "running" }),
            makeContractImportTask({ id: "attr-ctr", status: "review_pending" }),
            makeAdoptionBatchTask({ id: "attr-adp", status: "running" }),
            makeSelectionPrepareTask({
                id: "attr-sel",
                status: "succeeded",
                target_route: "/sales/selection/sel-deep-1",
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.goto("/workspace")

        const popover = await openTaskBox(page)

        await expect(popover.locator(cardId("attr-job"))).toHaveAttribute(
            "data-task-source",
            "background_job",
        )
        await expect(popover.locator(cardId("attr-job"))).toHaveAttribute(
            "data-task-family",
            "export",
        )
        await expect(popover.locator(cardId("attr-ctr"))).toHaveAttribute(
            "data-task-source",
            "contract_import",
        )
        await expect(popover.locator(cardId("attr-adp"))).toHaveAttribute(
            "data-task-source",
            "catalog_adoption_batch",
        )
        const selCard = popover.locator(cardId("attr-sel"))
        await expect(selCard).toHaveAttribute("data-task-id", "attr-sel")
        await expect(selCard).toHaveAttribute(
            "data-task-source",
            "sales_selection_prepare",
        )
        await expect(selCard).toHaveAttribute("data-task-family", "business_task")
        await expect(selCard).toHaveAttribute("data-task-status", "succeeded")
        await expect(selCard).toHaveAttribute("data-business-effect", "fully_applied")

        await selCard.getByRole("link", { name: /查看|前往|打开/ }).or(
            selCard.getByRole("button", { name: /查看|前往|打开/ }),
        ).first().click()
        await expect(page).toHaveURL(/\/sales\/selection\/sel-deep-1/, VISIBLE)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-17] task center API error renders recoverable state inside #workspace-tasks-popover and retries cleanly", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [makeBusinessTask({ id: "rec-1", status: "running" })],
    })
    let failTaskCenter = true
    try {
        await stubCommonWorkspaceRoutes(mock)
        await mock.on("GET", /^\/account\/task-center$/, async (route, ctx) => {
            if (failTaskCenter) {
                await ctx.fulfillError(500, "任务中心暂时不可用", "INTERNAL_ERROR")
                return
            }
            await route.fallback()
        })
        await page.goto("/workspace")

        const popover = await openTaskBox(page)
        await expect(popover).toContainText(/暂.*不可用|加载失败|重试/, VISIBLE)

        failTaskCenter = false
        await popover.getByRole("button", { name: /重试|刷新/ }).first().click()
        await expect(popover.locator(cardId("rec-1"))).toBeVisible(VISIBLE)
    } finally {
        await mock.dispose()
    }
})

test("[F1-T2-18] mobile viewport (390x844) renders trigger and #workspace-tasks-popover without horizontal overflow", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        initialTasks: [
            makeExportTask({
                id: "mob-1",
                title: "超长文件名商品池全量导出任务验证移动端换行",
                file_name: "very-long-product-pool-export-file-name-20261202.xlsx",
                status: "running",
            }),
            makeBatchWriteTask({
                id: "mob-2",
                status: "partially_succeeded",
                failed_count: 1,
                unknown_count: 2,
            }),
        ],
    })
    try {
        await stubCommonWorkspaceRoutes(mock)
        await page.setViewportSize({ width: 390, height: 844 })
        await page.goto("/workspace")

        const popover = await openTaskBox(page)
        const box = await popover.boundingBox()
        expect(box).not.toBeNull()
        expect(box!.x).toBeGreaterThanOrEqual(0)
        expect(box!.x + box!.width).toBeLessThanOrEqual(390)

        const overflow = await page.evaluate(() => ({
            scrollWidth: document.documentElement.scrollWidth,
            clientWidth: document.documentElement.clientWidth,
        }))
        expect(overflow.scrollWidth).toBeLessThanOrEqual(overflow.clientWidth + 1)
    } finally {
        await mock.dispose()
    }
})
