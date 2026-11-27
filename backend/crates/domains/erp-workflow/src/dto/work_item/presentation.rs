//! 统一待办面向用户的展示文案。
//!
//! 本模块不访问数据库。原因码、影响摘要和对象标题必须翻译成业务语言，
//! 禁止把内部事件名、下划线代码或「打开业务对象」这类机制词直接上屏。

use std::collections::HashMap;

use erp_core::money::Amount;

use crate::entity::work_item::WorkItemType;

/// 处理人姓名尚未解析时的占位文案。
pub const UNRESOLVED_OWNER_DISPLAY_NAME: &str = "处理人待确认";

/// 按原因码和任务类型生成「为什么需要处理」。
/// 返回中文处理理由。未知或内部形态的原因码不会原样上屏。
///
/// `reason_code`：任务写入时的稳定原因码；可为空；`work_item_type`：任务类型，用于未知原因码时的类型默认文案。
pub fn reason_label(reason_code: Option<&str>, work_item_type: WorkItemType) -> String {
    let Some(normalized) = reason_code.map(normalize_reason_code).filter(|code| !code.is_empty()) else {
        return default_reason_label(work_item_type).to_string();
    };
    if let Some(label) = mapped_reason_label(&normalized) {
        return label.to_string();
    }
    if is_user_facing_copy(&normalized) {
        return normalized;
    }
    default_reason_label(work_item_type).to_string()
}

/// 选择可上屏的影响摘要；内部模板或机制词回退到类型默认后果。
/// 返回用户可理解的业务影响。
///
/// `stored`：任务上保存的影响摘要。
pub fn usable_impact_summary(stored: Option<&str>, work_item_type: WorkItemType) -> String {
    if let Some(text) = stored.map(str::trim).filter(|text| !text.is_empty())
        && is_usable_impact(text, work_item_type)
    {
        return text.to_string();
    }
    default_impact_summary(work_item_type).to_string()
}

/// 返回进入对应页面后用户要做的下一步。
/// 返回一句可执行的下一步说明。
pub fn next_action_hint(work_item_type: WorkItemType) -> String {
    match work_item_type {
        WorkItemType::SalesInquiryProcessing => "核对责任商品的供给、价格和交期，保存结果后统一发布反馈。",
        WorkItemType::ProcurementOrderCreation => "进入采购单创建页，按冻结销售行建立采购单并提交。",
        WorkItemType::PurchasePaymentArrangement => "核对付款条件后申请采购付款，或登记下次跟进日期。",
        WorkItemType::PurchaseSourceUpdate => {
            "进入采购单后，按提示修改原单、发起采购变更、作废或登记维持原采购。"
        },
        WorkItemType::FulfillmentOperation => "核对来源、数量和履约信息后，提交本次确认。",
        WorkItemType::CustomerAcceptanceRegistration => {
            "核对客户签收数量并上传签收单凭证后，登记并提交客户验收。"
        },
        WorkItemType::PurchaseDirectReturn => "核实供应商收货并登记退货凭据。",
        WorkItemType::SalesReturnWarehouseInspection => {
            "核对客户退回公司仓的商品数量与质量，登记入仓验收结果。"
        },
        WorkItemType::SalesReturnReshipExecution => {
            "核对异常明细与补发方式，执行补发或重做并填写物流或交付凭证。"
        },
        WorkItemType::PurchaseReturnOutbound => "核对退货商品、数量与退货仓库后，确认公司仓采购退货出库。",
        WorkItemType::PurchaseReturnRefund => "退货款待处理",
        WorkItemType::PurchaseReturnInvoice => "退货进项红票待登记",
        WorkItemType::PurchaseReturnArrange => {
            "核对已入仓退货商品与原采购单，按需创建公司仓退供应商单或发起采购减量。"
        },
        WorkItemType::SalesReturnCustomerRefund => "核对销售退货与客户已收款项，办理客户退款或确认无需退款。",
        WorkItemType::SalesReturnRedInvoice => "核对销售退货与已开销项发票，办理销项红字发票冲红。",
        WorkItemType::SupplierPaymentExecution => "核对收款账户、应付金额和银行回单后，登记付款并完成核销。",
        WorkItemType::SalesInvoiceExecution => "核对本页待开金额后，登记销项发票并完成分配。",
        WorkItemType::ImportBusinessConfirmation => {
            "进入采购确认页后，逐行确认可供数量；确认通过后销售单才会生效。"
        },
        WorkItemType::PurchaseOrderReview => {
            "进入后核对供应商、含税成本、进项税和付款条件，再提交通过或驳回。"
        },
        WorkItemType::SalesChangeImpactReview => "进入销售单后，核对本次变更对履约的影响并提交结论。",
        WorkItemType::SalesChangeFinanceReview => "进入销售单后，核对本次变更对金额的影响并提交结论。",
        WorkItemType::CardFundsReview => "该历史复核功能已停用。",
        WorkItemType::CardFundsDeltaReview => "该历史复核功能已停用。",
        WorkItemType::OwnershipMigrationSalesConfirmation => "进入客户页后，确认本次归属迁移。",
        WorkItemType::OwnershipMigrationFinanceConfirmation => "进入对应页面后，确认归属迁移的财务影响。",
        WorkItemType::InventoryAdjustmentReview => "进入库存页后，核对本次调整并提交复核结论。",
        WorkItemType::FinanceCorrectionReview => "进入对应页面后，核对财务纠错并提交复核结论。",
        WorkItemType::SupplierSettlementReview => "进入结算页后，核对供应商结算并提交复核结论。",
        WorkItemType::SupplierPortalReview => {
            "核对供应商原稿、当前正式内容与变更差异后，确认通过或填写退回原因。"
        },
        WorkItemType::IntegrationResultUnknown => "进入接口错误中心后，确认本次集成结果。",
        WorkItemType::BusinessException => "进入对应页面后，处理本次业务异常。",
        WorkItemType::ApprovalRework => "查看驳回原因，修改或补充说明后重新提交；不再办理时可放弃。",
        WorkItemType::DocumentApproval => "核对本页事实后，确认通过或驳回。",
    }
    .to_string()
}

