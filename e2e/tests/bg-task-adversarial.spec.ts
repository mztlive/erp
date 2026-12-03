/**
 * Tier-5 Adversarial & Regression Specs (M4-P2-T5, 17 tests: T5-1..T5-17).
 *
 * Covers the white-box probes and edge cases identified in Challenger 1 & 3's audits:
 * - T5-1: `inquiry_preview` confirm inside TaskCenterDetailSheet -> TransferPreviewResumeDialog
 *         syncs #workspace-topbar-tasks-badge & card immediately without reload.
 * - T5-2: >100 tasks server-side filtering (#workspace-tasks-filter-active/-attention) + pagination.
 * - T5-3: Mid-flight export cancellation via Topnav Box suppresses spurious failure toasts.
 * - T5-4: PRODUCT_IMPORT 403 download isolation (zero fallback to /account/background-jobs/:id/items).
 * - T5-5: Active inventory_balance export blocks duplicate submit via DuplicateActiveTransferError.
 * - T5-6: Group B delivery from an inactive workspace tab still invalidates host taskCenterKeys.all.
 * - T5-7: Nested deep-link navigation from TransferBatchResult row dialog closes dialog/sheet/popover.
 * - T5-8: RowImport >100 failed-item export pagination & detail sheet status tab pagination.
 * - T5-9: Mobile viewport (< md) SupplierPortal delivery falls back to #supplier-portal-sidebar-trigger.
 * - T5-10: Cancelling inquiry_creation_preview via Topnav Box while #sales-inquiry-import-dialog stays open
 *          renders zero destructive alerts while open and after closing & reopening.
 * - T5-11: TaskCenterList deduplicates infinite-query items when an offset shift occurs before Load More.
 * - T5-12: Cancelling pending supply_batch via Topnav Box (both open and after "后台继续并关闭")
 *          reverts rows out of UNKNOWN, clears sessionStorage lock, and never shows #batch-supply-recover.
 * - T5-13: Backgrounding InquiryImportDialog ("后台继续并关闭") while preview fails in background
 *          leaks zero stale alerts when #sales-inquiry-import-dialog is reopened.
 * - T5-14: TaskCenterDetailSheet for cancelled/failed inquiry_preview (resume_state: "unavailable")
 *          never renders contradictory "仅完成解析预览" or "请勿重复上传" alerts.
 * - T5-15: 409 on POST /account/background-jobs/:id/cancel shows inline alert + single "取消任务失败"
 *          toast without duplicate QueryProvider "操作暂不能继续" host toast.
 * - T5-16: Reopening BatchSupplyDialog after "后台继续并关闭" while supply_batch is pending, then cancelling
 *          via #workspace-tasks-popover immediately unlocks the open dialog out of UNKNOWN with 0 new POSTs;
 *          clicking #batch-supply-recover on a cancelled persisted batch also avoids duplicate POST /account/data-transfers.
 * - T5-17: Non-admin (!background_job:list) CUSTOMER_IMPORT "查看任务" toast opens #workspace-tasks-popover
 *          showing the submitted row_import task instead of navigating to empty /account/data-transfers.
 */
import { createRequire } from "node:module";

import { expect, test, type Page } from "../helpers/test";
import {
  centerOfLocator,
  euclideanDistance,
  recordNavDeliveryFlight,
} from "../helpers/nav-delivery";
import {
  createTaskCenterMock,
  makeBatchWriteTask,
  makeExportTask,
  makePreviewImportTask,
  makeRowImportTask,
  type BackgroundJobItemView,
  type TaskCenterMock,
} from "../helpers/task-center-mock";
import { workPage } from "../helpers/workspace-page";

const VISIBLE = { timeout: 20_000 };

const requireClient = createRequire(new URL("../../erp-client/package.json", import.meta.url));
const { Workbook: ExcelWorkbook } = requireClient(
  "exceljs",
) as typeof import("../../erp-client/node_modules/exceljs");

function toAutomationIdSegment(value: unknown): string {
  let normalized: string;
  try {
    normalized = String(value ?? "")
      .normalize("NFKD")
      .toLowerCase()
      .replace(/[\u0300-\u036f]/g, "");
  } catch {
    return "item";
  }
  return normalized.replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "") || "item";
}

function cardId(id: string): string {
  return `#workspace-task-card-${toAutomationIdSegment(id)}`;
}

async function openTaskBox(page: Page) {
  const trigger = page.locator("#workspace-topbar-tasks-trigger");
  await expect(trigger).toBeVisible(VISIBLE);
  const popover = page.locator("#workspace-tasks-popover");
  if (!(await popover.isVisible().catch(() => false))) {
    await trigger.click();
  }
  await expect(popover).toBeVisible(VISIBLE);
  return popover;
}

async function stubBasicWorkspaceRoutes(mock: TaskCenterMock): Promise<void> {
  await mock.on("GET", /^\/admin\/sellable-skus$/, async (_r, ctx) => {
    await ctx.fulfillJson({
      items: [],
      total: 0,
      page: 1,
      page_size: 100,
    });
  });
  await mock.on("GET", /^\/admin\/unit-of-measures$/, async (_r, ctx) => {
    await ctx.fulfillJson({
      items: [],
      total: 0,
      page: 1,
      page_size: 100,
    });
  });
}

test("[T5-1] confirming inquiry_preview inside TaskCenterDetailSheet updates topnav badge and card immediately", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context());
  try {
    await stubBasicWorkspaceRoutes(mock);
    const now = Math.floor(Date.now() / 1000);
    const jobId = "t5-inq-prev-1";
    const idSeg = toAutomationIdSegment(jobId);

    mock.upsertTask(
      makePreviewImportTask({
        id: jobId,
        status: "review_pending",
        transfer_kind: "inquiry_preview",
        title: "询价明细预览解析",
        business_effect_status: "not_yet_applied",
        resume_state: "ready",
        target_route: "/sales/inquiries/inq-1",
        detail_meta: {
          inquiry_id: "inq-1",
          inquiry_no: "XJ-2026-T5",
          expected_version: 3,
        },
        result_expires_at: now + 7200,
      }),
    );
    mock.setTransferContext(jobId, {
      kind: "inquiry_preview",
      context: {
        inquiry_id: "inq-1",
        inquiry_no: "XJ-2026-T5",
        expected_version: 3,
        file_name: "询价导入.xlsx",
      },
      can_cancel: false,
      can_recover: false,
      resume_state: "ready",
      resume_reason: "预览已生成，核对后仍需确认写入询价草稿",
      preview_expires_at: now + 7200,
    });
    mock.setTransferResult(jobId, {
      file_name: "preview.json",
      content_type: "application/json",
      content_base64: Buffer.from(
        JSON.stringify({
          preview_id: "prev-t5-1",
          template_version: "v1",
          expected_version: 3,
          input_fingerprint: "fp-t5-1",
          errors: [],
          merges: [],
          expires_at: now + 7200,
          data: {
            note: "客户测试备注",
            lines: [
              {
                line_id: "line-1",
                sku_id: "sku-1",
                sku_revision_id: "rev-1",
                sku_code: "SKU-001",
                product_name: "西湖龙井礼盒",
                specification: "250g/盒",
                unit_code: "BOX",
                quantity_scale: 0,
                quantity: "10",
                fulfillment_kind: "physical",
                delivery_due_at: now + 86400,
                delivery_terms: "送货上门",
                allocations: [
                  {
                    allocation_id: "alloc-1",
                    recipient: "张三",
                    phone: "13800138000",
                    region_code: "330100",
                    region_name: "杭州市",
                    address: "西湖区测试路1号",
                    quantity: "10",
                  },
                ],
              },
            ],
          },
        }),
        "utf8",
      ).toString("base64"),
    });

    let confirmCalls = 0;
    await mock.on(
      "POST",
      /^\/admin\/sales-inquiries\/inq-1\/imports\/confirm$/,
      async (_route, ctx) => {
        confirmCalls += 1;
        mock.setTransferContext(jobId, {
          kind: "inquiry_preview",
          context: {
            inquiry_id: "inq-1",
            inquiry_no: "XJ-2026-T5",
            expected_version: 4,
            file_name: "询价导入.xlsx",
          },
          can_cancel: false,
          can_recover: false,
          resume_state: "confirmed",
          resume_reason: "该预览已确认写入询价草稿，可查看原询价",
          preview_expires_at: now + 7200,
        });
        mock.transitionTask(
          jobId,
          {
            status: "succeeded",
            is_active: false,
            needs_attention: false,
            business_effect_status: "fully_applied",
            resume_state: "confirmed",
            stage: "confirmed",
            stage_label: "已确认生效",
          },
          { pushSse: true, topics: ["inquiries"] },
        );
        await ctx.fulfillJson({
          inquiry_id: "inq-1",
          preview_id: "prev-t5-1",
          version: 4,
          line_count: 1,
          allocation_count: 1,
        });
      },
    );

    await page.goto("/workspace");
    await expect.poll(() => mock.sseConnectionCount(), VISIBLE).toBeGreaterThanOrEqual(1);

    const badge = page.locator("#workspace-topbar-tasks-badge");
    await expect(badge).toHaveText("1", VISIBLE);

    const popover = await openTaskBox(page);
    const card = popover.locator(cardId(jobId));
    await expect(card).toHaveAttribute("data-task-status", "review_pending");
    await expect(card).toHaveAttribute("data-business-effect", "not_yet_applied");

    await card.locator(`#workspace-task-card-${idSeg}-primary`).click();
    const sheet = page.locator('[data-slot="sheet-content"]');
    await expect(sheet).toBeVisible(VISIBLE);

    const resumeBtn = sheet.locator(`#transfer-preview-${idSeg}-resume`);
    await expect(resumeBtn).toBeEnabled(VISIBLE);
    await resumeBtn.click();

    const confirmBtn = page.locator(`#inquiry-transfer-${idSeg}-confirm`);
    await expect(confirmBtn).toBeEnabled(VISIBLE);
    await confirmBtn.click();

    await expect.poll(() => confirmCalls, VISIBLE).toBe(1);
    await expect(badge).toHaveCount(0, VISIBLE);
    await expect(card).toHaveAttribute("data-task-status", "succeeded", VISIBLE);
    await expect(card).toHaveAttribute("data-business-effect", "fully_applied", VISIBLE);
  } finally {
    await mock.dispose();
  }
});

