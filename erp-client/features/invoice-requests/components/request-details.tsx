"use client"

import { useState } from "react"

import {
    APPROVAL_TABLE_DEFAULT_PAGE_SIZE,
    ApprovalLineFilterBar,
    ApprovalLinePagination,
    MoneyValue,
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
import { compareDecimal, formatFixedDisplay } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"

import type { InvoiceRequestData, InvoiceRequestLine } from "../api"
import {
    canonicalInvoiceDecimal,
    INVOICE_QUANTITY_SCALE,
    INVOICE_UNIT_PRICE_SCALE,
    invoiceLineAmount,
    invoiceLinesTotal,
    isInvoiceAmountText,
    isPositiveInvoiceDecimal,
} from "../line-amounts"
import { CopyValueButton } from "./copy-value-button"

function detailDecimal(value: string, maxScale: number): string {
    if (!isPositiveInvoiceDecimal(value, maxScale)) return "—"
    return formatFixedDisplay(canonicalInvoiceDecimal(value), { maxScale })
}

export function resolveInvoiceRequestLines(
    data: Omit<InvoiceRequestData, "amount"> | undefined,
): InvoiceRequestLine[] {
    if (data?.lines?.length) return data.lines
    if (data?.invoice_content?.trim()) {
        return [{ content: data.invoice_content, quantity: "", unit_price: "" }]
    }
    return []
}

/** 判断逐行明细合计与申报总额是否存在分歧。 */
export function invoiceLinesMismatch(
    linesTotal: string | null,
    declaredAmount?: string | null,
): boolean {
    if (!linesTotal || !isInvoiceAmountText(declaredAmount)) return false
    try {
        return (
            compareDecimal(
                linesTotal,
                canonicalInvoiceDecimal(declaredAmount),
                2,
            ) !== 0
        )
    } catch {
        return false
    }
}

function PartyInfoField({
    copyId,
    label,
    value,
    numeric = false,
}: {
    copyId: string
    label: string
    value?: string | null
    numeric?: boolean
}) {
    const trimmed = value?.trim() ?? ""
    return (
        <div className="min-w-0 space-y-0.5">
            <dt className="text-xs font-medium text-muted-foreground">
                {label}
            </dt>
            <dd className="flex min-w-0 items-start justify-between gap-2">
                <span
                    className={cn(
                        "min-w-0 text-body-compact wrap-anywhere",
                        numeric && "num select-all",
                        trimmed
                            ? "font-medium text-foreground"
                            : "font-normal text-muted-foreground",
                    )}
                >
                    {trimmed || "—"}
                </span>
                <CopyValueButton
                    id={copyId}
                    label={label}
                    value={trimmed}
                    notify
                />
            </dd>
        </div>
    )
}

/** 购销双方开票资料与申请事由：双栏语义配对并内置一键复制。 */
export function InvoiceRequestInfoFacts({
    data,
    idPrefix = "invoice-request",
}: {
    data: Omit<InvoiceRequestData, "amount"> | undefined
    idPrefix?: string
}) {
    const reason = data?.reason?.trim()
    return (
        <div
            role="region"
            aria-label="开票资料"
            className="@container/invoice-facts min-w-0 space-y-3.5"
        >
            <div className="grid gap-3.5 @[520px]/invoice-facts:grid-cols-2">
                <section
                    aria-label="购方开票信息"
                    className="min-w-0 space-y-3 rounded-lg bg-surface-sunken/75 px-4 py-3.5"
                >
                    <div className="flex items-center justify-between gap-2">
                        <h3 className="text-xs font-semibold text-foreground">
                            购方开票信息
                        </h3>
                        <span className="rounded-sm bg-card px-1.5 py-0.5 text-tiny font-medium text-muted-foreground">
                            购方
                        </span>
                    </div>
                    <dl className="space-y-3">
                        <PartyInfoField
                            copyId={`${idPrefix}-copy-buyer-title`}
                            label="开票抬头"
                            value={data?.invoice_title}
                        />
                        <PartyInfoField
                            copyId={`${idPrefix}-copy-buyer-tax`}
                            label="纳税人识别号"
                            value={data?.tax_number}
                            numeric
                        />
                    </dl>
                </section>

                <section
                    aria-label="销方开票主体"
                    className="min-w-0 space-y-3 rounded-lg bg-surface-sunken/75 px-4 py-3.5"
                >
                    <div className="flex items-center justify-between gap-2">
                        <h3 className="text-xs font-semibold text-foreground">
                            销方开票主体
                        </h3>
                        <span className="rounded-sm bg-card px-1.5 py-0.5 text-tiny font-medium text-muted-foreground">
                            销方
                        </span>
                    </div>
                    <dl className="space-y-3">
                        <PartyInfoField
                            copyId={`${idPrefix}-copy-seller-name`}
                            label="开票主体名称"
                            value={data?.seller_name}
                        />
                        <PartyInfoField
                            copyId={`${idPrefix}-copy-seller-tax`}
                            label="纳税人识别号"
                            value={data?.seller_tax_number}
                            numeric
                        />
                    </dl>
                </section>
            </div>

            <dl className="rounded-lg bg-surface-sunken/50 px-4 py-3">
                <div className="min-w-0 space-y-1">
                    <dt className="text-xs font-medium text-muted-foreground">
                        申请事由
                    </dt>
                    <dd
                        className={cn(
                            "min-w-0 text-body-compact wrap-anywhere whitespace-pre-wrap",
                            reason
                                ? "text-foreground"
                                : "text-muted-foreground",
                        )}
                    >
                        {reason || "—"}
                    </dd>
                </div>
            </dl>
        </div>
    )
}

/** 只读开票明细表：圆角柔底表头/表尾、统一含税单价货币格式，超过 8 行自动启用检索。 */
export function InvoiceRequestLinesTable({
    data,
    showHeader = false,
    idPrefix = "invoice-request-lines",
    declaredAmount,
}: {
    data: Omit<InvoiceRequestData, "amount"> | undefined
    showHeader?: boolean
    idPrefix?: string
    declaredAmount?: string
}) {
    const lines = resolveInvoiceRequestLines(data)
    const linesTotal = lines.length ? invoiceLinesTotal(lines) : null
    const hasAmountMismatch = invoiceLinesMismatch(linesTotal, declaredAmount)
    const [search, setSearch] = useState("")
    const [page, setPage] = useState(1)
    const [pageSize, setPageSize] = useState(APPROVAL_TABLE_DEFAULT_PAGE_SIZE)

    const rows = lines.map((line, index) => ({
        index,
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

    const updateSearch = (value: string) => {
        setSearch(value)
        setPage(1)
    }

    return (
        <div className="flex min-w-0 flex-col gap-3">
            {showHeader ? (
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                        <h4 className="text-body-compact font-semibold text-foreground">
                            开票明细
                        </h4>
                        {lines.length ? (
                            <span className="num rounded-md bg-muted px-2 py-0.5 text-xs text-muted-foreground">
                                共 {lines.length} 行
                            </span>
                        ) : null}
                    </div>
                    {hasAmountMismatch ? (
                        <span className="text-xs font-medium text-warning-soft-foreground">
                            明细合计与申请金额不一致，请核对
                        </span>
                    ) : null}
                </div>
            ) : null}

            <ApprovalLineFilterBar
                idPrefix={idPrefix}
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
                ariaLabel="开票明细筛选"
            />

            {lines.length ? (
                <div className="overflow-x-auto">
                    <Table
                        data-density="comfortable"
                        aria-label="开票明细"
                        className="min-w-[30rem]"
                    >
                        <TableHeader className="bg-surface-sunken [&_th]:bg-surface-sunken [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md [&_tr]:border-b-0">
                            <TableRow>
                                <TableHead scope="col" className="w-8">
                                    #
                                </TableHead>
                                <TableHead scope="col" className="min-w-44">
                                    开票内容
                                </TableHead>
                                <TableHead
                                    scope="col"
                                    data-align="end"
                                    className="w-20"
                                >
                                    数量
                                </TableHead>
                                <TableHead
                                    scope="col"
                                    data-align="end"
                                    className="w-28"
                                >
                                    含税单价
                                </TableHead>
                                <TableHead
                                    scope="col"
                                    data-align="end"
                                    className="w-28"
                                >
                                    行金额
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody className="[&_tr]:border-border/60 [&_tr:last-child]:border-0">
                            {visible.map(({ index, key, line, amount }) => (
                                <TableRow key={key}>
                                    <TableCell className="num text-muted-foreground">
                                        {index + 1}
                                    </TableCell>
                                    <TableCell className="font-medium wrap-anywhere whitespace-pre-wrap text-foreground">
                                        {line.content?.trim() || "—"}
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
                                        {amount === null ? (
                                            "—"
                                        ) : (
                                            <MoneyValue
                                                value={amount}
                                                display="exact"
                                                emphasis="strong"
                                            />
                                        )}
                                    </TableCell>
                                </TableRow>
                            ))}
                            {visible.length === 0 ? (
                                <TableRow>
                                    <TableCell
                                        colSpan={5}
                                        className="text-xs text-muted-foreground"
                                    >
                                        未找到匹配的开票明细
                                    </TableCell>
                                </TableRow>
                            ) : null}
                        </TableBody>
                        {linesTotal !== null ? (
                            <TableFooter className="border-t-0 bg-surface-sunken [&_td:first-child]:rounded-l-md [&_td:last-child]:rounded-r-md">
                                <TableRow className="border-0 hover:bg-transparent">
                                    <TableCell
                                        colSpan={4}
                                        className="text-xs text-muted-foreground"
                                    >
                                        明细合计
                                        {query ||
                                        visible.length < rows.length ? (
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
                                            value={linesTotal}
                                            display="exact"
                                            emphasis="strong"
                                        />
                                    </TableCell>
                                </TableRow>
                            </TableFooter>
                        ) : null}
                    </Table>
                </div>
            ) : (
                <div className="rounded-lg bg-surface-sunken/70 px-4 py-5 text-center text-xs text-muted-foreground">
                    未记录开票明细
                </div>
            )}

            <ApprovalLinePagination
                idPrefix={idPrefix}
                ariaLabel="开票明细分页"
                filteredCount={filtered.length}
                page={currentPage}
                pageSize={pageSize}
                onPageChange={setPage}
                onPageSizeChange={(size) => {
                    setPageSize(size)
                    setPage(1)
                }}
            />
        </div>
    )
}

export function InvoiceRequestDetails({
    data,
    idPrefix = "invoice-request",
}: {
    data: Omit<InvoiceRequestData, "amount"> | undefined
    idPrefix?: string
}) {
    return (
        <div className="flex min-w-0 flex-col gap-6">
            <InvoiceRequestInfoFacts data={data} idPrefix={idPrefix} />
            <InvoiceRequestLinesTable
                data={data}
                showHeader
                idPrefix={`${idPrefix}-lines`}
            />
        </div>
    )
}