/// 用行数、含税金额和先款门禁生成采购财务审核的业务影响。
/// 返回「不审核则不能形成应付、不能付款」，有规模或先款时追加说明。
///
/// `line_count`：采购提交行数；未知时为 `None`；`gross_amount`：提交含税金额；未知时为 `None`。
/// `prepay_gate`：是否先款后货。
pub fn purchase_review_impact_summary(
    line_count: Option<usize>,
    gross_amount: Option<&Amount>,
    prepay_gate: bool,
) -> String {
    let mut summary = default_impact_summary(WorkItemType::PurchaseOrderReview).to_string();
    let mut scale = Vec::new();
    if let Some(count) = line_count.filter(|count| *count > 0) {
        scale.push(format!("{count} 行"));
    }
    if let Some(amount) = gross_amount {
        scale.push(format_yuan(amount));
    }

    if !scale.is_empty() {
        summary.push_str(" · ");
        summary.push_str(&scale.join(" / "));
    }

    if prepay_gate {
        summary.push_str(" · 先款后货");
    }
    summary
}

/// 按账号姓名表解析处理人展示名。
/// 返回去空白后的姓名；缺失或空名时返回「处理人待确认」。
///
/// `names`：账号 ID 到姓名的映射。
pub fn resolve_owner_display_name(owner_id: &str, names: &HashMap<String, String>) -> String {
    names
        .get(owner_id)
        .map(String::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != "当前处理人" && *name != owner_id.trim())
        .unwrap_or(UNRESOLVED_OWNER_DISPLAY_NAME)
        .to_string()
}

fn normalize_reason_code(value: &str) -> String {
    value.trim().replace('-', "_").to_ascii_lowercase()
}

fn mapped_reason_label(code: &str) -> Option<&'static str> {
    Some(match code {
        "sales_order_effective" => "销售单已生效，需要为冻结销售行分配供给",
        "procurement_confirmation_dispatched" => "销售已提交，需要采购确认能否供货",
        "low_margin_approved_procurement_confirmation" => "低毛利已获上级通过，需要采购重新确认供货",
        "procurement_confirmation_resubmitted" => "销售已按驳回意见重提，需要采购重新确认",
        "procurement_rejection_low_margin_requested" => "采购驳回后，需要上级确认是否按原条件承接",
        "change_impact_dispatched" => "销售变更已提交，需要核对履约影响",
        "change_finance_dispatched" => "销售变更已提交，需要核对财务影响",
        "sales_change_effective" => "销售变更已生效，采购依据需要更新",
        "sales_source_changed" => "来源销售已变化，采购依据需要更新",
        "supplier_settlement_review_dispatched" => "供应商结算单待复核",
        "supplier_portal_review_required" => "供应商已提交申请，需要采购确认本次报价、商品资料或合作条款",
        "import_trial_confirmation" => "导入试算已完成，需要业务确认范围",
        "supplier_stopped" => "供应已停止，商城在售发布已暂停",
        "purchase_order_review_dispatched" => "采购已提交，需要核对成本、进项税和付款条件",
        "purchase_order_review_resubmitted" => "采购已再次提交，需要重新核对成本与付款条件",
        "payable_payment_required" => "采购应付已确认，需要安排付款",
        "payable_reopened_by_reversal" => "付款已冲正，应付余额需要重新安排付款",
        "payable_reopened_by_purchase_change" => "采购变更增加了应付金额，需要继续安排付款",
        "receivable_invoice_required" => "销售应收已确认，需要安排销项开票",
        "invoiceable_reopened_by_red_invoice" => "销项发票已红冲，需要重新安排开票",
        "invoiceable_reopened_by_sales_change" => "销售变更增加了可开票金额，需要继续安排开票",
        "customer_acceptance_required" => "发货或交付已完成，需要销售登记客户验收",
        "customer_acceptance_reopened_by_reversal" => "客户验收已冲正，需要销售重新登记验收结果",
        other if other.ends_with("_active") => "当前审批步骤等待处理",
        _ => return None,
    })
}