test("[T5-2] TaskCenterList displays active and attention tasks beyond top 100 newer succeeded tasks and supports load-more", async ({
  page,
}) => {
  const now = Math.floor(Date.now() / 1000);
  const initialTasks = [
    makeExportTask({
      id: "old-active-run",
      title: "早期进行中导出",
      status: "running",
      created_at: now - 1000,
    }),
    makePreviewImportTask({
      id: "old-attn-prev",
      title: "早期等待确认导入",
      status: "review_pending",
      created_at: now - 900,
    }),
    ...Array.from({ length: 100 }, (_, i) =>
      makeExportTask({
        id: `newer-done-${String(i + 1).padStart(3, "0")}`,
        title: `近期导出-${i + 1}`,
        status: "succeeded",
        needs_attention: false,
        created_at: now - 100 + i,
      }),
    ),
  ];
  const mock = await createTaskCenterMock(page.context(), { initialTasks });
  try {
    await stubBasicWorkspaceRoutes(mock);
    await page.goto("/workspace");

    await expect(page.locator("#workspace-topbar-tasks-badge")).toHaveText("2", VISIBLE);

    const popover = await openTaskBox(page);
    await expect(popover.locator("#workspace-tasks-filter-all")).toContainText("102", VISIBLE);
    await expect(popover.locator("#workspace-tasks-filter-active")).toContainText("1", VISIBLE);
    await expect(popover.locator("#workspace-tasks-filter-attention")).toContainText("1", VISIBLE);
    await expect(popover.locator("[data-task-id]")).toHaveCount(50, VISIBLE);
    await expect(popover.locator("#workspace-tasks-load-more")).toBeVisible(VISIBLE);

    // Switching to "进行中" queries active_only=true and shows the older running task
    await popover.locator("#workspace-tasks-filter-active").click();
    await expect(popover.locator("[data-task-id]")).toHaveCount(1, VISIBLE);
    await expect(popover.locator(cardId("old-active-run"))).toBeVisible(VISIBLE);
    await expect(popover).not.toContainText("当前没有进行中的后台任务");
    await expect(popover.locator("#workspace-tasks-filter-all")).toContainText("102", VISIBLE);

    // Switching to "待处理" queries attention_only=true and shows the older review_pending task
    await popover.locator("#workspace-tasks-filter-attention").click();
    await expect(popover.locator("[data-task-id]")).toHaveCount(1, VISIBLE);
    await expect(popover.locator(cardId("old-attn-prev"))).toBeVisible(VISIBLE);
    await expect(popover).not.toContainText("当前没有待核对或异常的任务");
    await expect(popover.locator("#workspace-tasks-filter-all")).toContainText("102", VISIBLE);

    // Back to "全部" and load next page
    await popover.locator("#workspace-tasks-filter-all").click();
    await expect(popover.locator("[data-task-id]")).toHaveCount(50, VISIBLE);
    await popover.locator("#workspace-tasks-load-more").click();
    await expect(popover.locator("[data-task-id]")).toHaveCount(100, VISIBLE);
    await popover.locator("#workspace-tasks-load-more").click();
    await expect(popover.locator("[data-task-id]")).toHaveCount(102, VISIBLE);
  } finally {
    await mock.dispose();
  }
});

test("[T5-3] mid-flight export cancellation via Topnav Box suppresses spurious failure toasts", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context());
  try {
    await stubBasicWorkspaceRoutes(mock);
    const now = Math.floor(Date.now() / 1000);
    await mock.on("GET", /^\/admin\/sales-orders$/, async (_route, ctx) => {
      await ctx.fulfillJson({
        items: [
          {
            id: "so-t5-3",
            order_no: "SO-T5-3",
            business_type: "GOODS_SERVICE",
            origin_system: "ERP",
            customer_id: "cust-1",
            customer_name: "测试客户",
            commercial_status: "DRAFT",
            review_status: "NOT_SUBMITTED",
            fulfillment_progress: "NOT_STARTED",
            collection_progress: "NOT_COLLECTED",
            invoice_progress: "NOT_INVOICED",
            close_status: "OPEN",
            version: 1,
            created_at: now,
            updated_at: now,
            owner_user_id: "user-admin",
            owner_user_name: "系统管理员",
            stage: { code: "draft", label: "草稿", tone: "neutral" },
          },
        ],
        total: 1,
        page: 1,
        page_size: 20,
        scope_version: "mock-so-v1",
        policy_version: 1,
        organization_version: 1,
        scope_summary: "Mock sales orders",
        as_of: new Date().toISOString(),
        ownership_basis: "document_sales_owner",
        empty_reason: null,
        owner_options: [{ value: "user-admin", label: "系统管理员" }],
      });
    });
    await mock.on("POST", /^\/account\/data-transfers$/, async (_route, ctx) => {
      const body = ctx.body as { kind?: string; request_id?: string };
      const id = body?.request_id ?? "t5-cancel-exp";
      const created = mock.upsertTask(
        makeExportTask({
          id,
          transfer_kind: body?.kind ?? "sales_orders",
          title: "销售单导出",
          status: "running",
          is_active: true,
          can_cancel: true,
          can_download: false,
        }),
      );
      await ctx.fulfillJson({
        id: created.id,
        job_no: created.task_no,
        job_type: "export",
        domain_job_type: created.domain_job_type,
        status: "running",
        error_summary: null,
        processed_count: 0,
        total_count: 1,
        started_at: created.started_at,
        finished_at: null,
        result_expires_at: null,
        result_file_asset_id: null,
        created_at: created.created_at,
      });
    });

    await page.goto("/sales/orders");
    const frame = workPage(page);
    const exportBtn = frame.locator("#sales-orders-list-header-export");
    await expect(exportBtn).toBeEnabled(VISIBLE);
    await exportBtn.click();

    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "POST" && r.pathname === "/account/data-transfers",
          ).length,
        VISIBLE,
      )
      .toBe(1);

    const popover = await openTaskBox(page);
    const runningCard = popover
      .locator('[data-task-family="export"][data-task-status="running"]')
      .first();
    await expect(runningCard).toBeVisible(VISIBLE);
    await runningCard.getByRole("button", { name: "取消导出" }).click();
    await page.locator("#workspace-tasks-cancel-confirm").click();

    await expect(runningCard).toHaveCount(0, VISIBLE);
    await expect(exportBtn).toBeEnabled(VISIBLE);

    // Wait for waitForTransfer's poll loop to receive status === "cancelled"
    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "GET" && r.pathname.startsWith("/account/data-transfers/"),
          ).length,
        VISIBLE,
      )
      .toBeGreaterThanOrEqual(1);
    await page.waitForTimeout(300);

    const frameToasts = await frame.locator('[data-slot="toast"]').allTextContents();
    const hostToasts = await page.locator('[data-slot="toast"]').allTextContents();

    expect(frameToasts.filter((t) => t.includes("导出失败") || t.includes("文件未能生成"))).toEqual(
      [],
    );
    expect(
      hostToasts.filter(
        (t) => t.includes("操作未完成") || t.includes("导出失败") || t.includes("文件未能生成"),
      ),
    ).toEqual([]);
    expect(hostToasts.some((t) => t.includes("任务已取消"))).toBe(true);
  } finally {
    await mock.dispose();
  }
});

test("[T5-4] PRODUCT_IMPORT 403 failure-row download never falls back to /account/background-jobs/:id/items", async ({
  page,
}) => {
  const jobId = "t5-prod-403";
  const mock = await createTaskCenterMock(page.context(), {
    initialTasks: [
      makeRowImportTask({
        id: jobId,
        domain_job_type: "PRODUCT_IMPORT",
        status: "partially_succeeded",
        failed_count: 3,
        can_download: true,
        business_effect_status: "partially_applied",
      }),
    ],
  });
  try {
    await stubBasicWorkspaceRoutes(mock);
    await mock.on(
      "GET",
      /^\/admin\/products\/import-jobs\/[^/]+\/result-rows$/,
      async (_route, ctx) => {
        await ctx.fulfillError(403, "仅原提交人可下载失败明细", "FORBIDDEN");
      },
    );

    await page.goto("/workspace");
    const popover = await openTaskBox(page);
    const card = popover.locator(cardId(jobId));
    await expect(card).toBeVisible(VISIBLE);
    await card.getByRole("button", { name: /下载失败明细/ }).click();

    await expect
      .poll(() => page.locator('[data-slot="toast"]').allTextContents(), VISIBLE)
      .toContainEqual(expect.stringContaining("仅原提交人可下载失败明细"));

    const fallbackCalls = mock.requests.filter((r) =>
      r.pathname.includes(`/account/background-jobs/${jobId}/items`),
    );
    expect(fallbackCalls).toHaveLength(0);
  } finally {
    await mock.dispose();
  }
});

