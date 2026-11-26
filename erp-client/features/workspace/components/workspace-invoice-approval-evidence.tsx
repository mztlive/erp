"use client"

import { useState } from "react"

import {
    APPROVAL_TABLE_DEFAULT_PAGE_SIZE,
    ApprovalLineFilterBar,
    ApprovalLinePagination,
    MoneyValue,
    WorkspaceFactGroup,
} from "@/components/business"
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import {
    canonicalInvoiceDecimal,
    INVOICE_QUANTITY_SCALE,
    INVOICE_UNIT_PRICE_SCALE,
    invoiceLineAmount,
    isPositiveInvoiceDecimal,
} from "@/features/invoice-requests/line-amounts"
import { compareDecimal, formatFixedDisplay } from "@/lib/fixed-decimal"
import type { invoiceApprovalSubmission } from "./workspace-invoice-approval-model"

function detailDecimal(value: string, maxScale: number) {
    return isPositiveInvoiceDecimal(value, maxScale)
        ? formatFixedDisplay(canonicalInvoiceDecimal(value), { maxScale })
        : "—"
}

/**
 * 本次开票申请明细表：
 * - 常驻左侧主画布底部（不再藏入「来源销售单」内嵌 Tab）；
 * - 显式约束数字列宽，把主宽度让给「开票内容」，消除等分挤压断行；
 * - 遵循设计系统阈值显隐筛选条（>8 行）与分页条（>20 行），筛选态维持整单合计口径。
 */
export function InvoiceRequestEvidence({
    prefix,
    submission,
}: {
    prefix: string
    submission: ReturnType<typeof invoiceApprovalSubmission>
}) {
    const id = `${prefix}-request-lines`
    const [search, setSearch] = useState("")
    const [page, setPage] = useState(1)
    const [pageSize, setPageSize] = useState(APPROVAL_TABLE_DEFAULT_PAGE_SIZE)

    const rows = submission.lines.map((line, index) => ({
        key: `${index}:${line.content}`,
        line,
        amount: invoiceLineAmount(line),
        search: [line.content, line.quantity, line.unit_price].join(" "),
    }))

    const query = search.trim().toLocaleLowerCase()
    const filtered = query
        ? rows.filter((row) => row.search.toLocaleLowerCase().includes(query))
        : rows
    const currentPage = Math.min(
        page,
        Math.max(1, Math.ceil(filtered.length / pageSize)),
    )
    const visible = filtered.slice(
        (currentPage - 1) * pageSize,
        currentPage * pageSize,
    )

    const hasAmountMismatch = (() => {
        if (!submission.amount || !submission.lineTotal) return false
        try {
            return (
                compareDecimal(submission.amount, submission.lineTotal, 2) !== 0
            )
        } catch {
            return false
        }
    })()

    const updateSearch = (value: string) => {
        setSearch(value)
        setPage(1)
    }

    return (
        <WorkspaceFactGroup
            divider
            ariaLabel="本次申请明细"
            title={
                <span className="inline-flex flex-wrap items-baseline gap-2">
                    <span>本次申请明细</span>
                    {rows.length > 0 ? (
                        <span className="num text-xs font-normal text-muted-foreground">
                            共 {rows.length} 项
                        </span>
                    ) : null}
                </span>
            }
            actions={
                hasAmountMismatch ? (
                    <span className="text-xs font-medium text-warning-soft-foreground">
                        明细合计与申请金额不一致，请核对
                    </span>
                ) : undefined
            }
        >
            <ApprovalLineFilterBar
                idPrefix={id}
                totalCount={rows.length}
                filteredCount={filtered.length}
                riskCount={0}
                hasHighRisk={false}
                riskOnly={false}
                onRiskOnlyChange={() => undefined}
                search={search}
                onSearchChange={updateSearch}
                onClearFilters={() => updateSearch("")}
                searchPlaceholder="搜索开票内容"
                ariaLabel="本次申请明细筛选"
            />
            {rows.length > 0 ? (
                <Table data-density="comfortable" aria-label="本次申请明细">
                    <TableHeader className="bg-surface-sunken [&_th]:bg-surface-sunken [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md [&_tr]:border-b-0">
                        <TableRow>
                            <TableHead scope="col" className="min-w-52">
                                开票内容
                            </TableHead>
                            <TableHead
                                scope="col"
                                data-align="end"
                                className="w-24"
                            >
                                数量
                            </TableHead>
                            <TableHead
                                scope="col"
                                data-align="end"
                                className="w-32"
                            >
                                含税单价
                            </TableHead>
                            <TableHead
                                scope="col"
                                data-align="end"
                                className="w-32"
                            >
                                行金额
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody className="[&_tr]:border-border/60 [&_tr:last-child]:border-0">
                        {visible.map(({ key, line, amount }) => (
                            <TableRow key={key}>
                                <TableCell className="font-medium whitespace-pre-wrap wrap-anywhere text-foreground">
                                    {line.content.trim() || "—"}
                                </TableCell>
                                <TableCell
                                    data-align="end"
                                    className="num text-foreground/85"
                                >
                                    {detailDecimal(
                                        line.quantity,
                                        INVOICE_QUANTITY_SCALE,
                                    )}
                                </TableCell>
                                <TableCell
                                    data-align="end"
                                    className="num text-foreground/85"
                                >
                                    {isPositiveInvoiceDecimal(
                                        line.unit_price,
                                        INVOICE_UNIT_PRICE_SCALE,
                                    ) ? (
                                        <MoneyValue
                                            value={canonicalInvoiceDecimal(
                                                line.unit_price,
                                            )}
                                            display="exact"
                                        />
                                    ) : (
                                        "—"
                                    )}
                                </TableCell>
                                <TableCell
                                    data-align="end"
                                    className="num font-semibold text-foreground"
                                >
                                    <MoneyValue
                                        value={amount}
                                        display="exact"
                                    />
                                </TableCell>
                            </TableRow>
                        ))}
                        {visible.length === 0 ? (
                            <TableRow>
                                <TableCell
                                    colSpan={4}
                                    className="text-xs text-muted-foreground"
                                >
                                    未找到匹配的开票明细
                                </TableCell>
                            </TableRow>
                        ) : null}
                    </TableBody>
                    {submission.lineTotal != null ? (
                        <TableFooter className="border-t-0 bg-surface-sunken [&_td:first-child]:rounded-l-md [&_td:last-child]:rounded-r-md">
                            <TableRow className="border-0 hover:bg-transparent">
                                <TableCell colSpan={3} className="text-xs">
                                    申请明细合计
                                    {query || visible.length < rows.length ? (
                                        <span className="num ml-1.5 text-tiny font-normal text-muted-foreground">
                                            （当前显示 {visible.length}{" "}
                                            项，合计按整单）
                                        </span>
                                    ) : null}
                                </TableCell>
                                <TableCell
                                    data-align="end"
                                    className="num font-semibold text-foreground"
                                >
                                    <MoneyValue
                                        value={submission.lineTotal}
                                        display="exact"
                                    />
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    ) : null}
                </Table>
            ) : (
                <div className="rounded-lg bg-surface-sunken/70 px-4 py-4 text-center text-xs text-muted-foreground">
                    本次开票申请未记录明细行
                </div>
            )}
            <ApprovalLinePagination
                idPrefix={id}
                ariaLabel="本次申请明细分页"
                filteredCount={filtered.length}
                page={currentPage}
                pageSize={pageSize}
                onPageChange={setPage}
                onPageSizeChange={(size) => {
                    setPageSize(size)
                    setPage(1)
                }}
            />
        </WorkspaceFactGroup>
    )
}