fn default_reason_label(work_item_type: WorkItemType) -> &'static str {
    match work_item_type {
        WorkItemType::SalesInquiryProcessing => "销售已提交询价，需要采购反馈供给结果",
        WorkItemType::ProcurementOrderCreation => "销售单已生效，需要分配供给",
        WorkItemType::PurchasePaymentArrangement => "采购已审批通过，请安排付款申请或后续跟进",
        WorkItemType::PurchaseSourceUpdate => "销售单已变更，需要更新采购依据",
        WorkItemType::FulfillmentOperation => "当前履约单据等待确认",
        WorkItemType::CustomerAcceptanceRegistration => "发货或交付已完成，需要登记客户验收",
        WorkItemType::PurchaseDirectReturn => "客户已申请直退供应商",
        WorkItemType::SalesReturnWarehouseInspection => "销售退货待仓储验收",
        WorkItemType::SalesReturnReshipExecution => "履约异常待执行补发或重做",
        WorkItemType::PurchaseReturnOutbound => "公司仓采购退货待出库",
        WorkItemType::PurchaseReturnRefund => "退货款待处理",
        WorkItemType::PurchaseReturnInvoice => "退货进项红票待登记",
        WorkItemType::PurchaseReturnArrange => "退货已入公司仓，待采购安排退供应商或采购变更",
        WorkItemType::SalesReturnCustomerRefund => "销售退货待办理客户退款",
        WorkItemType::SalesReturnRedInvoice => "销售退货待办理销项红票",
        WorkItemType::SupplierPaymentExecution => "采购应付已确认，需要安排付款",
        WorkItemType::SalesInvoiceExecution => "销售应收已确认，需要安排销项开票",
        WorkItemType::PurchaseOrderReview => "采购已提交，需要核对成本、进项税和付款条件",
        WorkItemType::SalesChangeImpactReview => "销售变更待核对履约影响",
        WorkItemType::SalesChangeFinanceReview => "销售变更待核对财务影响",
        WorkItemType::CardFundsReview => "卡券票款待复核",
        WorkItemType::CardFundsDeltaReview => "票款差额待复核",
        WorkItemType::OwnershipMigrationSalesConfirmation => "客户归属迁移待销售确认",
        WorkItemType::OwnershipMigrationFinanceConfirmation => "客户归属迁移待财务确认",
        WorkItemType::InventoryAdjustmentReview => "库存调整待复核",
        WorkItemType::FinanceCorrectionReview => "财务纠错待复核",
        WorkItemType::SupplierSettlementReview => "供应商结算待复核",
        WorkItemType::SupplierPortalReview => "供应商申请待采购确认",
        WorkItemType::ImportBusinessConfirmation => "导入试算待业务确认",
        WorkItemType::IntegrationResultUnknown => "集成结果待确认",
        WorkItemType::BusinessException => "业务异常待处理",
        WorkItemType::ApprovalRework => "审批已驳回，需要原提交人处理",
        WorkItemType::DocumentApproval => "单据待审批",
    }
}