test("[T5-5] active inventory_balance export blocks duplicate submit via DuplicateActiveTransferError", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context(), {
    initialTasks: [
      makeExportTask({
        id: "t5-inv-active",
        transfer_kind: "inventory_balance",
        title: "库存余额导出",
        status: "running",
        is_active: true,
      }),
    ],
  });
  try {
    await stubBasicWorkspaceRoutes(mock);
    await mock.on("GET", /^\/admin\/stock-balances$/, async (_route, ctx) => {
      await ctx.fulfillJson({
        items: [
          {
            id: "bal-1",
            warehouse_id: "wh-1",
            warehouse_code: "WH-01",
            warehouse_name: "主仓",
            sku_id: "sku-1",
            sku_code: "SKU-001",
            sku_name: "西湖龙井礼盒",
            on_hand_quantity: "100",
            reserved_quantity: "0",
            available_quantity: "100",
            version: "1",
            has_active_reservation: false,
          },
        ],
        total: 1,
        page: 1,
        page_size: 20,
        scope_version: "mock-inv-v1",
      });
    });
    await mock.on("GET", /^\/admin\/stock-adjustments$/, async (_route, ctx) => {
      await ctx.fulfillJson({
        items: [],
        total: 0,
        page: 1,
        page_size: 20,
      });
    });

    await page.goto("/inventory");
    const frame = workPage(page);
    const exportBtn = frame.locator("#inventory-ledger-export");
    await expect(exportBtn).toBeEnabled(VISIBLE);
    await exportBtn.click();

    await expect
      .poll(() => frame.locator('[data-slot="toast"]').allTextContents(), VISIBLE)
      .toContainEqual(expect.stringContaining("同类导出任务正在生成中"));

    const postCalls = mock.requests.filter(
      (r) => r.method === "POST" && r.pathname === "/account/data-transfers",
    );
    expect(postCalls).toHaveLength(0);

    const hostToasts = await page.locator('[data-slot="toast"]').allTextContents();
    expect(hostToasts.filter((t) => t.includes("导出失败") || t.includes("操作未完成"))).toEqual(
      [],
    );
  } finally {
    await mock.dispose();
  }
});

test("[T5-6] inactive-tab Group B delivery without request.task still invalidates host taskCenterKeys.all without star animation", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context(), {
    initialTasks: [makeExportTask({ id: "t5-tab-init", status: "running" })],
  });
  try {
    await stubBasicWorkspaceRoutes(mock);
    await page.goto("/sales/customers");
    await expect(
      page.locator('iframe[data-workspace-frame][data-workspace-active="true"]'),
    ).toHaveCount(1, VISIBLE);

    await page.locator("#workspace-sidebar-brand-home").click();
    await expect(page).toHaveURL(/\/workspace/, VISIBLE);
    await expect(page.locator('[role="tab"]')).toHaveCount(2, VISIBLE);
    await expect(
      page.locator('iframe[data-workspace-frame][data-workspace-active="false"]'),
    ).toHaveCount(1, VISIBLE);

    await expect
      .poll(
        () => mock.requests.filter((r) => r.pathname === "/account/task-center").length,
        VISIBLE,
      )
      .toBeGreaterThanOrEqual(1);

    const beforeCount = mock.requests.filter((r) => r.pathname === "/account/task-center").length;

    // Add a new Group B task on mock without pushing SSE, then deliver from inactive iframe
    mock.upsertTask(makeRowImportTask({ id: "t5-inactive-group-b", status: "running" }));

    const delivered = await page.evaluate(() => {
      const win = window as Window & {
        __t5StarSeen?: number;
        __t5Observer?: MutationObserver;
        erpWorkspaceHost?: {
          deliver: (
            source: Window,
            request: {
              kind: string;
              origin: { x: number; y: number };
            },
          ) => void;
        };
      };
      win.__t5StarSeen = 0;
      const obs = new MutationObserver(() => {
        if (document.querySelector('#nav-delivery-active-star, [data-slot="nav-delivery-star"]')) {
          win.__t5StarSeen = (win.__t5StarSeen ?? 0) + 1;
        }
      });
      obs.observe(document.body, { childList: true, subtree: true });
      win.__t5Observer = obs;

      const inactive = Array.from(
        document.querySelectorAll<HTMLIFrameElement>("iframe[data-workspace-frame]"),
      ).find((f) => f.getAttribute("data-workspace-active") !== "true");
      if (!inactive?.contentWindow || !win.erpWorkspaceHost) return false;
      win.erpWorkspaceHost.deliver(inactive.contentWindow, {
        kind: "background-task",
        origin: { x: 240, y: 160 },
      });
      return true;
    });
    expect(delivered).toBe(true);

    await expect
      .poll(
        () => mock.requests.filter((r) => r.pathname === "/account/task-center").length,
        VISIBLE,
      )
      .toBeGreaterThan(beforeCount);

    await expect(page.locator("#workspace-topbar-tasks-badge")).toHaveText("2", VISIBLE);

    await page.waitForTimeout(200);
    const starSeen = await page.evaluate(() => {
      const win = window as Window & {
        __t5StarSeen?: number;
        __t5Observer?: MutationObserver;
      };
      win.__t5Observer?.disconnect();
      return win.__t5StarSeen ?? 0;
    });
    expect(starSeen).toBe(0);
  } finally {
    await mock.dispose();
  }
});

test("[T5-7] nested deep-link navigation from TransferBatchResult row dialog closes dialog, sheet, and popover cleanly", async ({
  page,
}) => {
  const jobId = "t5-bat-nav";
  const idSeg = toAutomationIdSegment(jobId);
  const mock = await createTaskCenterMock(page.context(), {
    initialTasks: [
      makeBatchWriteTask({
        id: jobId,
        transfer_kind: "supply_batch",
        status: "succeeded",
        failed_count: 0,
        unknown_count: 0,
        can_recover: false,
        business_effect_status: "fully_applied",
        needs_attention: false,
      }),
    ],
  });
  try {
    await stubBasicWorkspaceRoutes(mock);
    mock.setTransferContext(jobId, {
      kind: "supply_batch",
      context: {},
      can_cancel: false,
      can_recover: false,
      resume_state: "not_applicable",
      resume_reason: null,
      preview_expires_at: null,
    });
    mock.setTransferResult(jobId, {
      file_name: "supply_batch.json",
      content_type: "application/json",
      content_base64: Buffer.from(
        JSON.stringify({
          rows: [
            {
              row_id: "r1",
              status: "succeeded",
              message: "供货条款已生效",
              result: {
                offering_id: "off-probe-1",
                sku_name: "西湖龙井礼盒",
                sku_no: "SKU-001",
              },
            },
          ],
        }),
        "utf8",
      ).toString("base64"),
    });

    await page.goto("/workspace");
    const popover = await openTaskBox(page);
    await popover.locator(`#workspace-task-card-${idSeg}-detail`).click();

    const sheet = page.locator('[data-slot="sheet-content"]');
    await expect(sheet).toBeVisible(VISIBLE);

    const detailsBtn = sheet.locator(`#background-jobs-batch-${idSeg}-details`);
    await expect(detailsBtn).toBeVisible(VISIBLE);
    await detailsBtn.click();

    const rowOpenBtn = page.locator(`#background-jobs-batch-${idSeg}-row-r1-open`);
    await expect(rowOpenBtn).toBeVisible(VISIBLE);
    await rowOpenBtn.click();

    await expect(page).toHaveURL(/\/procurement\/supplier-offerings\/off-probe-1/, VISIBLE);
    await expect(page.locator('[data-slot="dialog-content"]')).toHaveCount(0, VISIBLE);
    await expect(sheet).toHaveCount(0, VISIBLE);
    await expect(popover).toHaveCount(0, VISIBLE);
  } finally {
    await mock.dispose();
  }
});

