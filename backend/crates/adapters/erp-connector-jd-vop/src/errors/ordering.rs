use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::{error, mapping};

pub(crate) fn original_order_confirmation_unverified() -> ConnectorError {
    mapping("京东原订单确认状态尚未核实，请继续查询原结果")
}

pub(crate) fn original_order_confirmation_missing() -> ConnectorError {
    mapping("京东原订单确认资料缺失，请刷新后重试")
}

pub(crate) fn original_child_order_cancellation_already_cancelled() -> ConnectorError {
    mapping("京东原子单已取消，不能继续确认")
}

pub(crate) fn original_child_order_confirmation_invalid() -> ConnectorError {
    mapping("京东原子单确认状态未知，请继续查询原结果")
}

pub(crate) fn partial_cancel_unsupported() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "JD_VOP_PARTIAL_CANCEL_UNSUPPORTED",
        "京东取消须按已核实的当前子单完整申请",
    )
}

pub(crate) fn cancellation_identity_invalid() -> ConnectorError {
    mapping("京东取消原动作身份或原因无效")
}

pub(crate) fn cancellation_status_already_cancelled() -> ConnectorError {
    mapping("京东原单已取消或取消状态尚未核实，请查询原结果")
}

pub(crate) fn confirmation_status_unverified() -> ConnectorError {
    mapping("京东原单确认状态尚未核实，不能申请取消")
}

pub(crate) fn cancellation_child_order_invalid() -> ConnectorError {
    mapping("京东取消进度不属于原子单")
}

pub(crate) fn cancellation_status_unverified() -> ConnectorError {
    mapping("京东取消进度状态暂未核实，请稍后重新查询")
}

pub(crate) fn original_child_order_not_visible() -> ConnectorError {
    mapping("京东原子单暂不可见，请继续查询原结果")
}

pub(crate) fn query_duplicate() -> ConnectorError {
    mapping("京东订单查询返回重复单据，请先核实原结果")
}

pub(crate) fn child_order_split_order_changed() -> ConnectorError {
    mapping("京东子单拆单关系或附加服务已变化，请刷新并重新核实")
}

pub(crate) fn cancellation_validation_invalid() -> ConnectorError {
    mapping("京东可取消校验未唯一覆盖原订单")
}

pub(crate) const CANCELLATION_DISALLOWED: &str = "京东当前不允许取消该订单，请核对原单状态及取消权限";

pub(crate) fn original_order_cancellation_unverified() -> ConnectorError {
    mapping("京东原订单可取消状态尚未核实")
}

pub(crate) fn child_order_missing() -> ConnectorError {
    mapping("京东子单详情缺失")
}

pub(crate) fn shipment_verification_unverified() -> ConnectorError {
    mapping("京东发货订单类型尚未核实为普通实物或厂家直送，请核对原订单")
}

pub(crate) fn child_order_shipment_conflict() -> ConnectorError {
    mapping("京东子单存在拒收、退回或发货状态冲突，请核对原履约记录")
}

pub(crate) fn original_root_order_not_visible() -> ConnectorError {
    mapping("京东原根订单关系尚未完整可见")
}

pub(crate) fn evidence_encoding_failed() -> ConnectorError {
    mapping("京东订单证据编码失败")
}

pub(crate) fn source_evidence_failed() -> ConnectorError {
    mapping("京东订单来源证据加密失败")
}

pub(crate) fn orders_len_previous_invalid() -> ConnectorError {
    mapping("京东子订单或原父订单暂不可见，请继续查询原结果")
}

pub(crate) fn original_order_fulfillment_unsupported() -> ConnectorError {
    mapping("京东原订单包含尚未支持的专门履约流程")
}

pub(crate) fn previous_order_invalid() -> ConnectorError {
    mapping("京东同一订单返回冲突事实")
}

pub(crate) fn query_scope_exceeded() -> ConnectorError {
    mapping("京东订单树超过本次有界查询范围")
}

pub(crate) fn orders_values_any_invalid() -> ConnectorError {
    mapping("京东订单树混入其他第三方订单")
}

pub(crate) fn query_result_mismatch() -> ConnectorError {
    mapping("京东查询结果与原订单身份不符")
}

pub(crate) fn number_procurement_duplicate() -> ConnectorError {
    mapping("京东重复订货编号的采购行缺少可证明的数量分配")
}

pub(crate) fn system_additional_unsupported() -> ConnectorError {
    mapping("京东订单含系统尚不支持的附加履约明细")
}

pub(crate) fn line_frozen_invalid() -> ConnectorError {
    mapping("京东订单明细不属于原冻结采购行")
}

pub(crate) fn child_order_quantity_invalid() -> ConnectorError {
    mapping("京东子单数量格式无效")
}

pub(crate) fn split_order_quantity_invalid() -> ConnectorError {
    mapping("京东拆单关系或逐行数量尚未守恒，请继续核实原订单")
}

pub(crate) fn line_verification_missing() -> ConnectorError {
    mapping("京东订单明细缺少可核实单价，已阻断确认")
}

