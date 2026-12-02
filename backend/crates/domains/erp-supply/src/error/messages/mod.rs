//! 按业务能力管理的错误文案。

pub(crate) mod after_sales;

pub(crate) mod api_order;

pub(crate) mod authorization {
    pub(crate) const ENSURE_MODEL_QUERY_MISMATCH: &str = "供应查询授权模型不匹配";
    pub(crate) const FIELD_OWNER_MISMATCH: &str = "未登记本域归属字段";
    pub(crate) const OBJECT_FIELD_OWNER_MISMATCH: &str = "供应对象归属字段不是账号或组织身份";
    pub(crate) const OBJECT_REVISION_MISSING: &str = "授权对象缺少业务版本";
    pub(crate) const PERMISSION_OBJECT_MISSING: &str = "供应权限信息缺少对象标识，请刷新后重试";
    pub(crate) const PERMISSION_RESOURCE_INVALID: &str = "供应权限资源与访问器不符";
    pub(crate) const PREDICATE_INVALID: &str = "共享资料未登记该授权维度";
    pub(crate) const QUERY_MISMATCH: &str = "供应查询授权动作不匹配";
    pub(crate) const RESOURCE_INVALID: &str = "未登记本域授权资源";
    pub(crate) const SOURCE_INVALID: &str = "共享资料未登记来源关系";
}

pub(crate) mod catalog_adoption;

pub(crate) mod catalog_membership {
    use crate::Error;

    pub(crate) fn catalog_batch_invalid() -> Error {
        Error::ValidationError("目录池核对批次须为1至100条".into())
    }

    pub(crate) fn catalog_connection_missing() -> Error {
        Error::ValidationError("目录成员的连接或订货规格缺失".into())
    }

    pub(crate) fn catalog_connection_owner_mismatch() -> Error {
        Error::ConflictError("目录池扫描账号、连接或供应商归属已变化".into())
    }

    pub(crate) fn catalog_incomplete() -> Error {
        Error::ConflictError("目录池仍有旧成员未完成核对".into())
    }

    pub(crate) fn catalog_not_found() -> Error {
        Error::NotFound("原目录池扫描证据不存在".into())
    }

    pub(crate) fn catalog_scope_conflict() -> Error {
        Error::ConflictError("原目录池完整范围资格已失效".into())
    }

    pub(crate) fn connection_binding_conflict() -> Error {
        Error::ConflictError("该连接已绑定其他供应商账号，请新建连接保留原来源命名空间".into())
    }

    pub(crate) fn connection_catalog_conflict() -> Error {
        Error::ConflictError("该账号连接已有目录池扫描进行中，请恢复原任务".into())
    }

    pub(crate) fn finish_reconciliation_product_scope_disallowed() -> Error {
        Error::ConflictError("商品池范围未核实，不能完成负向核对".into())
    }

    pub(crate) fn product_invalid() -> Error {
        Error::ValidationError("商品池页面或成员证据不完整".into())
    }

    pub(crate) fn product_mismatch() -> Error {
        Error::ConflictError("商品池页面与原检查点不一致，请恢复原页面".into())
    }

    pub(crate) fn product_scope_disallowed() -> Error {
        Error::ConflictError("商品池范围尚未完整扫描，不能声明结束".into())
    }

    pub(crate) fn product_scope_invalid() -> Error {
        Error::ValidationError("成员页面不属于已冻结的商品池范围".into())
    }

    pub(crate) fn product_scope_out_of_range() -> Error {
        Error::ValidationError("商品池扫描进度超出范围".into())
    }

    pub(crate) fn product_source_invalid() -> Error {
        Error::ValidationError("商品池成员不属于本轮来源范围".into())
    }

    pub(crate) fn product_supplier_conflict() -> Error {
        Error::ConflictError("旧商品池成员不属于当前账号或供应商".into())
    }

    pub(crate) fn product_supplier_owner_mismatch() -> Error {
        Error::ConflictError("商品池成员供应商归属冲突".into())
    }

    pub(crate) fn product_task_owner_mismatch() -> Error {
        Error::ValidationError("商品池扫描任务或归属无效".into())
    }

    pub(crate) fn supplier_product_invalid() -> Error {
        Error::ValidationError("供应商授权商品池范围无效".into())
    }

    pub(crate) fn validate_pool_product_scope_disallowed() -> Error {
        Error::ValidationError("空商品池范围不能携带成员或后续页面".into())
    }
}

pub(crate) mod command_receipt {
    use crate::Error;

    pub(crate) fn command_invalid() -> Error {
        Error::Internal("供应链命令收据格式无效".into())
    }

    pub(crate) fn submission_conflict() -> Error {
        Error::ConflictError("同一次提交已用于其他业务单据，请先查看原操作结果".into())
    }

    pub(crate) const COMMAND_RECEIPT_MISMATCH: &str = "同一操作号已用于不同提交，请重新发起操作";
}

pub(crate) mod delivery_template {
    use crate::Error;

    pub(crate) const SELECTION_INVALID: &str = "请选择供给";
    pub(crate) fn supplier_template_conflict() -> Error {
        Error::ConflictError("该供应商已有同名配送模板".into())
    }

    pub(crate) fn template_blocked() -> Error {
        Error::BusinessLogicError("该模板仍被供给使用，请先为这些供给更换模板".into())
    }