test("[T5-8] RowImport >100 failed-item export paginates completely and detail sheet status tab pagination works", async ({
  page,
}) => {
  const jobId = "t5-row-250";
  const idSeg = toAutomationIdSegment(jobId);
  const mock = await createTaskCenterMock(page.context(), {
    initialTasks: [
      makeRowImportTask({
        id: jobId,
        domain_job_type: "GENERIC_ROW_IMPORT",
        status: "partially_succeeded",
        total_count: 260,
        processed_count: 260,
        success_count: 10,
        failed_count: 250,
        can_download: true,
        business_effect_status: "partially_applied",
      }),
    ],
  });
  try {
    await stubBasicWorkspaceRoutes(mock);
    const items: BackgroundJobItemView[] = [
      ...Array.from({ length: 250 }, (_, i) => ({
        id: `fail-${i + 1}`,
        background_job_id: jobId,
        item_no: i + 1,
        object_type: "record",
        object_id: `OBJ-${String(i + 1).padStart(3, "0")}`,
        worksheet_name: "导入明细",
        source_row_no: i + 2,
        status: "failed",
        result_code: "VALIDATION_ERROR",
        result_summary: `第 ${i + 2} 行校验失败`,
        result_object_type: null,
        result_object_id: null,
      })),
      ...Array.from({ length: 10 }, (_, i) => ({
        id: `ok-${i + 1}`,
        background_job_id: jobId,
        item_no: 251 + i,
        object_type: "record",
        object_id: `OK-${i + 1}`,
        worksheet_name: "导入明细",
        source_row_no: 252 + i,
        status: "success",
        result_code: "OK",
        result_summary: "已导入",
        result_object_type: "record",
        result_object_id: `OK-${i + 1}`,
      })),
    ];
    mock.setJobItems(jobId, items);

    await page.goto("/workspace");
    const popover = await openTaskBox(page);
    await popover.locator(`#workspace-task-card-${idSeg}-detail`).click();

    const sheet = page.locator('[data-slot="sheet-content"]');
    await expect(sheet).toBeVisible(VISIBLE);
    await expect(sheet).toContainText("第 1 页，共 25 页", VISIBLE);

    await sheet.locator("#governance-background-jobs-items-next").click();
    await expect(sheet).toContainText("第 2 页，共 25 页", VISIBLE);
    await expect(sheet).toContainText("第 12 行校验失败", VISIBLE);

    // Switching status tab resets page to 1
    await sheet.locator(`#workspace-task-detail-sheet-filter-${idSeg}-success`).click();
    await expect(sheet).toContainText("已导入", VISIBLE);

    await sheet.locator(`#workspace-task-detail-sheet-filter-${idSeg}-failed`).click();
    await expect(sheet).toContainText("第 1 页，共 25 页", VISIBLE);

    const [download] = await Promise.all([
      page.waitForEvent("download"),
      sheet.locator(`#workspace-task-detail-sheet-download-failures-${idSeg}`).click(),
    ]);

    const itemReqs = mock.requests
      .filter(
        (r) =>
          r.pathname === `/account/background-jobs/${jobId}/items` &&
          r.search.includes("page_size=100"),
      )
      .map((r) => r.search);
    expect(itemReqs).toEqual(
      expect.arrayContaining([
        expect.stringContaining("page=1"),
        expect.stringContaining("page=2"),
        expect.stringContaining("page=3"),
      ]),
    );

    const downloadPath = await download.path();
    expect(downloadPath).toBeTruthy();
    const wb = new ExcelWorkbook();
    await wb.xlsx.readFile(downloadPath!);
    const ws = wb.getWorksheet("失败明细");
    expect(ws).toBeDefined();
    // 1 header row + 250 failed rows = 251
    expect(ws!.rowCount).toBe(251);
    expect(ws!.getRow(2).getCell(2).value).toBe("OBJ-001");
    expect(ws!.getRow(251).getCell(2).value).toBe("OBJ-250");
  } finally {
    await mock.dispose();
  }
});

test("[T5-9] mobile viewport (< md) SupplierPortal delivery falls back to #supplier-portal-sidebar-trigger", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context(), {
    session: "supplier-portal",
  });
  try {
    const now = Math.floor(Date.now() / 1000);
    await mock.on("GET", /^\/supplier-portal\/offerings$/, async (_route, ctx) => {
      await ctx.fulfillJson({
        items: [
          {
            id: "poff-mob-1",
            sku_id: "sku-1",
            sku_no: "SKU-001",
            name: "西湖龙井礼盒",
            sku_name: "西湖龙井礼盒",
            specification: "250g/盒",
            unit_name: "盒",
            writable: true,
            supplier_sku_code: "SUP-SKU-001",
            source_type: "MANUAL",
            status: "ACTIVE",
            version: 1,
            current_revision_no: 1,
            availability_status: "AVAILABLE",
            available_quantity: "50",
            availability_version: 1,
            terms: {
              dropship_supply_price_gross: "95.00",
              bulk_supply_price_gross: "85.00",
              input_tax_rate: "0.13",
              bulk_minimum_order_quantity: "10",
              product_capabilities: [],
              valid_from: "2026-01-01",
              valid_to: null,
            },
            created_at: now,
          },
        ],
        total: 1,
        page: 1,
        page_size: 20,
      });
    });
    await mock.on("POST", /^\/supplier-portal\/batch$/, async (_route, ctx) => {
      const payload = ctx.body as {
        rows?: Array<{ row_id: string }>;
      } | null;
      const reqRows = Array.isArray(payload?.rows) ? payload.rows : [];
      await ctx.fulfillJson({
        valid: true,
        rows: reqRows.map((item) => ({
          row_id: item.row_id,
          status: "valid",
          message: "校验通过",
        })),
      });
    });
    await mock.on(
      "GET",
      /^\/supplier-portal\/data-transfers\/[^/]+\/result$/,
      async (_route, ctx) => {
        await ctx.fulfillJson({
          file_name: "portal_batch.json",
          content_type: "application/json; charset=utf-8",
          content_base64: Buffer.from(
            JSON.stringify({
              rows: [
                {
                  row_id: "mob-r1",
                  status: "succeeded",
                  message: "可供情况已更新",
                },
              ],
            }),
            "utf8",
          ).toString("base64"),
        });
      },
    );

    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/supplier-portal/offerings");

    const sidebarTrigger = page.locator("#supplier-portal-sidebar-trigger");
    await expect(sidebarTrigger).toBeVisible(VISIBLE);
    const expectedTarget = await centerOfLocator(sidebarTrigger);

    await page.locator("#supplier-portal-batch-availability").click();
    await page.locator("#supplier-portal-batch-availability-add-row").click();
    const dialog = page.locator('[role="dialog"]:not([data-slot="toast"])');
    await dialog.getByLabel("公司商品编号").last().fill("SKU-001");
    await dialog.getByLabel("供应商订货编码").last().fill("SUP-SKU-001");
    await dialog.getByLabel("可供数量").last().fill("50");
    await dialog.getByLabel("报送说明").last().fill("移动端同步");

    const submitBtn = page.locator("#supplier-portal-batch-availability-submit");
    await expect(submitBtn).toBeEnabled(VISIBLE);

    const captured = await recordNavDeliveryFlight(
      page,
      async () => {
        await submitBtn.click();
      },
      { timeoutMs: 8_000 },
    );

    expect(euclideanDistance(captured.target, expectedTarget)).toBeLessThanOrEqual(20);
    expect(euclideanDistance(captured.origin, captured.target)).toBeGreaterThan(20);
  } finally {
    await mock.dispose();
  }
});

