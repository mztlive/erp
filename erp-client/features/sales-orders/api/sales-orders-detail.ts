import { hasPermission } from "@/lib/permissions"
/**
 * W05 销售单详情与附属信息查询（queryFn 纯函数）。
 *
 * 后端域：sales_order / sales_change_order / customer。失败统一抛
 * ApiError（@/lib/api），禁止 throw new Error("string")。
 */

import { apiGet, apiGetBlob, apiPost } from "@/lib/api"
import {
    createApiError,
    getErrorPresentation,
    type ApiError,
} from "@/lib/api/errors"
import { downloadBlob } from "@/lib/download-blob"
import {
    PERMISSION_VERSION,
    type BackendContractDetail,
    type BackendCustomerDetail,
    type BackendPartyContact,
    type BackendSalesOrderDetail,
    type PageView,
    type SalesOrderDetailView,
} from "@/features/sales-orders/api/contracts"
import { fetchActiveSalesChangeOrder } from "@/features/sales-orders/api/sales-orders-change"
import {
    formatInstant,
    formatIsoNow,
    mapDetailToListItem,
    mapNature,
    pickSalesOrderCommercialSource,
    throwValidation,
} from "@/features/sales-orders/api/mappers"
import type { SalesOrderNature } from "@/features/sales-orders/types"

/**
 * 撤回尚未最终通过的销售单审批（`POST .../cancel-approval`）。
 * 服务端按单据乐观锁与运行中实例撤回；前端不依赖详情里的 instance 投影。
 */
export async function cancelSalesOrderApproval(input: {
    salesOrderId: string
    expectedVersion: number
    reason: string
    idempotencyKey: string
}): Promise<void> {
    await apiPost(`/admin/sales-orders/${input.salesOrderId}/cancel-approval`, {
        expected_version: input.expectedVersion,
        reason: input.reason.trim(),
        idempotency_key: input.idempotencyKey,
    })
}

/**
 * 独立重验合同读取资格后下载当前修订 PDF。
 *
 * @param contractId 合同稳定身份
 */
export async function downloadSalesOrderContractPdf(
    contractId: string,
): Promise<void> {
    const id = contractId.trim()
    if (!id) {
        throwValidation("该销售单没有关联合同")
    }
    const contract = await apiGet<BackendContractDetail>(
        `/admin/contracts/${id}`,
    )
    const revision = contract.revisions.find(
        (item) => item.id === contract.current_revision_id,
    )
    const fileId = revision?.contract_pdf_file_id?.trim()
    if (!fileId) {
        throwValidation("合同尚未归档 PDF，无法下载")
    }
    const blob = await apiGetBlob(
        `/admin/contracts/${encodeURIComponent(id)}/files/${encodeURIComponent(fileId)}/preview`,
        { timeoutMs: 30_000, cache: "no-store" },
    )
    downloadBlob(blob, `${contract.contract_no}.pdf`)
}

/** 详情页附属信息：在途改单及变更列表范围元数据。 */
async function loadDetailExtras(
    salesOrderId: string,
    nature: SalesOrderNature,
    scopeVersion?: string,
) {
    const extras = await fetchActiveSalesChangeOrder(
        salesOrderId,
        nature,
        scopeVersion,
    )
    return {
        activeChangeOrder: extras.order,
        changeOrderEmptyReason: extras.emptyReason,
        changeOrderScopeVersion: extras.scopeVersion,
    }
}

