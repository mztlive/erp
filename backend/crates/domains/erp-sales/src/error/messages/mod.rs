//! 按业务能力管理的错误文案。

pub(crate) mod command_receipt {
    use crate::Error;

    pub(crate) fn command_conflict() -> Error {
        Error::ConflictError("同一操作号已用于不同的销售命令".into())
    }

    pub(crate) fn command_receipt_invalid() -> Error {
        Error::Internal("销售命令回执格式无效".into())
    }

    pub(crate) fn command_receipt_mismatch() -> Error {
        Error::Internal("销售命令回执与业务对象不一致".into())
    }

    pub(crate) fn key_trim_invalid() -> Error {
        Error::ValidationError("操作号不能为空".into())
    }
}

pub(crate) mod sales_inquiry;

pub(crate) mod sales_inquiry_import {
    use crate::Error;

    pub(crate) fn customer_import_not_found_or_unavailable() -> Error {
        Error::NotFound("客户导入预览不存在或不可用".into())
    }

    pub(crate) fn errors_invalid() -> Error {
        Error::ValidationError("预览存在错误，修正或移除错误行后重新预览".into())
    }

    pub(crate) fn file_create_conflict() -> Error {
        Error::ConflictError("该文件预览已创建询价，请打开原询价".into())
    }

    pub(crate) const GROUP_DELIVERIES_PRODUCT_NOT_FOUND: &str = "商品不存在或不可选用，或未列入商品清单";
    pub(crate) fn import_command_invalid() -> Error {
        Error::Internal("导入命令回执无效".into())
    }

    pub(crate) fn import_conflict() -> Error {
        Error::ConflictError("同一操作号已用于不同的导入确认".into())
    }

    pub(crate) fn import_expired() -> Error {
        Error::ConflictError("导入预览已过期，请重新预览".into())
    }

    pub(crate) fn import_not_found_or_unavailable() -> Error {
        Error::NotFound("导入预览不存在或不可用".into())
    }

    pub(crate) fn inquiry_revision_changed() -> Error {
        Error::ConflictError("询价需求版本或导入文件已变化，请重新预览后再提交".into())
    }

    pub(crate) const PRODUCT_NOT_FOUND: &str = "商品不存在或不可选用";
    pub(crate) const PRODUCT_PUSH_ISSUE: &str = "至少填写一条商品需求";
    pub(crate) const QUANTITY_INVALID: &str = "数量格式无效，最多 6 位小数";
    pub(crate) const QUANTITY_PRODUCT_REQUIRED: &str = "配送数量合计必须等于商品需求数量";
    pub(crate) const QUANTITY_SCOPE_OUT_OF_RANGE: &str = "数量合计超出允许范围";
    pub(crate) const RESOLVE_REGION_ERR: &str = "省、市、区县无法唯一匹配，请填写完整标准名称或地区代码";
    pub(crate) fn result_duplicate() -> Error {
        Error::ValidationError("请明确确认预览中的重复配送行合并结果".into())
    }

    pub(crate) const SALE_PRICE_DISALLOWED: &str = "销售价不得为负数";
    pub(crate) const SALE_PRICE_INVALID: &str = "销售价格式无效，最多 4 位小数";
    pub(crate) const SKU_CODE_REQUIRED: &str = "SKU 编码必须为文本，保留前导零";
    pub(crate) const SKU_PRODUCT_PUSH_ISSUE: &str = "商品清单同一 SKU 只允许一行";
    pub(crate) const SKU_SHIPPING_ADDRESS_PUSH_ISSUE: &str = "同 SKU、交期及交付条件最多允许 100 个收货地址";
    pub(crate) const SUM_QUANTITIES_QUANTITY_SCOPE_OUT_OF_RANGE: &str = "数量合计超出允许范围";
    pub(crate) const UNIT_PRODUCT_MISMATCH: &str = "单位与当前公司商品不一致";

    pub(crate) const DELIVERY_DATE_REQUIRED: &str = "请填写要求交付日期";
    pub(crate) const DELIVERY_DATE_INVALID: &str =
        "交付日期无效，请填写 YYYY-MM-DD 文本或不含时间的 Excel 日期";
    pub(crate) const DELIVERY_PHONE_REQUIRED: &str = "请填写联系电话";
    pub(crate) const DELIVERY_PHONE_INVALID: &str =
        "数字电话仅支持 11 位大陆手机号；座机、国际号码等请按文本填写并核对前导零";
    pub(crate) fn delivery_field_invalid(label: &str, limit: usize) -> String {
        format!("{label}不能为空且不得超过 {limit} 字")
    }
    pub(crate) const PREVIEW_EXPIRY_TIME: &str = "预览到期时间";
}

pub(crate) mod sales_order;

pub(crate) mod sales_review;

pub(crate) mod sales_selection;

pub(crate) mod shared {
    use crate::Error;

    pub(crate) const CUSTOMER_NAME_REQUIRED: &str = "客户名称不能为空";
    pub(crate) const CUSTOMER_NAME_TOO_LONG: &str = "客户名称过长";
    pub(crate) const DRAFT_REVISION_MUST_BE_POSITIVE: &str = "草稿版本必须为正整数";
    pub(crate) const FULFILLMENT_REQUIRED: &str = "卡券类目与卡券履约期限必须同时提供或同时省略";
    pub(crate) const LINE_NO_MUST_BE_POSITIVE: &str = "行号必须为正整数";
    pub(crate) const NAME_REQUIRED: &str = "销售项名称不能为空";
    pub(crate) const NAME_TOO_LONG: &str = "销售项名称过长";
    pub(crate) const ORGANIZATION_REQUIRED: &str = "业务组织不能为空";
    pub(crate) const SALES_ORDER_SUBMISSION_MISMATCH: &str = "销售单业务性质与提交不一致";
    pub(crate) const SUBMISSION_MUST_BE_POSITIVE: &str = "提交序号必须为正整数";
    pub(crate) const SUBMISSION_REQUIRED: &str = "提交人不能为空";
    pub(crate) const SUBMISSION_TOO_LONG: &str = "提交人过长";
    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }
}