fn default_impact_summary(work_item_type: WorkItemType) -> &'static str {
    match work_item_type {
        WorkItemType::SalesInquiryProcessing => "反馈发布前销售无法确认本轮供给或开单依据",
        WorkItemType::ProcurementOrderCreation => "不建单则对应销售行无法进入采购执行",
        WorkItemType::PurchasePaymentArrangement => "未提交付款申请的金额尚未进入财务审核，请按付款约定跟进",
        WorkItemType::PurchaseSourceUpdate => "不处理则采购仍按变更前的销售数量或交付要求执行",
        WorkItemType::FulfillmentOperation => "不确认则本次收货、发货或交付不能形成正式事实",
        WorkItemType::CustomerAcceptanceRegistration => "不登记则销售明细不能完成履约",
        WorkItemType::PurchaseDirectReturn => "客户已申请直退供应商",
        WorkItemType::SalesReturnWarehouseInspection => {
            "不完成退货验收则无法恢复合格库存或继续后续退换货处理"
        },
        WorkItemType::SalesReturnReshipExecution => "不完成补发或重做则客户无法对补发批次签收验收",
        WorkItemType::PurchaseReturnOutbound => "不出库则库存不扣减且采购无法进入退货减量与款票结算",
        WorkItemType::PurchaseReturnRefund => "退货款待处理",
        WorkItemType::PurchaseReturnInvoice => "退货进项红票待登记",
        WorkItemType::PurchaseReturnArrange => "不安排退供应商或采购减量则采购侧无法完成退货闭环",
        WorkItemType::SalesReturnCustomerRefund => "不办理客户退款则销售退货无法完成资金结清",
        WorkItemType::SalesReturnRedInvoice => "不办理销项红票则销售退货无法完成发票冲红",
        WorkItemType::SupplierPaymentExecution => "不登记则应付无法完成付款核销",
        WorkItemType::SalesInvoiceExecution => "不登记则销售应收无法完成销项开票",
        WorkItemType::PurchaseOrderReview => "不审核则不能形成应付、不能付款",
        WorkItemType::SalesChangeImpactReview => "不复核则销售变更不能继续履约",
        WorkItemType::SalesChangeFinanceReview => "不复核则销售变更金额不能入账",
        WorkItemType::CardFundsReview | WorkItemType::CardFundsDeltaReview => "该历史复核功能已停用",
        WorkItemType::ApprovalRework => "重新提交前单据不会继续审批或生效",
        WorkItemType::DocumentApproval => "不审批则单据不能生效",
        WorkItemType::OwnershipMigrationSalesConfirmation
        | WorkItemType::OwnershipMigrationFinanceConfirmation => "不确认则客户归属不能完成迁移",
        WorkItemType::InventoryAdjustmentReview => "不复核则库存调整不能入账",
        WorkItemType::FinanceCorrectionReview => "不复核则财务纠错不能入账",
        WorkItemType::SupplierSettlementReview => "不复核则供应商结算不能确认",
        WorkItemType::SupplierPortalReview => "确认前申请内容不进入正式业务，新建商品规格保持未上架",
        WorkItemType::ImportBusinessConfirmation => "不确认则导入范围不能落地",
        WorkItemType::IntegrationResultUnknown | WorkItemType::BusinessException => {
            "不处理则异常会继续挡住后续业务"
        },
    }
}

fn is_usable_impact(text: &str, work_item_type: WorkItemType) -> bool {
    is_user_facing_copy(text)
        && !text.contains("打开业务对象")
        && !text.starts_with(&format!("{}：", work_item_type.label()))
        && !is_identity_echo_impact(text, work_item_type)
}

// 识别只复读任务类型或单号、没有说明后果的影响摘要。
// 复读身份时应丢弃并回退类型默认后果。
//
// `text`：任务上保存的影响摘要。
fn is_identity_echo_impact(text: &str, work_item_type: WorkItemType) -> bool {
    match work_item_type {
        WorkItemType::PurchaseOrderReview => text.contains("待财务审核") && !text.contains("不审核"),
        _ => false,
    }
}

fn is_user_facing_copy(text: &str) -> bool {
    !text.is_ascii()
}

/// 把含税金额格式化为带千分位的人民币文案。
/// 返回如 `¥12,800` 的展示串。
pub fn format_yuan(amount: &Amount) -> String {
    let raw = amount.to_decimal().normalize().to_string();
    let (int_part, frac) = raw.split_once('.').unwrap_or((raw.as_str(), ""));
    let grouped = group_int(int_part);
    if frac.is_empty() || frac.chars().all(|ch| ch == '0') {
        format!("¥{grouped}")
    } else {
        format!("¥{grouped}.{frac}")
    }
}

