import type { SupplierComboboxItem } from "@/components/business/entity-comboboxes"
import { apiGet } from "@/lib/api"
import { fetchSelectorList, type SelectorPage } from "@/lib/selector-list"

import { activeStatus } from "./shared"
import type { EntitySearch } from "./types"

type SupplierDto = Readonly<{
    id: string
    supplier_no: string
    party_id: string
    party_no?: string | null
    legal_name?: string | null
    short_name?: string | null
    status: string
}>

function supplierItem(row: SupplierDto): SupplierComboboxItem {
    return {
        supplierId: row.id,
        supplierCode: row.supplier_no,
        supplierName:
            row.legal_name?.trim() ||
            row.short_name?.trim() ||
            row.party_no?.trim() ||
            row.supplier_no,
        statusLabel: activeStatus(row.status) ? "启用" : "停用",
        statusTone: activeStatus(row.status) ? "success" : "neutral",
    }
}

export async function searchSuppliers(
    input: EntitySearch,
): Promise<SelectorPage<SupplierComboboxItem>> {
    const page = await fetchSelectorList<SupplierDto>("/admin/suppliers", {
        keyword: input.query.trim() || undefined,
        status: input.purpose === "filter" ? undefined : "active",
        sort_by: "supplier_no",
        sort_dir: "asc",
    })
    const result = { ...page, items: page.items.map(supplierItem) }
    // 公司共享范围未读取组织版本，0 不代表组织修订。
    if (result.organization_version === 0) delete result.organization_version
    return result
}

export async function fetchSupplierOption(
    supplierId: string,
    input: Omit<EntitySearch, "query"> = { purpose: "filter" },
): Promise<SupplierComboboxItem | null> {
    if (!supplierId) return null
    const page = await searchSuppliers({ ...input, query: "" })
    return page.items.find((row) => row.supplierId === supplierId) ?? null
}

/** 发票使用往来单位标识，不能使用供应商账户标识。 */
export async function fetchSupplierPartyId(
    supplierId: string,
): Promise<string> {
    const supplier = await apiGet<SupplierDto>(
        `/admin/suppliers/${encodeURIComponent(supplierId)}`,
    )
    if (!supplier.party_id) {
        throw new Error(
            "该供应商尚未关联往来单位，请在供应商资料中核对后重试。",
        )
    }
    return supplier.party_id
}
