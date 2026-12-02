//! 按业务能力管理的错误文案。

pub(crate) mod demo_master_data {
    use crate::Error;

    pub(crate) fn approval_node_failed() -> Error {
        Error::Internal("审批节点过多".into())
    }

    pub(crate) fn configuration_invalid() -> Error {
        Error::ValidationError("演示供给配置格式有误，请联系支持人员核对".into())
    }

    pub(crate) fn configuration_validation_invalid() -> Error {
        Error::ValidationError("演示供给配置内容校验未通过，请联系支持人员核对".into())
    }

    pub(crate) const CREATE_FAILED: &str = "创建总部后未返回部门";
    pub(crate) fn create_product_failed() -> Error {
        Error::Internal("卡券创建后未返回商品 ID".into())
    }

    pub(crate) fn customer_command_missing() -> Error {
        Error::NotFound("演示客户命令缺少客户".into())
    }

    pub(crate) fn customer_create_not_found() -> Error {
        Error::NotFound("演示客户创建后未能读回".into())
    }

    pub(crate) fn data_forbidden() -> Error {
        Error::Forbidden("当前环境未开放演示主数据".into())
    }

    pub(crate) fn data_invalid() -> Error {
        Error::ValidationError("演示初始化数据格式有误，请联系支持人员核对".into())
    }

    pub(crate) fn data_validation_invalid() -> Error {
        Error::ValidationError("演示初始化数据校验未通过，请联系支持人员核对".into())
    }

    pub(crate) fn keys_contains_procurement_responsibility_owner_invalid() -> Error {
        Error::ValidationError("演示默认责任人未定义".into())
    }

    pub(crate) fn keys_insert_row_invalid() -> Error {
        Error::ValidationError("演示供给清单中有重复的登记项，请联系支持人员核对".into())
    }

    pub(crate) fn maintenance_unavailable() -> Error {
        Error::NotFound("卡券维护账号不可用".into())
    }

    pub(crate) fn number_missing() -> Error {
        Error::ValidationError("演示资料清单有缺少编号或编号重复的项目，请联系支持人员核对".into())
    }

    pub(crate) fn number_reservation_blocked() -> Error {
        Error::BusinessLogicError("演示编号已被未登记的资料占用，请先核对资料归属".into())
    }

    pub(crate) fn position_key_duplicate() -> Error {
        Error::ValidationError("演示岗位键或登录名重复".into())
    }

    pub(crate) fn position_permission_required() -> Error {
        Error::ValidationError("每个演示岗位必须声明必要操作权限".into())
    }

    pub(crate) fn procurement_pagination_overflow() -> Error {
        Error::Internal("采购责任规则分页溢出".into())
    }

    pub(crate) fn procurement_quantity_overflow() -> Error {
        Error::Internal("采购责任规则数量溢出".into())
    }

    pub(crate) fn product_invalid() -> Error {
        Error::ValidationError("可售准备只接受商品".into())
    }

    pub(crate) fn product_missing() -> Error {
        Error::NotFound("演示商品缺少当前修订".into())
    }

    pub(crate) fn product_not_found() -> Error {
        Error::NotFound("演示商品尚未登记".into())
    }

    pub(crate) fn product_required() -> Error {
        Error::ValidationError("商品补齐必须使用商品种子".into())
    }

    pub(crate) fn product_restore_unavailable() -> Error {
        Error::NotFound("演示商品已不在库中，无法恢复".into())
    }

    pub(crate) fn product_specification_invalid() -> Error {
        Error::ValidationError("演示商品需使用清单中为它准备的规格，请联系支持人员核对商品设置".into())
    }

    pub(crate) fn record_restore_unavailable() -> Error {
        Error::NotFound("演示记录已不在库中，无法恢复".into())
    }

    pub(crate) fn sku_configuration_required() -> Error {
        Error::ValidationError("每个演示 SKU 必须配置至少一条初始供给".into())
    }

    pub(crate) fn sku_missing() -> Error {
        Error::NotFound("演示 SKU 缺少当前修订".into())
    }

    pub(crate) fn sku_not_found() -> Error {
        Error::NotFound("演示 SKU 当前修订不存在".into())
    }

    pub(crate) fn sku_product_required() -> Error {
        Error::ValidationError("演示卡券的商品与 SKU 编号必须相同且无规格组合".into())
    }

    pub(crate) fn sku_required() -> Error {
        Error::ValidationError("演示卡券必须只有一个 SKU".into())
    }

    pub(crate) fn supplier_create_not_found() -> Error {
        Error::NotFound("演示供应商创建后未能读回".into())
    }

    pub(crate) fn update_request_product_not_found() -> Error {
        Error::NotFound("演示商品当前修订不存在".into())
    }

    pub(crate) fn validate_invalid() -> Error {
        Error::ValidationError("演示分类须建在最上一级，请联系支持人员核对分类设置".into())
    }

    pub(crate) fn verify_sellable_product_invalid() -> Error {
        Error::ValidationError("演示商品未通过当前销售资格，请检查商品启停、价格、供给有效期和可供状态后重试；已有人工供给配置未覆盖".into())
    }

    pub(crate) fn voucher_request_configuration_validation_invalid() -> Error {
        Error::ValidationError("演示卡券配置校验未通过，请联系支持人员核对".into())
    }

    pub(crate) fn warehouse_not_found() -> Error {
        Error::NotFound("演示仓库未能读回，请核对登记记录".into())
    }
}