pub(crate) fn line_unit_price_invalid() -> ConnectorError {
    mapping("京东订单明细单价格式无效")
}

pub(crate) fn line_unit_price_mismatch() -> ConnectorError {
    mapping("京东订单明细单价与原批准单价不一致，已阻断确认")
}

pub(crate) fn confirmation_status_unrecognized() -> ConnectorError {
    mapping("京东订单确认状态未识别")
}

pub(crate) fn cancellation_status_unrecognized() -> ConnectorError {
    mapping("京东订单取消状态未识别")
}

pub(crate) fn amount_format_invalid() -> ConnectorError {
    mapping("京东订单实际金额格式无效")
}

pub(crate) fn freight_format_invalid() -> ConnectorError {
    mapping("京东订单实际运费格式无效")
}

pub(crate) fn amount_disallowed() -> ConnectorError {
    mapping("京东订单金额不能为负数")
}

pub(crate) fn product_precision() -> ConnectorError {
    mapping("京东商品成本精度无效")
}

pub(crate) fn account_invoicing_invalid() -> ConnectorError {
    mapping("京东账号执行依据或开票资料尚未完整核实")
}

pub(crate) fn confirmation_funds_policy_required() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "JD_VOP_CONFIRMATION_FUNDS_POLICY_REQUIRED",
        "京东原订单确认的资金规则尚未核实，请先补齐账号接入依据",
    )
}

pub(crate) fn account_configuration_failed() -> ConnectorError {
    mapping("京东账号配置绑定编码失败")
}

pub(crate) fn invoice_data_incomplete() -> ConnectorError {
    mapping("京东增值税专用发票资料或集中开票方式不完整")
}

pub(crate) fn data_verification_unverified() -> ConnectorError {
    mapping("京东专票收票资料未核实")
}

pub(crate) fn address_verification_unverified() -> ConnectorError {
    mapping("京东专票收票人及四级地址未核实")
}

pub(crate) fn fulfillment_data_incomplete() -> ConnectorError {
    mapping("京东普通实物履约资料不完整或包含未支持的服务")
}

pub(crate) fn confirmation_shipping_address_invalid() -> ConnectorError {
    mapping("请先确认京东四级收货地址")
}

pub(crate) fn product_fulfillment_unverified() -> ConnectorError {
    mapping("京东商品普通实物履约资格尚未核实")
}

pub(crate) fn number_procurement_invalid() -> ConnectorError {
    mapping("同一京东订货编号的多个采购行须先核实数量分配")
}

pub(crate) fn product_additional_unverified() -> ConnectorError {
    mapping("京东商品附加选项或采购单价未核实")
}

pub(crate) fn quantity_invalid() -> ConnectorError {
    mapping("京东订购数量须为正整数")
}

pub(crate) fn quantity_scope_out_of_range() -> ConnectorError {
    mapping("京东订购数量超出范围")
}

pub(crate) fn integer_quantity_quantity_scope_out_of_range() -> ConnectorError {
    mapping("京东订购数量超出接口范围")
}

pub(crate) fn number_format_invalid() -> ConnectorError {
    mapping("京东编号格式无效")
}

pub(crate) fn number_scope_out_of_range() -> ConnectorError {
    mapping("京东编号超出范围")
}

pub(crate) fn identifier_number_scope_out_of_range() -> ConnectorError {
    mapping("京东编号超出接口范围")
}

pub(crate) fn order_no_format_invalid() -> ConnectorError {
    mapping("京东原第三方订单号格式无效")
}

pub(crate) fn shipping_address_confirmation_invalid() -> ConnectorError {
    mapping("京东四级收货地址未确认")
}

pub(crate) fn shipping_address_invalid() -> ConnectorError {
    mapping("京东收货地址已失效，请重新确认")
}

pub(crate) fn inspect_invalid() -> ConnectorError {
    mapping("京东预检总额溢出")
}

pub(crate) fn preflight_invalid() -> ConnectorError {
    mapping("京东预检总额精度无效")
}

pub(crate) fn deposit_balance_missing() -> ConnectorError {
    mapping("京东未返回预存款余额")
}

pub(crate) fn deposit_balance_invalid() -> ConnectorError {
    mapping("京东预存款余额格式无效")
}

pub(crate) fn freight_quantity_invalid() -> ConnectorError {
    mapping("京东价格、运费、数量或可执行余额不符合批准范围")
}

pub(crate) fn quantity_frozen_invalid() -> ConnectorError {
    mapping("京东数量不符合原冻结采购限制")
}

pub(crate) fn product_additional_unsupported() -> ConnectorError {
    mapping("京东商品包含尚未支持的附加履约流程")
}

pub(crate) fn product_data_mismatch() -> ConnectorError {
    mapping("京东预检商品资料与冻结编号不一致")
}

pub(crate) fn procurement_quantity_invalid() -> ConnectorError {
    mapping("京东采购数量不满足当前起购或整倍数要求")
}