    pub(crate) fn template_conflict() -> Error {
        Error::ConflictError("配送模板已被修改，请刷新后重试".into())
    }

    pub(crate) fn template_supplier_invalid() -> Error {
        Error::ValidationError("配送模板不属于所选供给的供应商".into())
    }
}

pub(crate) mod execution_budget {
    pub(crate) const FREIGHT_MISSING: &str = "运费分配缺少本次执行组";
    pub(crate) const FREIGHT_SUPPLIER_INVALID: &str =
        "批准运费涉及多个供应商平台连接，须先明确各连接费用预算";
    pub(crate) const PROCUREMENT_AMOUNT_INVALID: &str = "采购预算金额无效";
    pub(crate) const PROCUREMENT_AMOUNT_OUT_OF_RANGE: &str = "采购预算分配金额超出范围";
    pub(crate) const PROCUREMENT_AMOUNT_SCOPE_OUT_OF_RANGE: &str = "采购预算金额超出范围";
    pub(crate) const PROCUREMENT_FEE_MISSING: &str = "采购费用缺少可核验的正金额分配说明";
    pub(crate) const PROCUREMENT_INVALID: &str = "采购预算尾差无效";
    pub(crate) const PROCUREMENT_MISSING: &str = "采购预算缺少执行组";
    pub(crate) const PROCUREMENT_QUANTITY_INVALID: &str = "采购批准数量或金额无效";
    pub(crate) const PROCUREMENT_SOURCE_DUPLICATE: &str = "采购预算来源或执行组身份不完整、重复";
    pub(crate) const PRODUCT_MISSING: &str = "商品预算分配缺少执行组";
    pub(crate) const SUPPLIER_FULFILLMENT_INVALID: &str =
        "本次供应商平台履约涉及尚未支持的采购收费，请明确费用归属后处理";
    pub(crate) const SUPPLIER_LINE_INVALID: &str = "供应商平台预算明细不属于冻结采购或数量无效";
    pub(crate) const SUPPLIER_PROCUREMENT_DISALLOWED: &str =
        "供应商平台下单分组未完整覆盖批准采购数量，不能分配费用";
}

pub(crate) mod handover_receipt {
    use crate::Error;

    pub(crate) fn command_receipt_invalid() -> Error {
        Error::Internal("供给交接命令回执无效".into())
    }

    pub(crate) fn submission_mismatch() -> Error {
        Error::ConflictError("本次供给交接与之前提交的内容不一致，请先查询原交接结果".into())
    }
}

pub(crate) mod inquiry;

pub(crate) mod order_tracking;

pub(crate) mod portal;

pub(crate) mod ports;

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn authorization_failed() -> Error {
        Error::Internal("供应链授权未接线".into())
    }

    pub(crate) const CONFIRMATION_NORMALIZE_REQUIRED_TEXT: &str = "证据引用不能为空";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "本次操作标识无效，请刷新页面后重新操作";
    pub(crate) fn object_not_found_or_inaccessible() -> Error {
        Error::NotFound("对象不存在或无权访问".into())
    }

    pub(crate) const ORGANIZATION_REQUIRED: &str = "目标业务组织不能为空";
    pub(crate) const ORGANIZATION_TOO_LONG: &str = "目标业务组织过长";
    pub(crate) fn permission_forbidden() -> Error {
        Error::Forbidden("没有该操作权限".into())
    }

    pub(crate) const SHARED_NORMALIZE_REQUIRED_TEXT: &str = "证据引用过长";
    pub(crate) const SUBMISSION_MISSING: &str = "本次操作缺少提交标识，请刷新页面后重新操作";
    pub(crate) fn template_not_found() -> Error {
        Error::NotFound("配送模板不存在".into())
    }

    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }
}

pub(crate) mod source_purchase {
    use crate::Error;

    pub(crate) fn procurement_quantity_blocked() -> Error {
        Error::BusinessLogicError("采购数量不满足供应商起购、限购或整倍数要求".into())
    }

    pub(crate) fn product_fulfillment_blocked() -> Error {
        Error::BusinessLogicError("该商品需要尚未支持的附加履约或价格资格，请人工处理".into())
    }

    pub(crate) fn source_purchase_supplier_quantity_invalid() -> Error {
        Error::ValidationError("供应商起购、限购数量或购买倍数无效".into())
    }

    pub(crate) fn supplier_fulfillment_invalid() -> Error {
        Error::ValidationError("供应商附加履约限制无效".into())
    }

    pub(crate) fn supplier_quantity_invalid() -> Error {
        Error::ValidationError("供应商报价数量、税率或适用地址证据无效".into())
    }
}

pub(crate) mod supplier_api;

pub(crate) mod supplier_catalog;

pub(crate) mod supplier_catalog_run {
    use crate::Error;

    pub(crate) fn catalog_settlement_incomplete() -> Error {
        Error::ConflictError("目录扫描尚未完成，不能结算成功".into())
    }
}

pub(crate) mod supplier_fulfillment;

pub(crate) mod supplier_fulfillment_scope {
    use crate::Error;

    pub(crate) fn req_target_user_id_trim_invalid() -> Error {
        Error::ValidationError("目标跟进人不能为空".into())
    }
}

pub(crate) mod supplier_offering;

pub(crate) mod supplier_settlement;
