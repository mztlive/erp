use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::{error, mapping};

pub(crate) fn catalog_quantity_exceeded() -> ConnectorError {
    mapping("京东目录返回数量超过请求上限")
}

pub(crate) fn number_format_invalid() -> ConnectorError {
    mapping("京东订货编号格式无效")
}

pub(crate) fn source_group_changed() -> ConnectorError {
    error(
        SupplierFailureClass::MappingError,
        "JD_VOP_SOURCE_GROUP_CHANGED",
        "京东商品分组已变化，请先核验来源身份",
    )
}

pub(crate) fn authorization_product_pool_invalid() -> ConnectorError {
    mapping("京东授权商品池编号无效")
}

pub(crate) fn authorization_product_pool_scope_invalid() -> ConnectorError {
    mapping("京东授权商品池范围无效或过大")
}

pub(crate) fn membership_proof_authorization_product_pool_invalid() -> ConnectorError {
    mapping("京东授权商品池范围无效")
}

pub(crate) fn product_pool_page_invalid() -> ConnectorError {
    mapping("京东商品池页面范围证据无效")
}

pub(crate) fn product_request_mismatch() -> ConnectorError {
    mapping("京东商品详情与请求编号不一致")
}

pub(crate) fn read_product_duplicate() -> ConnectorError {
    mapping("京东单项读取返回重复商品")
}

pub(crate) fn product_contract_out_of_range() -> ConnectorError {
    mapping("京东商品类目层级超出合同范围")
}

pub(crate) fn catalog_checkpoint_failed() -> ConnectorError {
    mapping("京东目录检查点编码失败")
}

pub(crate) fn catalog_checkpoint_invalid() -> ConnectorError {
    mapping("京东目录检查点过大")
}

pub(crate) fn decode_cursor_catalog_checkpoint_invalid() -> ConnectorError {
    mapping("京东目录检查点无效")
}

pub(crate) fn catalog_catalog_checkpoint_invalid() -> ConnectorError {
    mapping("京东目录检查点已失效")
}

pub(crate) fn catalog_checkpoint_format_invalid() -> ConnectorError {
    mapping("京东目录检查点格式无效")
}

pub(crate) fn catalog_checkpoint_mismatch() -> ConnectorError {
    mapping("京东目录检查点与当前连接不符")
}

pub(crate) fn catalog_invalid() -> ConnectorError {
    mapping("京东目录偏移量未推进")
}

pub(crate) fn incremental_unsupported() -> ConnectorError {
    error(
        SupplierFailureClass::CapabilityGap,
        "JD_VOP_INCREMENTAL_UNSUPPORTED",
        "京东目录变更须通过消息定向补查或完整校对",
    )
}

pub(crate) fn catalog_disallowed() -> ConnectorError {
    mapping("京东目录页大小不能超过100")
}

pub(crate) fn product_number_invalid() -> ConnectorError {
    mapping("京东商品编号或名称无效")
}

pub(crate) fn spu_name_missing() -> ConnectorError {
    mapping("京东SPU缺少共有名称，请先核实来源资料")
}

pub(crate) fn quote_request_mismatch() -> ConnectorError {
    mapping("京东报价与请求商品不一致")
}

pub(crate) fn purchase_price_format_invalid() -> ConnectorError {
    mapping("京东采购价格式无效")
}

pub(crate) fn purchase_price_precision() -> ConnectorError {
    mapping("京东采购价精度无效")
}

pub(crate) fn availability_status_unrecognized() -> ConnectorError {
    mapping("京东上下架状态未识别")
}

pub(crate) fn image_request_mismatch() -> ConnectorError {
    mapping("京东图片与请求商品不一致")
}

pub(crate) fn image_recognition_unrecognized() -> ConnectorError {
    mapping("京东图片有效性标记未识别")
}

pub(crate) fn image_sort_order_invalid() -> ConnectorError {
    mapping("京东图片顺序格式无效")
}

pub(crate) fn quote_promotion_unrecognized() -> ConnectorError {
    mapping("京东报价促销状态未识别，请先核实来源价格")
}

pub(crate) fn source_procurement_invalid() -> ConnectorError {
    mapping("京东来源采购数量限制格式无效")
}

pub(crate) fn source_procurement_must_be_positive() -> ConnectorError {
    mapping("京东来源采购数量限制必须为正")
}

pub(crate) fn source_tax_rate_invalid() -> ConnectorError {
    mapping("京东来源税率格式无效")
}

pub(crate) fn source_tax_rate_out_of_range() -> ConnectorError {
    mapping("京东来源税率超出范围")
}

pub(crate) fn source_tax_rate_precision() -> ConnectorError {
    mapping("京东来源税率精度无效")
}

pub(crate) fn format_invalid() -> ConnectorError {
    mapping("京东类目路径格式无效")
}

pub(crate) fn index_category_parent_id_invalid() -> ConnectorError {
    mapping("京东类目父子关系不一致")
}