fn group_int(int_part: &str) -> String {
    let (sign, digits) = int_part.strip_prefix('-').map(|digits| ("-", digits)).unwrap_or(("", int_part));
    let mut grouped = String::new();
    for (index, ch) in digits.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{sign}{}", grouped.chars().rev().collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_label_maps_known_codes_and_hides_internal_events() {
        assert_eq!(
            reason_label(
                Some("procurement_confirmation_dispatched"),
                WorkItemType::ImportBusinessConfirmation
            ),
            "销售已提交，需要采购确认能否供货"
        );
        assert_eq!(
            reason_label(
                Some("LOW_MARGIN_APPROVED_PROCUREMENT_CONFIRMATION"),
                WorkItemType::ImportBusinessConfirmation
            ),
            "低毛利已获上级通过，需要采购重新确认供货"
        );
        assert_eq!(
            reason_label(Some("unknown_internal_event"), WorkItemType::PurchaseOrderReview),
            "采购已提交，需要核对成本、进项税和付款条件"
        );
        assert_eq!(
            reason_label(Some("purchase_order_review_resubmitted"), WorkItemType::PurchaseOrderReview),
            "采购已再次提交，需要重新核对成本与付款条件"
        );
        let changed_payable =
            reason_label(Some("PAYABLE_REOPENED_BY_PURCHASE_CHANGE"), WorkItemType::SupplierPaymentExecution);
        let reversed_payment =
            reason_label(Some("PAYABLE_REOPENED_BY_REVERSAL"), WorkItemType::SupplierPaymentExecution);
        assert_eq!(changed_payable, "采购变更增加了应付金额，需要继续安排付款");
        assert_eq!(reversed_payment, "付款已冲正，应付余额需要重新安排付款");
        assert_ne!(changed_payable, reversed_payment);
        assert_eq!(
            reason_label(Some("客户资料缺失"), WorkItemType::ImportBusinessConfirmation),
            "客户资料缺失"
        );
        assert_eq!(
            reason_label(
                Some("CUSTOMER_ACCEPTANCE_REOPENED_BY_REVERSAL"),
                WorkItemType::CustomerAcceptanceRegistration
            ),
            "客户验收已冲正，需要销售重新登记验收结果"
        );
    }

    #[test]
    fn impact_summary_rejects_templates_and_mechanism_words() {
        assert_eq!(
            usable_impact_summary(Some("导入业务确认：销售提交 1"), WorkItemType::ImportBusinessConfirmation),
            "不确认则导入范围不能落地"
        );
        assert_eq!(
            usable_impact_summary(Some("请打开业务对象核对影响。"), WorkItemType::CardFundsReview),
            "该历史复核功能已停用"
        );
        assert_eq!(
            usable_impact_summary(Some("同步差额待复核"), WorkItemType::CardFundsDeltaReview),
            "同步差额待复核"
        );
        assert_eq!(
            usable_impact_summary(
                Some("采购单 PO-20260817-9a550b 待财务审核"),
                WorkItemType::PurchaseOrderReview
            ),
            "不审核则不能形成应付、不能付款"
        );
    }

    #[test]
    fn owner_display_name_never_uses_placeholder_token() {
        let mut names = HashMap::new();
        names.insert("u1".to_string(), " 周航 ".to_string());
        names.insert("u2".to_string(), "当前处理人".to_string());
        names.insert("u3".to_string(), " u3 ".to_string());
        assert_eq!(resolve_owner_display_name("u1", &names), "周航");
        assert_eq!(resolve_owner_display_name("u2", &names), UNRESOLVED_OWNER_DISPLAY_NAME);
        assert_eq!(resolve_owner_display_name("u3", &names), UNRESOLVED_OWNER_DISPLAY_NAME);
        assert_eq!(resolve_owner_display_name("missing", &names), UNRESOLVED_OWNER_DISPLAY_NAME);
    }

    #[test]
    fn next_action_hint_tells_user_what_to_do() {
        assert!(next_action_hint(WorkItemType::ImportBusinessConfirmation).contains("逐行确认可供数量"));
        assert!(next_action_hint(WorkItemType::PurchaseOrderReview).contains("核对供应商、含税成本、进项税"));
        assert!(!next_action_hint(WorkItemType::PurchaseOrderReview).contains("打开业务对象"));
        assert_eq!(next_action_hint(WorkItemType::DocumentApproval), "核对本页事实后，确认通过或驳回。");
        assert_eq!(
            next_action_hint(WorkItemType::SupplierPaymentExecution),
            "核对收款账户、应付金额和银行回单后，登记付款并完成核销。"
        );
        assert_eq!(
            next_action_hint(WorkItemType::FulfillmentOperation),
            "核对来源、数量和履约信息后，提交本次确认。"
        );
        assert_eq!(
            next_action_hint(WorkItemType::CustomerAcceptanceRegistration),
            "核对客户签收数量并上传签收单凭证后，登记并提交客户验收。"
        );
        assert_eq!(
            next_action_hint(WorkItemType::SalesInvoiceExecution),
            "核对本页待开金额后，登记销项发票并完成分配。"
        );
        assert_eq!(default_impact_summary(WorkItemType::DocumentApproval), "不审批则单据不能生效");
    }
}