async function loadCustomerDisplay(
    customerId: string,
    warnings: NonNullable<SalesOrderDetailView["loadWarnings"]>,
    options: {
        canReadContacts: boolean
        fallbackCustomerName?: string
    },
): Promise<{
    customerName?: string
    customerContact?: string
}> {
    if (!customerId.trim()) {
        return { customerName: options.fallbackCustomerName }
    }
    try {
        const customer = await apiGet<BackendCustomerDetail>(
            `/admin/customers/${customerId}`,
        )
        const contacts = options.canReadContacts
            ? await apiGet<PageView<BackendPartyContact>>(
                  `/admin/parties/${customer.party_id}/contacts`,
                  {
                      status: "active",
                      page: 1,
                      page_size: 100,
                      sort_by: "created_at",
                      sort_dir: "desc",
                  },
              ).catch((error: unknown) => {
                  const apiErr = error as ApiError
                  if (apiErr?.status !== 403 && apiErr?.status !== 404) {
                      warnings.push({
                          source: "客户联系人",
                          failure: getErrorPresentation(error),
                      })
                  }
                  return null
              })
            : null
        const contact =
            contacts?.items.find((item) => item.is_default) ??
            contacts?.items[0]

        return {
            customerName:
                customer.legal_name ||
                customer.customer_no ||
                options.fallbackCustomerName,
            customerContact: contact?.contact_name,
        }
    } catch (error) {
        const apiErr = error as ApiError
        if (
            options.fallbackCustomerName &&
            (apiErr?.status === 403 || apiErr?.status === 404)
        ) {
            return { customerName: options.fallbackCustomerName }
        }
        warnings.push({
            source: "客户资料",
            failure: getErrorPresentation(error),
        })
        return { customerName: options.fallbackCustomerName }
    }
}

async function loadContractDisplay(
    contractId: string | null | undefined,
    contractRevisionId: string | null | undefined,
    warnings: NonNullable<SalesOrderDetailView["loadWarnings"]>,
): Promise<{
    contractNumber?: string
    contractRevisionLabel?: string
    customerName?: string
}> {
    if (!contractId) return {}
    try {
        const contract = await apiGet<BackendContractDetail>(
            `/admin/contracts/${contractId}`,
        )
        const revision =
            contract.revisions.find((item) => item.id === contractRevisionId) ??
            contract.revisions.find(
                (item) => item.id === contract.current_revision_id,
            )
        return {
            contractNumber: contract.contract_no,
            contractRevisionLabel: revision
                ? `${contract.contract_no}@v${revision.revision_no}`
                : contract.contract_no,
            customerName: revision?.customer_name,
        }
    } catch (error) {
        warnings.push({
            source: "合同资料",
            failure: getErrorPresentation(error),
        })
        return {}
    }
}