test("[T5-10] cancelling inquiry_creation_preview via Topnav Box leaves zero destructive alerts while open and across dialog close/reopen", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context());
  try {
    await stubBasicWorkspaceRoutes(mock);
    const now = Math.floor(Date.now() / 1000);
    await mock.on("GET", /^\/admin\/sales-inquiries$/, async (_route, ctx) => {
      await ctx.fulfillJson({
        items: [],
        total: 0,
        page: 1,
        page_size: 20,
        scope_version: "mock-inq-v1",
        scope_summary: "Mock inquiries",
        as_of: new Date().toISOString(),
        ownership_basis: "sales_owner",
        empty_reason: null,
      });
    });
    await mock.on(
      "GET",
      /^\/admin\/(?:customers(?:\/all-authorized)?|customer-options)$/,
      async (_route, ctx) => {
        await ctx.fulfillJson({
          items: [
            {
              id: "cust-1",
              party_id: "party-cust-1",
              legal_name: "测试客户公司",
              short_name: "测试客户",
              customer_no: "C-T510",
              status: "active",
              owner_user_id: "user-admin",
              owner_user_name: "系统管理员",
              collaborator_count: 0,
              scope_tags: ["assigned"],
              version: 1,
              created_at: now,
              updated_at: now,
            },
          ],
          total: 1,
          page: 1,
          page_size: 20,
          scope_version: "mock-cust-v1",
          scope_summary: "Mock customer scope",
          as_of: new Date().toISOString(),
          ownership_basis: "customer_assignment_owner",
          empty_reason: null,
          owner_options: [{ value: "user-admin", label: "系统管理员" }],
        });
      },
    );
    await mock.on("POST", /^\/account\/data-transfers$/, async (_route, ctx) => {
      const body = ctx.body as {
        kind?: string;
        request_id?: string;
      };
      const id = body?.request_id ?? "t5-10-inq-create-prev";
      const created = mock.upsertTask(
        makePreviewImportTask({
          id,
          transfer_kind: body?.kind ?? "inquiry_creation_preview",
          title: "新建询价预览解析",
          status: "running",
          is_active: true,
          can_cancel: true,
          business_effect_status: "not_yet_applied",
        }),
      );
      await ctx.fulfillJson({
        id: created.id,
        job_no: created.task_no,
        job_type: "import",
        domain_job_type: created.domain_job_type,
        status: "running",
        error_summary: null,
        processed_count: 0,
        total_count: 1,
        started_at: created.started_at,
        finished_at: null,
        result_expires_at: null,
        result_file_asset_id: null,
        created_at: created.created_at,
      });
    });

    const wb = new ExcelWorkbook();
    const ws = wb.addWorksheet("商品需求");
    ws.addRow([
      "SKU编码",
      "商品名称",
      "规格",
      "单位",
      "需求数量",
      "销售价",
      "需求备注",
      "单位编码",
    ]);
    ws.addRow(["SKU-001", "西湖龙井礼盒", "250g/盒", "盒", "10", "198", "", "BOX"]);
    const xlsxBuffer = Buffer.from(await wb.xlsx.writeBuffer());

    await page.goto("/sales/inquiries");
    const frame = workPage(page);
    const trigger = frame.locator("#sales-inquiries-import-create");
    await expect(trigger).toBeVisible(VISIBLE);
    await trigger.click();

    const dialog = frame.locator("#sales-inquiry-import-dialog");
    await expect(dialog).toBeVisible(VISIBLE);

    await dialog.locator("#sales-inquiry-import-customer-trigger").click();
    const customerOption = frame.locator("#sales-inquiry-import-customer-option-cust-1");
    await expect(customerOption).toBeVisible(VISIBLE);
    await customerOption.click();

    await dialog.locator("#sales-inquiry-import-file-input").setInputFiles({
      name: "客户选品建单.xlsx",
      mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
      buffer: xlsxBuffer,
    });

    const submitBtn = dialog.locator("#sales-inquiry-import-submit");
    await expect(submitBtn).toBeEnabled(VISIBLE);
    await submitBtn.click();

    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "POST" && r.pathname === "/account/data-transfers",
          ).length,
        VISIBLE,
      )
      .toBe(1);

    // Cancel via host Topnav Box while dialog stays open inside iframe
    const popover = await openTaskBox(page);
    const runningCard = popover
      .locator('[data-task-family="preview_import"][data-task-status="running"]')
      .first();
    await expect(runningCard).toBeVisible(VISIBLE);
    await runningCard.getByRole("button", { name: /取消/ }).click();
    await page.locator("#workspace-tasks-cancel-confirm").click();

    await expect(runningCard).toHaveCount(0, VISIBLE);

    // Wait for waitForTransfer poll to receive status === "cancelled"
    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "GET" && r.pathname.startsWith("/account/data-transfers/"),
          ).length,
        VISIBLE,
      )
      .toBeGreaterThanOrEqual(1);

    // Submit re-enables and no destructive alert or cancellation text appears while open
    await expect(submitBtn).toBeEnabled(VISIBLE);
    await expect(dialog.locator('[data-slot="alert"]')).toHaveCount(0, VISIBLE);
    await expect(dialog).not.toContainText("文件传输任务已取消");

    const frameToasts = await frame.locator('[data-slot="toast"]').allTextContents();
    expect(
      frameToasts.filter((t) => t.includes("文件传输任务已取消") || t.includes("导入失败")),
    ).toEqual([]);

    // Close and reopen dialog: still zero destructive alerts or stale cancellation state
    await dialog.locator("#sales-inquiry-import-cancel").click();
    await expect(dialog).toBeHidden(VISIBLE);

    await trigger.click();
    await expect(dialog).toBeVisible(VISIBLE);
    await expect(dialog.locator('[data-slot="alert"]')).toHaveCount(0, VISIBLE);
    await expect(dialog).not.toContainText("文件传输任务已取消");
  } finally {
    await mock.dispose();
  }
});

test("[T5-11] TaskCenterList deduplicates infinite-query pages when server offset shifts before Load More", async ({
  page,
}) => {
  const now = Math.floor(Date.now() / 1000);
  const initialTasks = Array.from({ length: 60 }, (_, i) =>
    makeExportTask({
      id: `t5-11-task-${String(i + 1).padStart(3, "0")}`,
      title: `分页任务-${i + 1}`,
      status: "succeeded",
      needs_attention: false,
      created_at: now - 100 - i,
    }),
  );
  const mock = await createTaskCenterMock(page.context(), { initialTasks });
  try {
    await stubBasicWorkspaceRoutes(mock);
    await page.goto("/workspace");

    const popover = await openTaskBox(page);
    await expect(popover.locator("[data-task-id]")).toHaveCount(50, VISIBLE);
    const loadMoreBtn = popover.locator("#workspace-tasks-load-more");
    await expect(loadMoreBtn).toBeVisible(VISIBLE);

    // Prepend 1 new task on server WITHOUT pushing SSE so page 2 offset shifts by 1
    mock.upsertTask(
      makeExportTask({
        id: "t5-11-new-prepend",
        title: "新插入任务",
        status: "succeeded",
        needs_attention: false,
        created_at: now,
      }),
    );

    const beforePage2 = mock.requests.filter(
      (r) => r.pathname === "/account/task-center" && r.search.includes("page=2"),
    ).length;

    await loadMoreBtn.click();
    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.pathname === "/account/task-center" && r.search.includes("page=2"),
          ).length,
        VISIBLE,
      )
      .toBeGreaterThan(beforePage2);

    await expect(loadMoreBtn).toBeHidden(VISIBLE);

    const taskIds = await popover
      .locator("[data-task-id]")
      .evaluateAll((els) => els.map((el) => el.getAttribute("data-task-id")));
    const uniqueIds = new Set(taskIds);
    expect(taskIds.length).toBe(60);
    expect(uniqueIds.size).toBe(taskIds.length);
  } finally {
    await mock.dispose();
  }
});

