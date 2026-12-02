use erp_supply::ports::connector::common::ConnectorError;

use crate::mapping;

pub(crate) fn address_data_duplicate() -> ConnectorError {
    mapping("京东地址候选重复或资料不完整")
}

pub(crate) fn address_connection_mismatch() -> ConnectorError {
    mapping("京东地址与原连接或已确认信息不符，请重新核对")
}

pub(crate) fn address_result_unrecognized() -> ConnectorError {
    mapping("京东地址有效性结果未识别")
}

pub(crate) fn selection_address_invalid() -> ConnectorError {
    mapping("请选择京东上一层地址候选后继续")
}

pub(crate) fn save_delivery_invalid() -> ConnectorError {
    mapping("请通过原已保存的配送资料恢复京东收货信息")
}

pub(crate) fn scope_out_of_range() -> ConnectorError {
    mapping("京东预检有效期超出范围")
}

pub(crate) fn options_invalid() -> ConnectorError {
    mapping("京东预检有效期溢出")
}

pub(crate) fn address_identity_missing() -> ConnectorError {
    mapping("京东原地址准备身份缺失")
}

pub(crate) fn confirmation_shipping_address_invalid() -> ConnectorError {
    mapping("请先确认京东四级收货地址")
}

pub(crate) fn address_binding_incomplete() -> ConnectorError {
    mapping("京东原地址绑定不完整")
}

pub(crate) fn address_context_missing() -> ConnectorError {
    mapping("京东地址上下文缺少原四级资料")
}

pub(crate) fn shipping_address_account_changed() -> ConnectorError {
    mapping("京东收货地址或账号已变化，请重新核验")
}

pub(crate) fn delivery_data_mismatch() -> ConnectorError {
    mapping("京东配送选项与原收件资料、数量或批准费用不符，请重新预检")
}

pub(crate) fn freight_amount_precision() -> ConnectorError {
    mapping("京东运费金额或精度无效")
}

pub(crate) fn freight_disallowed() -> ConnectorError {
    mapping("京东运费不能为负数")
}

pub(crate) fn data_failed() -> ConnectorError {
    mapping("京东协议资料摘要失败")
}

pub(crate) fn data_encoding_failed() -> ConnectorError {
    mapping("京东协议资料编码失败")
}

pub(crate) fn delivery_data_invalid() -> ConnectorError {
    mapping("京东配送资料信息过大，请刷新后重试")
}

pub(crate) fn decode_delivery_data_invalid() -> ConnectorError {
    mapping("京东配送资料信息无效，请刷新后重试")
}

pub(crate) fn delivery_delivery_data_invalid() -> ConnectorError {
    mapping("京东配送资料信息已失效，请重新核验")
}

pub(crate) fn delivery_data_format_invalid() -> ConnectorError {
    mapping("京东配送资料信息格式无效，请刷新后重试")
}

pub(crate) fn line_invalid() -> ConnectorError {
    mapping("京东预检明细须为1至100行")
}

pub(crate) fn address_confirmation_invalid() -> ConnectorError {
    mapping("京东四级地址未确认")
}

pub(crate) fn child_order_waybill_duplicate() -> ConnectorError {
    mapping("京东同一子单返回重复三方运单，请核对物流资料")
}

pub(crate) fn waybill_conflict() -> ConnectorError {
    mapping("京东同一运单返回冲突承运信息，请核对原结果")
}

pub(crate) fn identity_invalid() -> ConnectorError {
    mapping("京东物流轨迹身份或长度无效")
}

pub(crate) fn source_time_invalid() -> ConnectorError {
    mapping("京东物流轨迹来源时间格式无效")
}

pub(crate) fn encryption_failed() -> ConnectorError {
    mapping("京东物流轨迹加密失败")
}

pub(crate) fn delivery_child_order_owner_mismatch() -> ConnectorError {
    mapping("京东配送信息与原子单或第三方订单归属不一致")
}

pub(crate) fn waybill_verification_invalid() -> ConnectorError {
    mapping("京东运单不属于当前已核实子单，请核对拆单后的物流资料")
}

pub(crate) fn waybill_format_missing() -> ConnectorError {
    mapping("京东运单号缺失或格式无效")
}

pub(crate) fn format_invalid() -> ConnectorError {
    mapping("京东承运信息格式无效")
}