export async function fetchSalesOrderDetail(
    id: string,
    changeOrderScopeVersion?: string,
    permissions?: readonly string[],
    expectedSubjectVersion?: string,
    options?: { skipCustomerDisplay?: boolean; sourceOnly?: boolean },
): Promise<SalesOrderDetailView | null> {
    let detail: BackendSalesOrderDetail
    try {
        detail = await apiGet<BackendSalesOrderDetail>(
            `/admin/sales-orders/${id}`,
        )
    } catch (err) {
        const apiErr = err as ApiError
        if (apiErr?.status === 404) return null
        throw err
    }

    const loadWarnings: NonNullable<SalesOrderDetailView["loadWarnings"]> = []
    const canReadCustomer =
        permissions === undefined ||
        hasPermission(permissions, "customer:detail")
    const canReadPartyContacts =
        permissions === undefined ||
        hasPermission(permissions, "party_contact:list")
    const canReadAcceptance =
        permissions === undefined ||
        hasPermission(permissions, "customer_acceptance:list")
    const commercialSource = pickSalesOrderCommercialSource(detail)
    const fallbackCustomerName =
        commercialSource?.customer_name?.trim() || undefined
    const shouldFetchCustomer =
        !options?.sourceOnly &&
        !options?.skipCustomerDisplay &&
        canReadCustomer &&
        Boolean(detail.customer_id?.trim()) &&
        (!fallbackCustomerName || canReadPartyContacts)
    for (const [allowed, source] of [
        [canReadCustomer || Boolean(fallbackCustomerName), "客户资料"],
        [canReadAcceptance, "验收摘要"],
    ] as const) {
        if (!allowed)
            loadWarnings.push({
                source,
                failure: {
                    kind: "permission",
                    title: "无权查看",
                    description: "当前账号无权查看此关联资料。",
                    retryable: false,
                },
            })
    }
    if (
        expectedSubjectVersion &&
        (detail.id !== id ||
            !commercialSource ||
            !(
                commercialSource.id === expectedSubjectVersion ||
                ("submission_no" in commercialSource &&
                    String(commercialSource.submission_no) ===
                        expectedSubjectVersion)
            ))
    ) {
        throw createApiError({
            kind: "Validation",
            code: "WORK_ITEM_MATERIAL_VERSION_MISMATCH",
            message: "关联销售资料版本已变化，请刷新任务后重试",
            retryable: false,
        })
    }
    const [customerDisplay, contractDisplay, extras] = await Promise.all([
        shouldFetchCustomer
            ? loadCustomerDisplay(detail.customer_id, loadWarnings, {
                  canReadContacts: canReadPartyContacts,
                  fallbackCustomerName,
              })
            : Promise.resolve({
                  customerName: fallbackCustomerName,
                  customerContact: undefined,
              }),
        options?.sourceOnly
            ? Promise.resolve(undefined)
            : loadContractDisplay(
                  detail.contract_id,
                  commercialSource?.contract_revision_id,
                  loadWarnings,
              ),
        options?.sourceOnly
            ? Promise.resolve(undefined)
            : loadDetailExtras(
                  id,
                  mapNature(detail.business_type),
                  changeOrderScopeVersion,
              ),
    ])
    const order = mapDetailToListItem(detail, {
        customerName:
            contractDisplay?.customerName ||
            customerDisplay.customerName ||
            "客户名称未提供",
        contractNumber: contractDisplay?.contractNumber,
        contractRevisionLabel: contractDisplay?.contractRevisionLabel,
        ownerUserId: detail.owner_user_id || "",
        ownerName: detail.owner_user_name || "—",
        customerContact: customerDisplay.customerContact,
        ...extras,
    })

    // 最近验收摘要（可选）
    let acceptance: SalesOrderDetailView["acceptance"] = null
    if (canReadAcceptance && !options?.sourceOnly)
        try {
            const accPage = await apiGet<
                PageView<{
                    id: string
                    acceptance_no: string
                    sales_order_id: string
                    accepted_at: number
                    result: string
                    status: string
                    version: number
                    created_at: number
                }>
            >("/admin/customer-acceptances", {
                sales_order_id: id,
                status: "POSTED",
                page: 1,
                page_size: 1,
                sort_by: "accepted_at",
                sort_dir: "desc",
            })
            const latest = accPage.items[0]
            if (latest) {
                acceptance = {
                    acceptedQuantity: "",
                    note: latest.result,
                    reference: latest.acceptance_no,
                    postedAt: formatInstant(latest.accepted_at),
                }
            }
        } catch (error) {
            loadWarnings.push({
                source: "验收摘要",
                failure: getErrorPresentation(error),
            })
        }

    const queriedAt = formatIsoNow()
    return {
        ...order,
        currentWork: detail.current_work,
        loadWarnings: loadWarnings.sort((a, b) =>
            a.source.localeCompare(b.source),
        ),
        inquirySource: detail.inquiry_source,
        selectionSource: detail.selection_source,
        customerId: detail.customer_id,
        settlementPartyId: detail.settlement_party_id,
        evidenceFileAssetIds: detail.evidence_file_asset_ids ?? [],
        evidenceFiles:
            detail.evidence_files?.map((file) => ({
                id: file.file_asset_id,
                fileName: file.file_name,
            })) ?? [],
        acceptance,
        permissionVersion: PERMISSION_VERSION,
        sourceAsOf: queriedAt,
        queriedAt,
        changeOrderEmptyReason: extras?.changeOrderEmptyReason,
        changeOrderScopeVersion: extras?.changeOrderScopeVersion,
    }
}