test("[T5-12] cancelling pending supply_batch via Topnav Box reverts rows out of UNKNOWN and clears sessionStorage lock", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context());
  try {
    await stubBasicWorkspaceRoutes(mock);
    const now = Math.floor(Date.now() / 1000);
    await mock.on("GET", /^\/account\/regions$/, async (_r, ctx) => {
      await ctx.fulfillJson([]);
    });
    await mock.on("GET", /^\/admin\/suppliers$/, async (_r, ctx) => {
      await ctx.fulfillJson({
        items: [
          {
            id: "sup-1",
            supplier_no: "SUP-001",
            party_id: "party-sup-1",
            party_no: "P-001",
            legal_name: "杭州测试供应商有限公司",
            short_name: "杭供",
            status: "active",
            version: 1,
            created_at: now,
          },
        ],
        total: 1,
        page: 1,
        page_size: 100,
      });
    });
    await mock.on("GET", /^\/admin\/supplier-offerings$/, async (_r, ctx) => {
      await ctx.fulfillJson({
        items: [
          {
            id: "off-1",
            sku_id: "sku-1",
            sku_no: "SKU-001",
            sku_name: "西湖龙井礼盒",
            product_name: "西湖龙井礼盒",
            supplier_id: "sup-1",
            supplier_name: "杭州测试供应商有限公司",
            supplier_sku_code: "SUP-SKU-001",
            source_type: "MANUAL",
            status: "ACTIVE",
            current_revision_no: 1,
            dropship_supply_price_gross: "95.00",
            bulk_supply_price_gross: "85.00",
            input_tax_rate: "0.13",
            bulk_minimum_order_quantity: "10",
            product_capabilities: [],
            valid_from: "2026-01-01",
            valid_to: null,
            availability_status: "AVAILABLE",
            available_quantity: "100",
            availability_version: 1,
            unit_code: "BOX",
            version: 1,
            created_at: now,
          },
        ],
        total: 1,
        page: 1,
        page_size: 50,
        scope_version: "mock-off-v1",
      });
    });
    await mock.on("GET", /^\/admin\/supplier-offerings\/delivery-templates$/, async (_r, ctx) => {
      await ctx.fulfillJson([]);
    });
    await mock.on("POST", /^\/admin\/supplier-offerings\/batch\/availability$/, async (_r, ctx) => {
      const payload = ctx.body as {
        rows?: Array<{ row_id: string }>;
      } | null;
      const rows = Array.isArray(payload?.rows) ? payload.rows : [];
      await ctx.fulfillJson({
        rows: rows.map((row) => ({
          row_id: row.row_id,
          status: "READY",
          message: "校验通过",
        })),
      });
    });
    await mock.on("POST", /^\/account\/data-transfers$/, async (_r, ctx) => {
      const body = ctx.body as {
        kind?: string;
        request_id?: string;
      };
      const id = body?.request_id ?? `t5-12-${Date.now()}`;
      const created = mock.upsertTask(
        makeBatchWriteTask({
          id,
          transfer_kind: body?.kind ?? "supply_batch",
          title: "批量更新可供情况",
          status: "pending",
          is_active: true,
          can_cancel: true,
          can_recover: false,
          business_effect_status: "not_yet_applied",
        }),
      );
      await ctx.fulfillJson({
        id: created.id,
        job_no: created.task_no,
        job_type: "import",
        domain_job_type: created.domain_job_type,
        status: "pending",
        error_summary: null,
        processed_count: 0,
        total_count: 1,
        started_at: null,
        finished_at: null,
        result_expires_at: null,
        result_file_asset_id: null,
        created_at: created.created_at,
      });
    });

    await page.goto("/procurement/supplier-offerings");
    const frame = workPage(page);
    const offeringRow = frame.locator('tr[data-row-id="off-1"]');
    await expect(offeringRow).toBeVisible(VISIBLE);
    await offeringRow.getByRole("checkbox").check();

    await frame.locator("#supplier-offerings-batch-availability").click();
    const dialog = frame.locator('[role="dialog"]:not([data-slot="toast"])');
    await expect(dialog).toBeVisible(VISIBLE);

    // Validate first so row transitions to READY, then edit quantity slightly and submit
    await dialog.locator("#batch-supply-validate").click();
    await expect(dialog.locator('[role="status"]').first()).toContainText(
      "校验结果已更新",
      VISIBLE,
    );

    const qtyInput = dialog.locator("#batch-supply-off-1-availablequantity");
    await qtyInput.fill("88");

    const submitBtn = dialog.locator("#batch-supply-submit");
    await expect(submitBtn).toBeEnabled(VISIBLE);
    await submitBtn.click();

    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "POST" && r.pathname === "/account/data-transfers",
          ).length,
        VISIBLE,
      )
      .toBe(1);

    // Cancel pending supply_batch via Topnav Box while dialog stays open
    const popover = await openTaskBox(page);
    const pendingCard = popover
      .locator('[data-task-family="batch_write"][data-task-status="pending"]')
      .first();
    await expect(pendingCard).toBeVisible(VISIBLE);
    await pendingCard.getByRole("button", { name: /取消/ }).click();
    await page.locator("#workspace-tasks-cancel-confirm").click();
    await expect(pendingCard).toHaveCount(0, VISIBLE);

    // Wait for waitForTransfer poll to receive status === "cancelled"
    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "GET" && r.pathname.startsWith("/account/data-transfers/"),
          ).length,
        VISIBLE,
      )
      .toBeGreaterThanOrEqual(1);

    // Rows revert out of UNKNOWN, input is editable again, #batch-supply-recover is NOT shown,
    // and sessionStorage has no UNKNOWN rows
    await expect(dialog.locator("#batch-supply-recover")).toHaveCount(0, VISIBLE);
    await expect(dialog.locator('[role="status"]').first()).toContainText(
      "已取消本次后台批量提交，原填写内容已保留",
      VISIBLE,
    );
    await expect(qtyInput).toBeEnabled(VISIBLE);
    await expect(qtyInput).toHaveValue("88");
    await expect(submitBtn).toBeEnabled(VISIBLE);
    await expect(dialog).not.toContainText("连接中断，部分行可能已经保存");

    const storedAfterOpenCancel = await page.evaluate(() => {
      const keys = Object.keys(sessionStorage).filter((k) => k.startsWith("supply-batch-v1:"));
      return keys.map((k) => sessionStorage.getItem(k));
    });
    expect(storedAfterOpenCancel.some((val) => val?.includes('"UNKNOWN"'))).toBe(false);

    // Close popover cleanly before Part 2 interacts with the iframe dialog
    await page.locator("#workspace-topbar-tasks-trigger").click();
    await expect(popover).toBeHidden(VISIBLE);

    // Part 2: Re-submit, click "后台继续并关闭", cancel while closed, then reopen
    await submitBtn.click();
    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "POST" && r.pathname === "/account/data-transfers",
          ).length,
        VISIBLE,
      )
      .toBe(2);

    const bgCloseBtn = dialog.locator("#batch-supply-cancel");
    await expect(bgCloseBtn).toContainText("后台继续并关闭", VISIBLE);
    await bgCloseBtn.click();
    await expect(dialog).toBeHidden(VISIBLE);
    await page.waitForTimeout(150);

    const secondPopover = await openTaskBox(page);
    const secondCard = secondPopover
      .locator('[data-task-family="batch_write"][data-task-status="pending"]')
      .first();
    await expect(secondCard).toBeVisible(VISIBLE);
    await secondCard.getByRole("button", { name: /取消/ }).click();
    await page.locator("#workspace-tasks-cancel-confirm").click();
    await expect(secondCard).toHaveCount(0, VISIBLE);

    await expect
      .poll(async () => {
        return page.evaluate(() => {
          const keys = Object.keys(sessionStorage).filter((k) => k.startsWith("supply-batch-v1:"));
          return keys.some((k) => sessionStorage.getItem(k)?.includes('"UNKNOWN"'));
        });
      }, VISIBLE)
      .toBe(false);

    // Close popover cleanly, ensure row is selected, and reopen BatchSupplyDialog:
    // #batch-supply-recover is NOT shown and rows are editable
    await page.locator("#workspace-topbar-tasks-trigger").click();
    await expect(secondPopover).toBeHidden(VISIBLE);
    const reopenCheckbox = offeringRow.getByRole("checkbox");
    if (!(await reopenCheckbox.isChecked().catch(() => false))) {
      await reopenCheckbox.check();
    }
    await frame.locator("#supplier-offerings-batch-availability").click();
    await expect(dialog).toBeVisible(VISIBLE);
    await expect(dialog.locator("#batch-supply-recover")).toHaveCount(0, VISIBLE);
    await expect(dialog.locator("#batch-supply-off-1-availablequantity")).toBeEnabled(VISIBLE);
  } finally {
    await mock.dispose();
  }
});

test("[T5-13] failed background InquiryImportDialog preview after '后台继续并关闭' leaks zero stale alerts on reopen", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context());
  try {
    await stubBasicWorkspaceRoutes(mock);
    const now = Math.floor(Date.now() / 1000);
    await mock.on("GET", /^\/admin\/sales-inquiries$/, async (_r, ctx) => {
      await ctx.fulfillJson({
        items: [],
        total: 0,
        page: 1,
        page_size: 20,
        scope_version: "mock-inq-v1",
        scope_summary: "Mock inquiries",
        as_of: new Date().toISOString(),
        ownership_basis: "sales_owner",
        empty_reason: null,
      });
    });
    await mock.on(
      "GET",
      /^\/admin\/(?:customers(?:\/all-authorized)?|customer-options)$/,
      async (_r, ctx) => {
        await ctx.fulfillJson({
          items: [
            {
              id: "cust-1",
              party_id: "party-cust-1",
              legal_name: "测试客户公司",
              short_name: "测试客户",
              customer_no: "C-T513",
              status: "active",
              owner_user_id: "user-admin",
              owner_user_name: "系统管理员",
              collaborator_count: 0,
              scope_tags: ["assigned"],
              version: 1,
              created_at: now,
              updated_at: now,
            },
          ],
          total: 1,
          page: 1,
          page_size: 20,
          scope_version: "mock-cust-v1",
          scope_summary: "Mock customer scope",
          as_of: new Date().toISOString(),
          ownership_basis: "customer_assignment_owner",
          empty_reason: null,
          owner_options: [{ value: "user-admin", label: "系统管理员" }],
        });
      },
    );

    let createdJobId = "";
    await mock.on("POST", /^\/account\/data-transfers$/, async (_r, ctx) => {
      const body = ctx.body as {
        kind?: string;
        request_id?: string;
      };
      createdJobId = body?.request_id ?? "t5-13-inq-prev-fail";
      const created = mock.upsertTask(
        makePreviewImportTask({
          id: createdJobId,
          transfer_kind: body?.kind ?? "inquiry_creation_preview",
          title: "新建询价预览解析",
          status: "running",
          is_active: true,
          can_cancel: true,
          business_effect_status: "not_yet_applied",
        }),
      );
      await ctx.fulfillJson({
        id: created.id,
        job_no: created.task_no,
        job_type: "import",
        domain_job_type: created.domain_job_type,
        status: "running",
        error_summary: null,
        processed_count: 0,
        total_count: 1,
        started_at: created.started_at,
        finished_at: null,
        result_expires_at: null,
        result_file_asset_id: null,
        created_at: created.created_at,
      });
    });

    const wb = new ExcelWorkbook();
    const ws = wb.addWorksheet("商品需求");
    ws.addRow(["SKU编码", "商品名称"]);
    ws.addRow(["SKU-001", "西湖龙井礼盒"]);
    const xlsxBuffer = Buffer.from(await wb.xlsx.writeBuffer());

    await page.goto("/sales/inquiries");
    const frame = workPage(page);
    const trigger = frame.locator("#sales-inquiries-import-create");
    await expect(trigger).toBeVisible(VISIBLE);
    await trigger.click();

    const dialog = frame.locator("#sales-inquiry-import-dialog");
    await expect(dialog).toBeVisible(VISIBLE);

    await dialog.locator("#sales-inquiry-import-customer-trigger").click();
    await frame.locator("#sales-inquiry-import-customer-option-cust-1").click();

    await dialog.locator("#sales-inquiry-import-file-input").setInputFiles({
      name: "缺列测试.xlsx",
      mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
      buffer: xlsxBuffer,
    });

    await dialog.locator("#sales-inquiry-import-submit").click();
    await expect.poll(() => createdJobId.length, VISIBLE).toBeGreaterThan(0);

    // Click "后台继续并关闭" while preview is running
    const closeBtn = dialog.locator("#sales-inquiry-import-cancel");
    await expect(closeBtn).toContainText("后台继续并关闭", VISIBLE);
    await closeBtn.click();
    await expect(dialog).toBeHidden(VISIBLE);

    // Transition background preview job to failed while dialog is closed
    mock.transitionTask(
      createdJobId,
      {
        status: "failed",
        is_active: false,
        needs_attention: true,
        resume_state: "unavailable",
        error_summary: "工作簿缺少必填列：需求数量",
      },
      { pushSse: true },
    );

    // Wait for waitForTransfer poll to receive the failed terminal status
    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "GET" && r.pathname === `/account/data-transfers/${createdJobId}`,
          ).length,
        VISIBLE,
      )
      .toBeGreaterThanOrEqual(1);
    await page.waitForTimeout(300);

    // Reopen #sales-inquiry-import-dialog and assert zero stale alerts
    await trigger.click();
    await expect(dialog).toBeVisible(VISIBLE);
    await expect(dialog.locator('[role="alert"], [data-slot="alert"]')).toHaveCount(0, VISIBLE);
    await expect(dialog).not.toContainText("工作簿缺少必填列：需求数量");
  } finally {
    await mock.dispose();
  }
});

