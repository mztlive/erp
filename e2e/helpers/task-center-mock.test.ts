import { createServer, type Server } from "node:http"
import type { AddressInfo } from "node:net"

import { expect, test } from "@playwright/test"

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
    type TaskCenterListResponse,
} from "./task-center-mock"

async function startHtmlPage(): Promise<{ url: string; close: () => Promise<void> }> {
    const server: Server = createServer((_req, res) => {
        res.writeHead(200, { "content-type": "text/html; charset=utf-8" })
        res.end("<!doctype html><html><body>task-center-mock self-test</body></html>")
    })
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve))
    const port = (server.address() as AddressInfo).port
    return {
        url: `http://127.0.0.1:${port}/`,
        close: async () => {
            server.closeAllConnections()
            await new Promise<void>((resolve, reject) =>
                server.close((error) => (error ? reject(error) : resolve())),
            )
        },
    }
}

test("handles CORS OPTIONS preflight, ApiResponse envelope, unmocked abort, and mock.on override", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        await mock.on("POST", /^\/admin\/custom-ping$/, async (_route, ctx) => {
            await ctx.fulfillJson({
                pong: true,
                query: ctx.url.searchParams.get("k"),
                body: ctx.body,
            })
        })

        const page = await context.newPage()
        await page.goto(html.url)

        const optionsStatus = await page.evaluate(async (origin) => {
            const res = await fetch(`${origin}/account/task-center`, {
                method: "OPTIONS",
            })
            return res.status
        }, mock.apiOrigin)
        expect(optionsStatus).toBe(204)
        expect(mock.preflights).toContain("/account/task-center")

        const customRes = await page.evaluate(async (origin) => {
            const res = await fetch(`${origin}/admin/custom-ping?k=ok`, {
                method: "POST",
                headers: {
                    authorization: "Bearer mock-admin-jwt",
                    "content-type": "application/json",
                    "x-custom-cors": "1",
                },
                body: JSON.stringify({ hello: "world" }),
            })
            return res.json()
        }, mock.apiOrigin)

        expect(customRes).toEqual({
            status: 200,
            errorMessage: "",
            data: { pong: true, query: "ok", body: { hello: "world" } },
            success: true,
        })

        const leaked = await page.evaluate(async (origin) => {
            try {
                await fetch(`${origin}/unmocked/endpoint`)
                return false
            } catch {
                return true
            }
        }, mock.apiOrigin)
        expect(leaked).toBe(true)
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("filters GET /account/task-center by active_only, family, and computes active_count & attention_count", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        mock.upsertTask(makeExportTask({ id: "t-exp-run", status: "running" }))
        mock.upsertTask(makeExportTask({ id: "t-exp-done", status: "succeeded" }))
        mock.upsertTask(makePreviewImportTask({ id: "t-prev", status: "succeeded" }))
        mock.upsertTask(makeBatchWriteTask({ id: "t-batch", unknown_count: 2 }))
        mock.upsertTask(makeRowImportTask({ id: "t-imp-run", status: "running" }))
        mock.upsertTask(makeBusinessTask({ id: "t-biz-fail", status: "failed" }))
        mock.upsertTask(makeContractImportTask({ id: "t-ctr", status: "review_pending" }))
        mock.upsertTask(makeAdoptionBatchTask({ id: "t-adp", status: "succeeded", business_effect_status: "fully_applied" }))
        mock.upsertTask(makeSelectionPrepareTask({ id: "t-sel", status: "pending" }))

        const page = await context.newPage()
        await page.goto(html.url)

        const all = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/account/task-center?page=1&page_size=20`)
            return r.json()
        }, mock.apiOrigin)
        const allData = all.data as TaskCenterListResponse
        expect(allData.total).toBe(9)
        // Active: t-exp-run, t-imp-run, t-sel => 3
        expect(allData.active_count).toBe(3)
        // Attention: t-prev (not_yet_applied), t-batch (unknown_needs_reconcile), t-biz-fail (failed), t-ctr (review_pending) => 4
        expect(allData.attention_count).toBe(4)

        const activeOnly = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/account/task-center?active_only=true`)
            return r.json()
        }, mock.apiOrigin)
        const activeData = activeOnly.data as TaskCenterListResponse
        expect(activeData.items.map((i) => i.id).sort()).toEqual([
            "t-exp-run",
            "t-imp-run",
            "t-sel",
        ])
        expect(activeData.active_count).toBe(3)
        expect(activeData.attention_count).toBe(4)

        const attentionOnly = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/account/task-center?attention_only=true`)
            return r.json()
        }, mock.apiOrigin)
        const attentionData = attentionOnly.data as TaskCenterListResponse
        expect(attentionData.items.map((i) => i.id).sort()).toEqual([
            "t-batch",
            "t-biz-fail",
            "t-ctr",
            "t-prev",
        ])
        expect(attentionData.total).toBe(4)
        expect(attentionData.active_count).toBe(3)
        expect(attentionData.attention_count).toBe(4)

        const previewsOnly = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/account/task-center?family=preview_import`)
            return r.json()
        }, mock.apiOrigin)
        expect(
            (previewsOnly.data as TaskCenterListResponse).items.map((i) => i.id).sort(),
        ).toEqual(["t-ctr", "t-prev"])

        const single = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/account/task-center/contract_import/t-ctr`)
            return r.json()
        }, mock.apiOrigin)
        expect(single.data.id).toBe("t-ctr")
        expect(single.data.source).toBe("contract_import")
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("non-admin profile gets 200 on /account/task-center and 403 on /admin/background-jobs", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context, {
        profile: {
            userid: "user-sales",
            account: "xiaoshou",
            name: "销售测试",
            role_ids: ["role-sales"],
            permissions: ["customer:list", "sales_order:list"],
        },
    })
    try {
        mock.upsertTask(makeExportTask({ id: "own-task", status: "running" }), {
            ownerId: "user-sales",
        })
        mock.upsertTask(makeExportTask({ id: "other-task", status: "running" }), {
            ownerId: "user-other",
        })

        const page = await context.newPage()
        await page.goto(html.url)

        const res = await page.evaluate(async (origin) => {
            const tc = await fetch(`${origin}/account/task-center`)
            const adm = await fetch(`${origin}/admin/background-jobs?page=1&page_size=20`)
            return {
                tcStatus: tc.status,
                tcBody: await tc.json(),
                admStatus: adm.status,
                admBody: await adm.json(),
            }
        }, mock.apiOrigin)

        expect(res.tcStatus).toBe(200)
        expect((res.tcBody.data as TaskCenterListResponse).items.map((i) => i.id)).toEqual([
            "own-task",
        ])
        expect(res.admStatus).toBe(403)
        expect(res.admBody.success).toBe(false)
        expect(res.admBody.requiredPermission).toBe("background_job:list")
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("POST /account/background-jobs/:id/cancel enforces ownership and cancellable state", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context, {
        profile: { userid: "user-op", permissions: ["customer:list"] },
    })
    try {
        mock.upsertTask(
            makeRowImportTask({
                id: "job-cancellable",
                status: "running",
                processed_count: 15,
                can_cancel: true,
            }),
            { ownerId: "user-op" },
        )
        mock.upsertTask(
            makeExportTask({
                id: "job-done",
                status: "succeeded",
                can_cancel: false,
            }),
            { ownerId: "user-op" },
        )
        mock.upsertTask(
            makeRowImportTask({
                id: "job-foreign",
                status: "running",
                can_cancel: true,
            }),
            { ownerId: "user-someone-else" },
        )

        const page = await context.newPage()
        await page.goto(html.url)

        const cancelOk = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/account/background-jobs/job-cancellable/cancel`, {
                method: "POST",
            })
            return { status: r.status, body: await r.json() }
        }, mock.apiOrigin)
        expect(cancelOk.status).toBe(200)
        expect(cancelOk.body.data.status).toBe("cancelled")
        expect(mock.getTask("job-cancellable")?.status).toBe("cancelled")
        expect(mock.getTask("job-cancellable")?.is_active).toBe(false)
        expect(mock.getTask("job-cancellable")?.business_effect_status).toBe(
            "partially_applied",
        )

        const cancelDone = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/account/background-jobs/job-done/cancel`, {
                method: "POST",
            })
            return { status: r.status, body: await r.json() }
        }, mock.apiOrigin)
        expect(cancelDone.status).toBe(422)
        expect(cancelDone.body.success).toBe(false)

        const cancelForeign = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/account/background-jobs/job-foreign/cancel`, {
                method: "POST",
            })
            return { status: r.status, body: await r.json() }
        }, mock.apiOrigin)
        expect(cancelForeign.status).toBe(403)
        expect(cancelForeign.body.success).toBe(false)
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("GET /account/background-jobs/:id/items and /admin/background-jobs/:id/items filter & paginate", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        mock.upsertTask(makeRowImportTask({ id: "job-items-1", status: "partially_succeeded", failed_count: 2 }))
        mock.setJobItems("job-items-1", [
            {
                id: "item-1",
                background_job_id: "job-items-1",
                item_no: 1,
                object_type: "product",
                object_id: "p-1",
                worksheet_name: "商品",
                source_row_no: 2,
                status: "succeeded",
                result_code: "OK",
                result_summary: "已导入",
                result_object_type: "product",
                result_object_id: "p-1",
            },
            {
                id: "item-2",
                background_job_id: "job-items-1",
                item_no: 2,
                object_type: "product",
                object_id: null,
                worksheet_name: "商品",
                source_row_no: 3,
                status: "failed",
                result_code: "INVALID_UNIT",
                result_summary: "计量单位不存在",
                result_object_type: null,
                result_object_id: null,
            },
        ])

        const page = await context.newPage()
        await page.goto(html.url)

        const failedOnly = await page.evaluate(async (origin) => {
            const r = await fetch(
                `${origin}/account/background-jobs/job-items-1/items?status=failed&page=1&page_size=10`,
            )
            return r.json()
        }, mock.apiOrigin)
        expect(failedOnly.data.total).toBe(1)
        expect(failedOnly.data.items[0].id).toBe("item-2")

        const adminList = await page.evaluate(async (origin) => {
            const r = await fetch(`${origin}/admin/background-jobs?page=1&page_size=10`)
            return { status: r.status, body: await r.json() }
        }, mock.apiOrigin)
        expect(adminList.status).toBe(200)
        expect(adminList.body.data.items.length).toBe(1)
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("GET /account/data-transfers/:id/result and POST /recover handle payload & guards", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        mock.upsertTask(makeExportTask({ id: "dt-exp", status: "succeeded" }))
        mock.setTransferResult("dt-exp", {
            file_name: "pool.csv",
            content_type: "text/csv; charset=utf-8",
            content_base64: Buffer.from("sku,name\nSKU1,测试商品\n", "utf8").toString(
                "base64",
            ),
            metadata: { row_count: 1 },
        })
        mock.upsertTask(makeBatchWriteTask({ id: "dt-batch", unknown_count: 2, can_recover: true }))

        const page = await context.newPage()
        await page.goto(html.url)

        const result = await page.evaluate(async (origin) => {
            const res = await fetch(`${origin}/account/data-transfers/dt-exp/result`)
            const json = await res.json()
            const bytes = Uint8Array.from(atob(json.data.content_base64), (c) =>
                c.charCodeAt(0),
            )
            const text = new TextDecoder("utf-8").decode(bytes)
            const recoverOk = await fetch(`${origin}/account/data-transfers/dt-batch/recover`, {
                method: "POST",
            })
            const recoverDenied = await fetch(`${origin}/account/data-transfers/dt-exp/recover`, {
                method: "POST",
            })
            return {
                fileName: json.data.file_name,
                text,
                recoverOkStatus: recoverOk.status,
                recoverOkBody: await recoverOk.json(),
                recoverDeniedStatus: recoverDenied.status,
            }
        }, mock.apiOrigin)

        expect(result.fileName).toBe("pool.csv")
        expect(result.text).toBe("sku,name\nSKU1,测试商品\n")
        expect(result.recoverOkStatus).toBe(200)
        expect(result.recoverOkBody.data.file_name).toContain("recover.json")
        expect(result.recoverDeniedStatus).toBe(409)
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("streams real Chromium fetch SSE snapshot and live pushSseRefresh frames via TextDecoderStream", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        mock.upsertTask(makeExportTask({ id: "sse-job", status: "running" }))
        const page = await context.newPage()
        await page.goto(html.url)

        await page.evaluate((origin) => {
            const events: Array<{ event: string; data: unknown }> = []
            const ctrl = new AbortController()
            ;(window as unknown as { __sseEvents: typeof events; __sseAbort: AbortController }).__sseEvents =
                events
            ;(window as unknown as { __sseAbort: AbortController }).__sseAbort = ctrl

            void (async () => {
                const response = await fetch(`${origin}/account/notifications/events`, {
                    headers: { Accept: "text/event-stream" },
                    signal: ctrl.signal,
                })
                const reader = response.body!
                    .pipeThrough(new TextDecoderStream())
                    .getReader()
                let buffer = ""
                while (true) {
                    const { value, done } = await reader.read()
                    if (done) break
                    buffer += value.replaceAll("\r\n", "\n")
                    let idx: number
                    while ((idx = buffer.indexOf("\n\n")) >= 0) {
                        const frame = buffer.slice(0, idx)
                        buffer = buffer.slice(idx + 2)
                        const lines = frame.split("\n")
                        const event =
                            lines.find((l) => l.startsWith("event:"))?.slice(6).trim() ??
                            "message"
                        const dataRaw = lines
                            .filter((l) => l.startsWith("data:"))
                            .map((l) => l.slice(5).trimStart())
                            .join("\n")
                        events.push({ event, data: JSON.parse(dataRaw) })
                    }
                }
            })()
        }, mock.apiOrigin)

        await expect
            .poll(async () =>
                page.evaluate(
                    () =>
                        (
                            window as unknown as {
                                __sseEvents?: Array<{ event: string; data: unknown }>
                            }
                        ).__sseEvents?.length ?? 0,
                ),
            )
            .toBeGreaterThanOrEqual(1)

        expect(mock.sseConnectionCount()).toBe(1)

        mock.transitionTask("sse-job", {
            status: "succeeded",
            can_download: true,
        })

        await expect
            .poll(async () =>
                page.evaluate(
                    () =>
                        (
                            window as unknown as {
                                __sseEvents?: Array<{ event: string; data: unknown }>
                            }
                        ).__sseEvents ?? [],
                ),
            )
            .toEqual([
                { event: "snapshot", data: { unread_count: 0, todo_count: 0, topics: [] } },
                { event: "refresh", data: { topics: ["jobs"] } },
            ])

        await page.evaluate(() => {
            ;(window as unknown as { __sseAbort?: AbortController }).__sseAbort?.abort()
        })
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("supports setSseErrorMode, closeSseConnections, recovery, and dispose cleanup", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        const page = await context.newPage()
        await page.goto(html.url)

        mock.setSseErrorMode(true)
        const errStatus = await page.evaluate(async (origin) => {
            const res = await fetch(`${origin}/account/notifications/events`)
            return res.status
        }, mock.apiOrigin)
        expect(errStatus).toBe(503)

        mock.setSseErrorMode(false)
        const okCheck = await page.evaluate(async (origin) => {
            const ctrl = new AbortController()
            const res = await fetch(`${origin}/account/notifications/events`, {
                signal: ctrl.signal,
            })
            const reader = res.body!.pipeThrough(new TextDecoderStream()).getReader()
            const chunk = await reader.read()
            ctrl.abort()
            return {
                status: res.status,
                contentType: res.headers.get("content-type"),
                firstChunk: chunk.value ?? "",
            }
        }, mock.apiOrigin)
        expect(okCheck.status).toBe(200)
        expect(okCheck.contentType).toContain("text/event-stream")
        expect(okCheck.firstChunk).toContain("event: snapshot")

        mock.closeSseConnections()
        expect(mock.sseConnectionCount()).toBe(0)
    } finally {
        await mock.dispose()
    }

    // After dispose(), direct fetch to sseUrl must fail because server is closed
    await expect(fetch(mock.sseUrl)).rejects.toThrow()
    await html.close()
})

test("seeds localStorage session token for admin and supplier-portal", async ({
    browser,
}) => {
    const html = await startHtmlPage()
    const portalContext = await browser.newContext()
    const portalMock = await createTaskCenterMock(portalContext, {
        session: "supplier-portal",
        portalToken: "portal-token-xyz",
        portalProfile: { name: "门户测试账号", role: "read_only" },
    })
    try {
        const page = await portalContext.newPage()
        await page.goto(html.url)

        const check = await page.evaluate(async (origin) => {
            const token = window.localStorage.getItem("erp.supplier-portal.token")
            const res = await fetch(`${origin}/supplier-portal/session`)
            return { token, session: await res.json() }
        }, portalMock.apiOrigin)

        expect(check.token).toBe("portal-token-xyz")
        expect(check.session.data.name).toBe("门户测试账号")
        expect(check.session.data.role).toBe("read_only")
    } finally {
        await portalMock.dispose()
        await portalContext.close()
        await html.close()
    }
})

test("emits Unix epoch seconds on TaskCenterItemView and BackgroundJobView (normalizing ISO seeds too)", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const isoExpire = "2026-12-03T12:00:00.000Z"
    const expectedExpireSec = Math.floor(Date.parse(isoExpire) / 1000)
    const mock = await createTaskCenterMock(context, {
        initialTasks: [
            makeExportTask({
                id: "ts-exp",
                status: "succeeded",
                result_expires_at: isoExpire,
            }),
            makeRowImportTask({
                id: "ts-imp",
                status: "running",
            }),
        ],
    })
    try {
        const page = await context.newPage()
        await page.goto(html.url)

        const res = await page.evaluate(async (origin) => {
            const tc = await fetch(`${origin}/account/task-center`).then((r) =>
                r.json(),
            )
            const adm = await fetch(`${origin}/admin/background-jobs`).then(
                (r) => r.json(),
            )
            return { tc: tc.data, adm: adm.data }
        }, mock.apiOrigin)

        const expTask = (res.tc as TaskCenterListResponse).items.find(
            (t) => t.id === "ts-exp",
        )!
        expect(typeof expTask.created_at).toBe("number")
        expect(expTask.created_at).toBeLessThan(10_000_000_000)
        expect(typeof expTask.started_at).toBe("number")
        expect(typeof expTask.finished_at).toBe("number")
        expect(expTask.result_expires_at).toBe(expectedExpireSec)

        const transitioned = mock.transitionTask("ts-imp", {
            status: "succeeded",
            result_expires_at: expectedExpireSec + 60,
        })
        expect(typeof transitioned.finished_at).toBe("number")
        expect(transitioned.finished_at!).toBeLessThan(10_000_000_000)
        expect(transitioned.result_expires_at).toBe(expectedExpireSec + 60)

        const admExp = (
            res.adm.items as Array<{
                id: string
                created_at: number
                result_expires_at: number | null
                last_progress_at: number | null
            }>
        ).find((j) => j.id === "ts-exp")!
        expect(admExp.created_at).toBeLessThan(10_000_000_000)
        expect(admExp.result_expires_at).toBe(expectedExpireSec)
        expect(admExp.last_progress_at!).toBeLessThan(10_000_000_000)
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("dispose() is idempotent across repeated and concurrent calls", async ({
    context,
}) => {
    const mock = await createTaskCenterMock(context)
    await mock.dispose()
    await mock.dispose()
    await Promise.all([mock.dispose(), mock.dispose()])
    await expect(fetch(mock.sseUrl)).rejects.toThrow()
})

test("maps toBackgroundJobView.job_type to erp-client JobType values and filters GET /admin/background-jobs?job_type=...", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        mock.upsertTask(makeExportTask({ id: "jt-exp" }))
        mock.upsertTask(makePreviewImportTask({ id: "jt-prev" }))
        mock.upsertTask(makeRowImportTask({ id: "jt-row" }))
        mock.upsertTask(
            makeRowImportTask({
                id: "jt-legacy",
                domain_job_type: "LEGACY_IMPORT",
            }),
        )
        mock.upsertTask(makeBatchWriteTask({ id: "jt-batch" }))
        mock.upsertTask(
            makeBusinessTask({
                id: "jt-health",
                domain_job_type: "SUPPLIER_HEALTH_CHECK",
            }),
        )
        mock.upsertTask(
            makeBusinessTask({
                id: "jt-sync",
                domain_job_type: "SUPPLIER_CATALOG_SYNC",
            }),
        )

        const page = await context.newPage()
        await page.goto(html.url)

        const res = await page.evaluate(async (origin) => {
            const get = (path: string) =>
                fetch(`${origin}${path}`).then((r) => r.json())
            return {
                all: await get("/admin/background-jobs?page=1&page_size=20"),
                imports: await get("/admin/background-jobs?job_type=import"),
                exports: await get("/admin/background-jobs?job_type=export"),
                batches: await get("/admin/background-jobs?job_type=batch"),
                reconciliations: await get(
                    "/admin/background-jobs?job_type=reconciliation",
                ),
                syncs: await get("/admin/background-jobs?job_type=sync"),
            }
        }, mock.apiOrigin)

        const typeById = Object.fromEntries(
            (
                res.all.data.items as Array<{ id: string; job_type: string }>
            ).map((j) => [j.id, j.job_type]),
        )
        expect(typeById).toEqual({
            "jt-exp": "export",
            "jt-prev": "import",
            "jt-row": "import",
            "jt-legacy": "import",
            "jt-batch": "batch",
            "jt-health": "reconciliation",
            "jt-sync": "sync",
        })

        expect(
            (res.imports.data.items as Array<{ id: string }>)
                .map((i) => i.id)
                .sort(),
        ).toEqual(["jt-legacy", "jt-prev", "jt-row"])
        expect(
            (res.exports.data.items as Array<{ id: string }>).map((i) => i.id),
        ).toEqual(["jt-exp"])
        expect(
            (res.batches.data.items as Array<{ id: string }>).map((i) => i.id),
        ).toEqual(["jt-batch"])
        expect(
            (res.reconciliations.data.items as Array<{ id: string }>).map(
                (i) => i.id,
            ),
        ).toEqual(["jt-health"])
        expect(
            (res.syncs.data.items as Array<{ id: string }>).map((i) => i.id),
        ).toEqual(["jt-sync"])
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("truncates fractional page/page_size and parses multipart FormData on POST /account/data-transfers", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        mock.upsertTask(makeExportTask({ id: "p-1" }))
        mock.upsertTask(makeExportTask({ id: "p-2" }))
        mock.upsertTask(makeExportTask({ id: "p-3" }))

        const page = await context.newPage()
        await page.goto(html.url)

        const paged = await page.evaluate(async (origin) => {
            const tc = await fetch(
                `${origin}/account/task-center?page=1.5&page_size=2.9`,
            ).then((r) => r.json())
            const adm = await fetch(
                `${origin}/admin/background-jobs?page=2.7&page_size=2.1`,
            ).then((r) => r.json())
            return { tc: tc.data, adm: adm.data }
        }, mock.apiOrigin)

        expect(paged.tc.page).toBe(1)
        expect(paged.tc.page_size).toBe(2)
        expect(
            (paged.tc.items as Array<{ id: string }>).map((i) => i.id),
        ).toEqual(["p-1", "p-2"])

        expect(paged.adm.page).toBe(2)
        expect(paged.adm.page_size).toBe(2)
        expect(
            (paged.adm.items as Array<{ id: string }>).map((i) => i.id),
        ).toEqual(["p-3"])

        const multipart = await page.evaluate(async (origin) => {
            const fd = new FormData()
            fd.append("kind", "inquiry_preview")
            fd.append("request_id", "dt-multipart-1")
            fd.append(
                "file",
                new Blob(["col1,col2\n1,2\n"], { type: "text/csv" }),
                "inquiry.csv",
            )
            const res = await fetch(`${origin}/account/data-transfers`, {
                method: "POST",
                body: fd,
            })
            return res.json()
        }, mock.apiOrigin)

        expect(multipart.data.id).toBe("dt-multipart-1")
        const created = mock.getTask("dt-multipart-1")
        expect(created?.transfer_kind).toBe("inquiry_preview")
        expect(created?.task_family).toBe("preview_import")
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("inferResultFileAssetId aligns toBackgroundJobView and toTransferJob with detail-sheet parity", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        mock.upsertTask(
            makeExportTask({
                id: "exp-expired-no-dl",
                status: "succeeded",
                can_download: false,
                result_expires_at: null,
            }),
        )
        mock.upsertTask(
            makePreviewImportTask({
                id: "prev-finished-no-dl",
                status: "succeeded",
                can_download: false,
            }),
        )
        mock.upsertTask(
            makeBatchWriteTask({
                id: "batch-finished-no-dl",
                status: "partially_succeeded",
                can_download: false,
            }),
        )
        mock.upsertTask(
            makePreviewImportTask({
                id: "prev-failed",
                status: "failed",
                can_download: false,
            }),
        )

        const page = await context.newPage()
        await page.goto(html.url)

        const res = await page.evaluate(async (origin) => {
            const dt = await fetch(
                `${origin}/account/data-transfers?page=1&page_size=20`,
            ).then((r) => r.json())
            const adm = await fetch(
                `${origin}/admin/background-jobs?page=1&page_size=20`,
            ).then((r) => r.json())
            return { dt: dt.data.items, adm: adm.data.items }
        }, mock.apiOrigin)

        const dtById = Object.fromEntries(
            (res.dt as Array<{ id: string; result_file_asset_id: string | null }>).map(
                (i) => [i.id, i.result_file_asset_id],
            ),
        )
        const admById = Object.fromEntries(
            (res.adm as Array<{ id: string; result_file_asset_id: string | null }>).map(
                (i) => [i.id, i.result_file_asset_id],
            ),
        )

        expect(dtById["exp-expired-no-dl"]).toBeNull()
        expect(dtById["prev-finished-no-dl"]).toBe("asset-prev-finished-no-dl")
        expect(dtById["batch-finished-no-dl"]).toBe("asset-batch-finished-no-dl")
        expect(dtById["prev-failed"]).toBeNull()

        expect(admById["exp-expired-no-dl"]).toBeNull()
        expect(admById["prev-finished-no-dl"]).toBe("asset-prev-finished-no-dl")
        expect(admById["batch-finished-no-dl"]).toBe("asset-batch-finished-no-dl")
        expect(admById["prev-failed"]).toBeNull()
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("stubs GET /admin/work-items/stats with valid WorkItemStats shape", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        const page = await context.newPage()
        await page.goto(html.url)

        const statsRes = await page.evaluate(async (origin) => {
            const res = await fetch(
                `${origin}/admin/work-items/stats?scope=mine&timezone=Asia%2FShanghai`,
            )
            return { status: res.status, body: await res.json() }
        }, mock.apiOrigin)

        expect(statsRes.status).toBe(200)
        expect(statsRes.body.success).toBe(true)
        expect(statsRes.body.data).toMatchObject({
            assigned: 0,
            total: 0,
            due_today: 0,
            overdue: 0,
            exception: 0,
            family_counts: {
                approval: 0,
                procurement: 0,
                fulfillment: 0,
                finance: 0,
                exception: 0,
            },
            work_item_type_counts: {},
            work_item_type_timing: {},
            approval_document_type_counts: {},
            item_type_counts: {},
        })
        expect(typeof statsRes.body.data.as_of).toBe("number")
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("stubs /admin/work-items, /account/approval-copies, and /admin/approval-instances with valid DTO shapes", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        const page = await context.newPage()
        await page.goto(html.url)

        const res = await page.evaluate(async (origin) => {
            const [workItems, workItemStats, copies, instances, unreadCount] =
                await Promise.all([
                    fetch(
                        `${origin}/admin/work-items?scope=managed&page=1&page_size=1`,
                    ).then(async (r) => ({
                        status: r.status,
                        body: await r.json(),
                    })),
                    fetch(
                        `${origin}/admin/work-items/stats?scope=mine&timezone=Asia%2FShanghai`,
                    ).then(async (r) => ({
                        status: r.status,
                        body: await r.json(),
                    })),
                    fetch(`${origin}/account/approval-copies?page=1`).then(
                        async (r) => ({
                            status: r.status,
                            body: await r.json(),
                        }),
                    ),
                    fetch(
                        `${origin}/admin/approval-instances?view=started&limit=1`,
                    ).then(async (r) => ({
                        status: r.status,
                        body: await r.json(),
                    })),
                    fetch(
                        `${origin}/admin/approval-instances/started-unread-count`,
                    ).then(async (r) => ({
                        status: r.status,
                        body: await r.json(),
                    })),
                ])
            return {
                workItems,
                workItemStats,
                copies,
                instances,
                unreadCount,
            }
        }, mock.apiOrigin)

        expect(res.workItems.status).toBe(200)
        expect(res.workItems.body.success).toBe(true)
        expect(res.workItems.body.data).toMatchObject({
            items: [],
            total: 0,
            page: 1,
            page_size: 20,
            scope_version: "mock-v1",
        })

        expect(res.workItemStats.status).toBe(200)
        expect(res.workItemStats.body.success).toBe(true)
        expect(typeof res.workItemStats.body.data.as_of).toBe("number")

        expect(res.copies.status).toBe(200)
        expect(res.copies.body.success).toBe(true)
        expect(res.copies.body.data).toMatchObject({
            items: [],
            total: 0,
            page: 1,
            page_size: 20,
            unread_count: 0,
            document_type_counts: {},
        })

        expect(res.instances.status).toBe(200)
        expect(res.instances.body.success).toBe(true)
        expect(res.instances.body.data).toMatchObject({
            items: [],
            total: 0,
            page: 1,
            page_size: 20,
            next_cursor: null,
            document_type_counts: {},
        })

        expect(res.unreadCount.status).toBe(200)
        expect(res.unreadCount.body.success).toBe(true)
        expect(res.unreadCount.body.data).toMatchObject({
            count: 0,
            unread_count: 0,
        })

        const searchPanelRes = await page.evaluate(async (origin) => {
            const [bizPeople, salesOrders, purchaseOrders] = await Promise.all([
                fetch(`${origin}/admin/business-people?page=1&page_size=20`).then(
                    async (r) => ({ status: r.status, body: await r.json() }),
                ),
                fetch(`${origin}/admin/sales-orders?page=1&page_size=30`).then(
                    async (r) => ({ status: r.status, body: await r.json() }),
                ),
                fetch(`${origin}/admin/purchase-orders?page=1&page_size=30`).then(
                    async (r) => ({ status: r.status, body: await r.json() }),
                ),
            ])
            return { bizPeople, salesOrders, purchaseOrders }
        }, mock.apiOrigin)

        expect(searchPanelRes.bizPeople.status).toBe(200)
        expect(searchPanelRes.bizPeople.body.data).toMatchObject({
            items: [],
            total: 0,
            scope_version: "mock-people-v1",
        })
        expect(searchPanelRes.salesOrders.status).toBe(200)
        expect(searchPanelRes.salesOrders.body.data).toMatchObject({
            items: [],
            total: 0,
            scope_version: "mock-v1",
        })
        expect(searchPanelRes.purchaseOrders.status).toBe(200)
        expect(searchPanelRes.purchaseOrders.body.data).toMatchObject({
            items: [],
            total: 0,
            scope_version: "mock-v1",
        })
    } finally {
        await mock.dispose()
        await html.close()
    }
})

test("stubs GET /account/regions as [] by default, aborts POST, and allows mock.on override", async ({
    context,
}) => {
    const html = await startHtmlPage()
    const mock = await createTaskCenterMock(context)
    try {
        const page = await context.newPage()
        await page.goto(html.url)

        const defaultRes = await page.evaluate(async (origin) => {
            const getRes = await fetch(`${origin}/account/regions`).then(
                async (r) => ({ status: r.status, body: await r.json() }),
            )
            let postAborted = false
            try {
                await fetch(`${origin}/account/regions`, { method: "POST" })
            } catch {
                postAborted = true
            }
            return { getRes, postAborted }
        }, mock.apiOrigin)

        expect(defaultRes.getRes.status).toBe(200)
        expect(defaultRes.getRes.body.success).toBe(true)
        expect(defaultRes.getRes.body.data).toEqual([])
        expect(defaultRes.postAborted).toBe(true)

        const customRegions = [
            { code: "310000", name: "上海市", parent_code: null },
        ]
        await mock.on("GET", /^\/account\/regions\/?$/, async (_r, ctx) => {
            await ctx.fulfillJson(customRegions)
        })

        const overrideRes = await page.evaluate(async (origin) => {
            return await fetch(`${origin}/account/regions`).then(async (r) => ({
                status: r.status,
                body: await r.json(),
            }))
        }, mock.apiOrigin)

        expect(overrideRes.status).toBe(200)
        expect(overrideRes.body.success).toBe(true)
        expect(overrideRes.body.data).toEqual(customRegions)
    } finally {
        await mock.dispose()
        await html.close()
    }
})
