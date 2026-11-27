import type { StatusTone } from "@/components/ui/status-badge"

/**
 * 把采购退货状态映射为用户可见中文，不上屏枚举原值。
 *
 * `pending_execution` 是履约执行分工态，固定译为「待执行」；
 * `in_approval` 与 `rejected` 对应 BPM 审批状态。
 *
 * @param status 服务端状态码。
 */
export const purchaseReturnOrderStatusLabel = (status?: string): string => {
    switch (status) {
        case "draft":
            return "草稿"
        case "in_approval":
            return "审批中"
        case "rejected":
            return "已驳回"
        case "pending_execution":
            return "待执行"
        case "returned":
            return "已退货"
        case "completed":
            return "已完成"
        case "voided":
            return "已作废"
        default:
            return "未知状态"
    }
}

/**
 * 采购退货状态对应的列表色调。
 *
 * @param status 服务端状态码。
 */
export const purchaseReturnOrderStatusTone = (status?: string): StatusTone => {
    switch (status) {
        case "returned":
        case "completed":
            return "success"
        case "in_approval":
            return "info"
        case "pending_execution":
            return "warning"
        case "rejected":
            return "destructive"
        case "voided":
            return "void"
        default:
            return "neutral"
    }
}

/**
 * 把退货模式映射为用户可见中文，不上屏内部码。
 *
 * @param mode 服务端退货模式。
 */
export const purchaseReturnModeLabel = (mode?: string): string => {
    switch (mode) {
        case "company_warehouse_to_supplier":
            return "公司仓退供应商"
        case "direct_to_supplier":
            return "客户直退供应商"
        case "no_physical_return":
            return "不发生实物退回"
        default:
            return "未知退货模式"
    }
}