test("[T5-14] TaskCenterDetailSheet for cancelled or failed inquiry_preview never renders contradictory preview-ready alerts", async ({
  page,
}) => {
  const cancelledId = "t5-14-cancelled-prev";
  const failedId = "t5-14-failed-prev";
  const mock = await createTaskCenterMock(page.context(), {
    initialTasks: [
      makePreviewImportTask({
        id: cancelledId,
        transfer_kind: "inquiry_preview",
        title: "已取消的询价导入预览",
        status: "cancelled",
        is_active: false,
        needs_attention: false,
        resume_state: "unavailable",
        business_effect_status: "not_yet_applied",
        target_route: "/sales/inquiries/inq-1",
      }),
      makePreviewImportTask({
        id: failedId,
        transfer_kind: "inquiry_preview",
        title: "失败的询价导入预览",
        status: "failed",
        is_active: false,
        needs_attention: true,
        resume_state: "unavailable",
        business_effect_status: "not_yet_applied",
        error_summary: "工作簿缺少必填列：需求数量",
        target_route: "/sales/inquiries/inq-1",
      }),
    ],
  });
  try {
    await stubBasicWorkspaceRoutes(mock);
    mock.setTransferContext(cancelledId, {
      kind: "inquiry_preview",
      context: {
        inquiry_id: "inq-1",
        inquiry_no: "XJ-2026-T514",
        file_name: "cancelled.xlsx",
      },
      can_cancel: false,
      can_recover: false,
      resume_state: "unavailable",
      resume_reason: "尚无可继续处理的预览结果",
      preview_expires_at: null,
    });
    mock.setTransferContext(failedId, {
      kind: "inquiry_preview",
      context: {
        inquiry_id: "inq-1",
        inquiry_no: "XJ-2026-T514",
        file_name: "failed.xlsx",
      },
      can_cancel: false,
      can_recover: false,
      resume_state: "unavailable",
      resume_reason: "尚无可继续处理的预览结果",
      preview_expires_at: null,
    });

    await page.goto("/workspace");
    const popover = await openTaskBox(page);

    // 1. Cancelled preview
    await popover
      .locator(`#workspace-task-card-${toAutomationIdSegment(cancelledId)}-detail`)
      .click();
    const sheet = page.locator('[data-slot="sheet-content"]');
    await expect(sheet).toBeVisible(VISIBLE);
    await expect(sheet).toContainText("已取消解析，未写入任何业务数据", VISIBLE);
    await expect(sheet).not.toContainText("仅完成解析预览");
    await expect(sheet).not.toContainText("请勿重复上传");

    await sheet
      .locator(`#workspace-task-detail-sheet-done-${toAutomationIdSegment(cancelledId)}`)
      .click();
    await expect(sheet).toBeHidden(VISIBLE);

    // 2. Failed preview
    await popover.locator(`#workspace-task-card-${toAutomationIdSegment(failedId)}-detail`).click();
    await expect(sheet).toBeVisible(VISIBLE);
    await expect(sheet).toContainText("解析未完成，未写入任何业务数据", VISIBLE);
    await expect(sheet).not.toContainText("仅完成解析预览");
    await expect(sheet).not.toContainText("请勿重复上传");
  } finally {
    await mock.dispose();
  }
});

test("[T5-15] 409 on POST /account/background-jobs/:id/cancel renders inline alert and single cancel failure toast without duplicate QueryProvider toast", async ({
  page,
}) => {
  const jobId = "t5-15-cancel-409";
  const mock = await createTaskCenterMock(page.context(), {
    initialTasks: [
      makeExportTask({
        id: jobId,
        title: "即将完成的导出",
        status: "running",
        is_active: true,
        can_cancel: true,
      }),
    ],
  });
  try {
    await stubBasicWorkspaceRoutes(mock);
    await mock.on(
      "POST",
      new RegExp(`^\\/account\\/background-jobs\\/${jobId}\\/cancel$`),
      async (_r, ctx) => {
        await ctx.fulfillError(409, "任务已进入终态，无法取消", "TASK_ALREADY_FINISHED");
      },
    );

    await page.goto("/workspace");
    const popover = await openTaskBox(page);
    const card = popover.locator(cardId(jobId));
    await expect(card).toBeVisible(VISIBLE);
    await card.getByRole("button", { name: "取消导出" }).click();
    await page.locator("#workspace-tasks-cancel-confirm").click();

    await expect
      .poll(() => popover.locator('[role="alert"], [data-slot="alert"]').allTextContents(), VISIBLE)
      .toContainEqual(expect.stringContaining("任务已进入终态，无法取消"));

    await page.waitForTimeout(300);
    const hostToasts = await page.locator('[data-slot="toast"]').allTextContents();
    expect(hostToasts.filter((t) => t.includes("取消任务失败"))).toHaveLength(1);
    expect(hostToasts.filter((t) => t.includes("操作暂不能继续"))).toHaveLength(0);
  } finally {
    await mock.dispose();
  }
});