pub(crate) fn unit_invalid() -> ConnectorError {
    mapping("京东订购单位未取得，请先核实来源资料")
}

pub(crate) fn quantity_procurement_missing() -> ConnectorError {
    mapping("京东未返回本次数量的唯一采购报价")
}

pub(crate) fn quote_user_unsupported() -> ConnectorError {
    mapping("京东当前报价需要用户资格或促销限购核验，暂不支持自动采购")
}

pub(crate) fn quantity_procurement_invalid() -> ConnectorError {
    mapping("京东本次数量暂无采购报价")
}

pub(crate) fn unit_price_format_invalid() -> ConnectorError {
    mapping("京东预检单价格式无效")
}

pub(crate) fn procurement_quote_mismatch() -> ConnectorError {
    mapping("京东采购报价与已批准单价不一致")
}

pub(crate) fn inventory_verification_invalid() -> ConnectorError {
    mapping("京东可采或库存核验未完整覆盖采购行")
}

pub(crate) fn verification_product_missing() -> ConnectorError {
    mapping("京东可采核验缺少商品")
}

pub(crate) fn inventory_verification_missing() -> ConnectorError {
    mapping("京东库存核验缺少商品")
}

pub(crate) fn product_inventory_invalid() -> ConnectorError {
    mapping("京东商品不可采、库存不足或要求预订流程")
}

pub(crate) fn product_missing() -> ConnectorError {
    mapping("京东商品为在途或需调拨，尚未取得批准交付条件")
}

pub(crate) fn product_inventory_unverified() -> ConnectorError {
    mapping("京东商品无现货或库存状态未核实，暂不能自动采购")
}

pub(crate) fn inventory_quantity_invalid() -> ConnectorError {
    mapping("京东库存数量格式无效")
}

pub(crate) fn procurement_quantity_unavailable() -> ConnectorError {
    mapping("京东本次采购数量无法满足")
}

pub(crate) fn product_amount_overflow() -> ConnectorError {
    mapping("京东预检商品金额溢出")
}

pub(crate) fn product_amount_precision() -> ConnectorError {
    mapping("京东预检商品金额精度无效")
}

pub(crate) fn source_tax_rate_changed() -> ConnectorError {
    mapping("京东来源税率已变化，请重新核实供给和采购批准范围")
}

pub(crate) fn original_receipt_confirmation_not_visible() -> ConnectorError {
    mapping("京东原收货确认子单暂不可见，请继续查询原结果")
}

pub(crate) fn receipt_result_unknown() -> ConnectorError {
    error(
        SupplierFailureClass::ResultUnknown,
        "JD_VOP_RECEIPT_RESULT_UNKNOWN",
        "京东原收货确认结果待核实，请继续查询原结果",
    )
}

pub(crate) fn receiving_confirmation_invalid() -> ConnectorError {
    mapping("京东收货确认目标不是原订单当前有效子单，请核对拆单结果")
}

pub(crate) fn receipt_order_type_unverified() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "JD_VOP_RECEIPT_ORDER_TYPE_UNVERIFIED",
        "当前京东订单类型的收货通知规则需人工核实，请先核对原单",
    )
}

pub(crate) fn original_child_order_receiving_missing() -> ConnectorError {
    mapping("京东原子单收货状态尚未取得")
}

pub(crate) fn original_child_order_cancellation_unverified() -> ConnectorError {
    mapping("京东原子单取消状态未核实或已经取消，已阻断收货通知")
}

pub(crate) fn original_child_order_verification_unverified() -> ConnectorError {
    mapping("京东原子单尚未核实预占确认，已阻断收货通知")
}

pub(crate) fn original_child_order_receiving_status_missing_unrecognized() -> ConnectorError {
    mapping("京东原子单收货状态缺失、拒收或未识别，请核对原结果")
}

pub(crate) fn erp_receiving_missing() -> ConnectorError {
    mapping("京东收货通知缺少原动作、当前子单或完整ERP收到证据")
}

pub(crate) fn erp_evidence_missing_or_duplicate() -> ConnectorError {
    mapping("ERP收到证据的原冻结明细缺失或重复")
}

pub(crate) fn original_child_order_additional_invalid() -> ConnectorError {
    mapping("京东原子单含未支持的附加履约商品")
}

pub(crate) fn original_child_order_product_invalid() -> ConnectorError {
    mapping("京东原子单商品数量格式无效")
}

pub(crate) fn erp_scope_mismatch() -> ConnectorError {
    mapping("ERP实际收到范围与京东当前完整子单不一致，已阻断整单收货通知")
}

pub(crate) fn receiving_product_invalid() -> ConnectorError {
    mapping("京东收货商品数量须为接口范围内的正整数")
}

pub(crate) fn receiving_product_overflow() -> ConnectorError {
    mapping("京东收货商品数量合计超限")
}

pub(crate) fn receiving_product_out_of_range() -> ConnectorError {
    mapping("京东收货商品数量合计超出接口范围")
}