test("[T5-16] reopened BatchSupplyDialog syncs immediately on Topnav cancel and recoveryOnly never re-submits cancelled batch", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context());
  try {
    await stubBasicWorkspaceRoutes(mock);
    const now = Math.floor(Date.now() / 1000);
    await mock.on("GET", /^\/account\/regions$/, async (_r, ctx) => {
      await ctx.fulfillJson([]);
    });
    await mock.on("GET", /^\/admin\/suppliers$/, async (_r, ctx) => {
      await ctx.fulfillJson({
        items: [
          {
            id: "sup-1",
            supplier_no: "SUP-001",
            party_id: "party-sup-1",
            party_no: "P-001",
            legal_name: "杭州测试供应商有限公司",
            short_name: "杭供",
            status: "active",
            version: 1,
            created_at: now,
          },
        ],
        total: 1,
        page: 1,
        page_size: 100,
      });
    });
    await mock.on("GET", /^\/admin\/supplier-offerings$/, async (_r, ctx) => {
      await ctx.fulfillJson({
        items: [
          {
            id: "off-1",
            sku_id: "sku-1",
            sku_no: "SKU-001",
            sku_name: "西湖龙井礼盒",
            product_name: "西湖龙井礼盒",
            supplier_id: "sup-1",
            supplier_name: "杭州测试供应商有限公司",
            supplier_sku_code: "SUP-SKU-001",
            source_type: "MANUAL",
            status: "ACTIVE",
            current_revision_no: 1,
            dropship_supply_price_gross: "95.00",
            bulk_supply_price_gross: "85.00",
            input_tax_rate: "0.13",
            bulk_minimum_order_quantity: "10",
            product_capabilities: [],
            valid_from: "2026-01-01",
            valid_to: null,
            availability_status: "AVAILABLE",
            available_quantity: "100",
            availability_version: 1,
            unit_code: "BOX",
            version: 1,
            created_at: now,
          },
        ],
        total: 1,
        page: 1,
        page_size: 50,
        scope_version: "mock-off-v1",
      });
    });
    await mock.on("GET", /^\/admin\/supplier-offerings\/delivery-templates$/, async (_r, ctx) => {
      await ctx.fulfillJson([]);
    });
    await mock.on("POST", /^\/admin\/supplier-offerings\/batch\/availability$/, async (_r, ctx) => {
      const payload = ctx.body as {
        rows?: Array<{ row_id: string }>;
      } | null;
      const rows = Array.isArray(payload?.rows) ? payload.rows : [];
      await ctx.fulfillJson({
        rows: rows.map((row) => ({
          row_id: row.row_id,
          status: "READY",
          message: "校验通过",
        })),
      });
    });

    const createdIds: string[] = [];
    await mock.on("POST", /^\/account\/data-transfers$/, async (_r, ctx) => {
      const body = ctx.body as {
        kind?: string;
        request_id?: string;
      };
      const id = `t5-16-batch-${createdIds.length + 1}`;
      createdIds.push(id);
      const created = mock.upsertTask(
        makeBatchWriteTask({
          id,
          transfer_kind: body?.kind ?? "supply_batch",
          title: "批量更新可供情况",
          status: "pending",
          is_active: true,
          can_cancel: true,
          can_recover: false,
          business_effect_status: "not_yet_applied",
        }),
      );
      await ctx.fulfillJson({
        id: created.id,
        job_no: created.task_no,
        job_type: "import",
        domain_job_type: created.domain_job_type,
        status: "pending",
        error_summary: null,
        processed_count: 0,
        total_count: 1,
        started_at: null,
        finished_at: null,
        result_expires_at: null,
        result_file_asset_id: null,
        created_at: created.created_at,
      });
    });

    await page.goto("/procurement/supplier-offerings");
    const frame = workPage(page);
    const offeringRow = frame.locator('tr[data-row-id="off-1"]');
    await expect(offeringRow).toBeVisible(VISIBLE);
    await offeringRow.getByRole("checkbox").check();

    // Part A: Submit -> "后台继续并关闭" -> Reopen while pending -> Cancel via Topnav Box
    await frame.locator("#supplier-offerings-batch-availability").click();
    const dialog = frame.locator('[role="dialog"]:not([data-slot="toast"])');
    await expect(dialog).toBeVisible(VISIBLE);

    const qtyInput = dialog.locator("#batch-supply-off-1-availablequantity");
    await qtyInput.fill("77");
    await dialog.locator("#batch-supply-submit").click();

    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "POST" && r.pathname === "/account/data-transfers",
          ).length,
        VISIBLE,
      )
      .toBe(1);

    const bgCloseBtn = dialog.locator("#batch-supply-cancel");
    await expect(bgCloseBtn).toContainText("后台继续并关闭", VISIBLE);
    await bgCloseBtn.click();
    await expect(dialog).toBeHidden(VISIBLE);

    const rowCheckbox = offeringRow.getByRole("checkbox");
    if (!(await rowCheckbox.isChecked().catch(() => false))) {
      await rowCheckbox.check();
    }
    await frame.locator("#supplier-offerings-batch-availability").click();
    await expect(dialog).toBeVisible(VISIBLE);
    await expect(dialog.locator("#batch-supply-recover")).toBeVisible(VISIBLE);
    await expect(qtyInput).toBeDisabled(VISIBLE);

    const popover = await openTaskBox(page);
    const pendingCard = popover
      .locator('[data-task-family="batch_write"][data-task-status="pending"]')
      .first();
    await expect(pendingCard).toBeVisible(VISIBLE);
    await pendingCard.getByRole("button", { name: /取消/ }).click();
    await page.locator("#workspace-tasks-cancel-confirm").click();
    await expect(pendingCard).toHaveCount(0, VISIBLE);

    // Reopened open dialog immediately unlocks out of UNKNOWN with 0 additional POSTs
    await expect(dialog.locator("#batch-supply-recover")).toHaveCount(0, VISIBLE);
    await expect(qtyInput).toBeEnabled(VISIBLE);
    await expect(qtyInput).toHaveValue("77");
    await expect(dialog.locator('[role="status"]').first()).toContainText(
      "已取消本次后台批量提交，原填写内容已保留",
      VISIBLE,
    );
    expect(
      mock.requests.filter((r) => r.method === "POST" && r.pathname === "/account/data-transfers"),
    ).toHaveLength(1);

    // Close popover cleanly before Part B
    await page.locator("#workspace-topbar-tasks-trigger").click();
    await expect(popover).toBeHidden(VISIBLE);

    // Dismiss any stacked host toasts at bottom-right so they don't intercept #batch-supply-submit
    const hostToastCloses = page.locator('[data-slot="toast-close"]');
    for (let i = 0; i < 6; i++) {
      const count = await hostToastCloses.count();
      if (count === 0) break;
      await hostToastCloses
        .first()
        .click({ timeout: 2_000 })
        .catch(() => {});
    }

    // Part B: Clicking #batch-supply-recover on a cancelled persisted batch before background sync
    // verifies status via GET /account/data-transfers/:id and NEVER sends a duplicate POST
    await qtyInput.fill("66");
    await dialog.locator("#batch-supply-submit").click();
    await expect
      .poll(
        () =>
          mock.requests.filter(
            (r) => r.method === "POST" && r.pathname === "/account/data-transfers",
          ).length,
        VISIBLE,
      )
      .toBe(2);

    await expect(bgCloseBtn).toContainText("后台继续并关闭", VISIBLE);
    await bgCloseBtn.click();
    await expect(dialog).toBeHidden(VISIBLE);

    if (!(await rowCheckbox.isChecked().catch(() => false))) {
      await rowCheckbox.check();
    }
    await frame.locator("#supplier-offerings-batch-availability").click();
    await expect(dialog).toBeVisible(VISIBLE);
    const recoverBtn = dialog.locator("#batch-supply-recover");
    await expect(recoverBtn).toBeVisible(VISIBLE);

    for (let i = 0; i < 6; i++) {
      const count = await hostToastCloses.count();
      if (count === 0) break;
      await hostToastCloses
        .first()
        .click({ timeout: 2_000 })
        .catch(() => {});
    }

    // Transition second batch to cancelled on server right before user clicks #batch-supply-recover
    mock.transitionTask(
      createdIds[1]!,
      {
        status: "cancelled",
        is_active: false,
        can_cancel: false,
        stage: "cancelled",
        stage_label: "已取消",
      },
      { pushSse: false },
    );
    await recoverBtn.click();

    await expect(recoverBtn).toHaveCount(0, VISIBLE);
    await expect(qtyInput).toBeEnabled(VISIBLE);
    await expect(qtyInput).toHaveValue("66");
    await expect(dialog.locator('[role="status"]').first()).toContainText(
      "已取消本次后台批量提交，原填写内容已保留",
      VISIBLE,
    );
    expect(
      mock.requests.filter((r) => r.method === "POST" && r.pathname === "/account/data-transfers"),
    ).toHaveLength(2);
  } finally {
    await mock.dispose();
  }
});

test("[T5-17] non-admin CUSTOMER_IMPORT toast '查看任务' opens #workspace-tasks-popover instead of empty /account/data-transfers", async ({
  page,
}) => {
  const mock = await createTaskCenterMock(page.context(), {
    profile: {
      userid: "sales-t517",
      account: "xiaoshou_t517",
      name: "销售员",
      role_ids: ["role-sales"],
      permissions: ["customer:list", "customer:create"],
    },
  });
  try {
    await stubBasicWorkspaceRoutes(mock);
    const now = Math.floor(Date.now() / 1000);
    await mock.on("GET", /^\/admin\/customers$/, async (_r, ctx) => {
      await ctx.fulfillJson({
        items: [],
        total: 0,
        page: 1,
        page_size: 20,
        scope_version: "mock-cust-v1",
        scope_summary: "Mock customers",
        as_of: new Date().toISOString(),
        ownership_basis: "customer_assignment_owner",
        empty_reason: null,
        owner_options: [],
      });
    });

    const importJobId = "t5-17-cust-import";
    await mock.on("POST", /^\/admin\/customers\/import\/jobs$/, async (_r, ctx) => {
      const created = mock.upsertTask(
        makeRowImportTask({
          id: importJobId,
          domain_job_type: "CUSTOMER_IMPORT",
          title: "客户导入",
          file_name: "customers-t517.xlsx",
          status: "running",
          is_active: true,
          can_cancel: true,
          total_count: 1,
          processed_count: 0,
          success_count: 0,
          failed_count: 0,
          created_at: now,
        }),
      );
      await ctx.fulfillJson({
        id: created.id,
        job_no: created.task_no,
        job_type: "import",
        domain_job_type: "CUSTOMER_IMPORT",
        domain_job_id: null,
        selection_snapshot_id: null,
        requested_by: "sales-t517",
        status: "running",
        total_count: 1,
        processed_count: 0,
        success_count: 0,
        skipped_count: 0,
        failed_count: 0,
        started_at: now,
        finished_at: null,
        last_progress_at: now,
        result_expires_at: null,
        result_file_asset_id: null,
        error_summary: null,
        version: 1,
        created_at: now,
      });
    });

    const wb = new ExcelWorkbook();
    const ws = wb.addWorksheet("客户");
    ws.addRow(["客户名称", "客户简称", "统一社会信用代码"]);
    ws.addRow(["T517 测试客户有限公司", "T517客户", ""]);
    const xlsxBuffer = Buffer.from(await wb.xlsx.writeBuffer());

    await page.goto("/sales/customers");
    const frame = workPage(page);
    const importBtn = frame.locator("#customers-directory-import");
    await expect(importBtn).toBeVisible(VISIBLE);
    await importBtn.click();

    await frame.locator("#customers-import-file").setInputFiles({
      name: "customers-t517.xlsx",
      mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
      buffer: xlsxBuffer,
    });

    const submitBtn = frame.locator("#customers-import-submit");
    await expect(submitBtn).toBeEnabled(VISIBLE);
    await submitBtn.click();

    const toast = frame.locator('[data-slot="toast"]').filter({ hasText: "客户导入任务已提交" });
    await expect(toast).toBeVisible(VISIBLE);
    await toast.getByRole("button", { name: "查看任务" }).click();

    // Must NOT navigate away to /account/data-transfers; instead opens host #workspace-tasks-popover
    await expect(page).toHaveURL(/\/sales\/customers/, VISIBLE);
    const popover = page.locator("#workspace-tasks-popover");
    await expect(popover).toBeVisible(VISIBLE);
    await expect(
      popover.locator(`#workspace-task-card-${toAutomationIdSegment(importJobId)}`),
    ).toBeVisible(VISIBLE);
    expect(
      mock.requests.filter((r) => r.method === "GET" && r.pathname === "/account/data-transfers"),
    ).toHaveLength(0);
  } finally {
    await mock.dispose();
  }
});
