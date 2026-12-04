//! 按业务能力管理的错误文案。

pub(crate) mod authorization {
    pub(crate) const INVENTORY_RESOURCE_INVALID: &str = "未知库存事实资源";
}

pub(crate) mod cancellation {
    use crate::Error;

    pub(crate) fn inventory_withdraw_failed() -> Error {
        Error::ConflictError("库存调整撤回记录异常，请刷新后重试".into())
    }
}

pub(crate) mod fulfillment {
    use crate::Error;

    pub(crate) fn inventory_not_found() -> Error {
        Error::BusinessLogicError("库存预占不存在".into())
    }

    pub(crate) fn inventory_shipment_not_found() -> Error {
        Error::BusinessLogicError("库存余额不存在，无法发货".into())
    }

    pub(crate) fn inventory_unavailable() -> Error {
        Error::BusinessLogicError("可用库存不足，无法建立销售预占".into())
    }

    pub(crate) fn post_with_store_blocked() -> Error {
        Error::BusinessLogicError("仓发必须消耗有效预占".into())
    }

    pub(crate) fn quantity_status_unavailable() -> Error {
        Error::BusinessLogicError("预占数量不足或状态不符，无法消耗".into())
    }

    pub(crate) fn shipment_unavailable() -> Error {
        Error::BusinessLogicError("预占余额不足，无法发货".into())
    }
}

pub(crate) mod inventory {
    use crate::Error;

    pub(crate) fn apply_posted_adjustment_inventory_line_unavailable() -> Error {
        Error::ValidationError("库存调整单没有明细，无法过账".into())
    }

    pub(crate) const APPROVAL_INVENTORY_REQUIRED: &str = "审批中的库存调整单必须按提交版本驳回";
    pub(crate) const APPROVAL_SUBMISSION_REVISION_CHANGED: &str = "审批提交版本已变化，请刷新后重试";
    pub(crate) const APPROVAL_SUBMISSION_REVISION_OVERFLOW: &str = "审批提交版本溢出";
    pub(crate) fn authorized_projection_search_inventory_query_mismatch() -> Error {
        Error::ValidationError("库存授权模型与查询集合不匹配".into())
    }

    pub(crate) const CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的库存调整单可以撤回审批";
    pub(crate) const CREATE_REQUIRED: &str = "创建人不能为空";
    pub(crate) const CREATE_TOO_LONG: &str = "创建人标识过长";
    pub(crate) const DATA_REVERSAL_OF_MOVEMENT_ID_AS_REF_INVALID: &str = "冲正流水不能引用自身";
    pub(crate) const ENSURE_APPROVAL_POSTABLE_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的库存调整单可以由最终通过动作过账";
    pub(crate) const ENSURE_EDITABLE_INVENTORY_INVALID: &str =
        "待复核、待财务确认、已过账或已冲正的库存调整单不可编辑";
    pub(crate) const FINANCE_REVIEWED_BY_UPDATE_NORMALIZE_REQUIRED_TEXT: &str = "成本影响确认人不能为空";
    pub(crate) const HANDLER_DISALLOWED: &str = "仓储经办人与仓储复核人不得相同";
    pub(crate) const HANDLER_REQUIRED: &str = "仓储经办人不能为空";
    pub(crate) const HANDLER_TOO_LONG: &str = "仓储经办人过长";
    pub(crate) fn inventory_changed() -> Error {
        Error::ConflictError("库存余额已变化，请刷新后重试".into())
    }

    pub(crate) const INVENTORY_INVALID: &str = "库存未提供该事实维度";
    pub(crate) fn inventory_line_disallowed() -> Error {
        Error::BusinessLogicError("库存预占不属于本销售明细，不能消耗".into())
    }

    pub(crate) const INVENTORY_LINE_UNAVAILABLE: &str = "库存调整单没有明细，无法启动审批";
    pub(crate) fn inventory_mismatch() -> Error {
        Error::ValidationError("库存余额与调整单维度不一致".into())
    }

    pub(crate) const INVENTORY_NORMALIZE_REQUIRED_TEXT: &str = "成本影响确认人过长";
    pub(crate) fn inventory_not_found() -> Error {
        Error::NotFound("库存余额不存在".into())
    }

    pub(crate) const INVENTORY_PROCUREMENT_DISALLOWED: &str = "现有库存预占不得关联采购销售分配或入库行";
    pub(crate) const INVENTORY_QUANTITY_DISALLOWED: &str = "不合格隔离库存数量不得为负";
    pub(crate) const INVENTORY_QUANTITY_OVERFLOW: &str = "库存调整数量合计溢出";
    pub(crate) const INVENTORY_QUERY_MISMATCH: &str = "库存授权模型与查询集合不匹配";
    pub(crate) const INVENTORY_QUERY_REQUIRED: &str = "库存查询必须使用列表动作";
    pub(crate) fn inventory_read_forbidden() -> Error {
        Error::Forbidden("当前账号无库存流水读取权限".into())
    }

    pub(crate) fn inventory_read_permission_forbidden() -> Error {
        Error::Forbidden("当前账号无库存读取权限".into())
    }

    pub(crate) fn inventory_record_mismatch() -> Error {
        Error::BusinessLogicError("库存余额预占与预占记录不一致，无法过账库存调整".into())
    }

    pub(crate) const INVENTORY_REQUIRED: &str = "现有库存分配身份不能为空";
    pub(crate) fn inventory_result_failed() -> Error {
        Error::Internal("库存结果数量超限".into())
    }

    pub(crate) fn inventory_revision_duplicate() -> Error {
        Error::ValidationError("库存余额版本行不得重复".into())
    }

    pub(crate) const INVENTORY_SELECTION_INVALID: &str = "请为库存调整单选择仓库后再提交审批";
    pub(crate) fn inventory_shipment_unavailable() -> Error {
        Error::BusinessLogicError("库存预占不属于本发货仓，无法发货".into())
    }

    pub(crate) const INVENTORY_SOURCE_INVALID: &str = "未登记库存来源关系";
    pub(crate) const INVENTORY_SOURCE_REQUIRED: &str = "库存来源必须绑定真实仓库资源";
    pub(crate) const SOURCE_DOCUMENT_ID_REQUIRED: &str = "来源单据标识不能为空";
    pub(crate) const INVENTORY_SOURCE_TOO_LONG: &str = "来源单据过长";
    pub(crate) const INVENTORY_SUBMISSION_INVALID: &str = "库存调整单已经提交或启动过审批";
    pub(crate) const INVENTORY_TOO_LONG: &str = "现有库存分配身份过长";
    pub(crate) fn inventory_unavailable() -> Error {
        Error::BusinessLogicError("可用库存不足，无法过账库存调整".into())
    }

    pub(crate) const LINE_DUPLICATE: &str = "调整明细行不得重复";
    pub(crate) const LINE_INVALID: &str = "明细行不属于该调整单";
    pub(crate) fn line_not_found() -> Error {
        Error::NotFound("调整明细不存在".into())
    }

    pub(crate) const LINE_OVERFLOW: &str = "调整明细行数溢出";
    pub(crate) const LINE_TOO_LONG: &str = "调整明细行标识过长";
    pub(crate) const NORMALIZE_RESERVATION_SOURCE_INVENTORY_REQUIRED: &str = "现有库存预占必须关联分配动作";
    pub(crate) const ORDER_NO_REQUIRED: &str = "调整单号不能为空";
    pub(crate) const ORDER_NO_TOO_LONG: &str = "调整单号过长";
    pub(crate) const PROCUREMENT_INVENTORY_DISALLOWED: &str = "采购入库预占不得携带现有库存分配身份";
    pub(crate) const PROCUREMENT_REQUIRED: &str = "采购入库预占必须关联采购销售分配和入库行";
    pub(crate) const QUANTITY_REQUIRED: &str = "可用数量必须等于账面现存减去有效预占";
    pub(crate) const QUANTITY_UPDATE_OUT_OF_RANGE: &str = "可用数量小数位超出数量精度，无法更新余额";
    pub(crate) fn read_inventory_unreadable() -> Error {
        Error::ValidationError("当前无法读取一致的库存调整详情，请刷新后重试".into())
    }

    pub(crate) fn readable_stock_adjustment_inventory_not_found() -> Error {
        Error::NotFound("库存调整单不存在".into())
    }

    pub(crate) const REASON_TOO_LONG: &str = "原因说明过长";
    pub(crate) const RECORD_REQUIRED: &str = "记录人不能为空";
    pub(crate) const RECORD_TIME_DISALLOWED: &str = "记录时间不得早于业务发生时间";
    pub(crate) const RECORD_TOO_LONG: &str = "记录人过长";
    pub(crate) const REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的库存调整单可以驳回";
    pub(crate) const REVIEWED_BY_UPDATE_NORMALIZE_REQUIRED_TEXT: &str = "仓储复核人不能为空";
    pub(crate) fn search_stock_adjustments_inventory_read_forbidden() -> Error {
        Error::Forbidden("当前账号无库存调整读取权限".into())
    }

    pub(crate) const SELECTION_LINE_NORMALIZE_REQUIRED_TEXT: &str = "请选择调整明细行";
    pub(crate) fn shipment_missing() -> Error {
        Error::BusinessLogicError("仓发缺少发货仓".into())
    }

    pub(crate) fn shipment_unavailable() -> Error {
        Error::BusinessLogicError("为这单留的货不足，无法发货".into())
    }

    pub(crate) const SOURCE_REQUIRED: &str = "来源单据不能为空";
    pub(crate) const SOURCE_TOO_LONG: &str = "来源单据标识过长";
    pub(crate) const START_APPROVAL_REQUIRES_DRAFT: &str = "只有草稿状态的库存调整单可以提交审批";
    pub(crate) const STATUS_QUANTITY_MISMATCH: &str = "预占状态与数量不一致";
    pub(crate) fn stock_reservation_list_inventory_read_forbidden() -> Error {
        Error::Forbidden("当前账号无库存预占读取权限".into())
    }

    pub(crate) fn submission_line_missing() -> Error {
        Error::ValidationError("提交缺少调整明细对应的库存余额版本".into())
    }

    pub(crate) const SUBMISSION_LINE_REQUIRED: &str = "提交必须包含全部调整明细";
    pub(crate) const SUBMISSION_REQUIRED: &str = "提交人不能为空";
    pub(crate) fn update_inventory_unavailable() -> Error {
        Error::ValidationError("当前无法安全更新库存调整单，请刷新后重试".into())
    }

    pub(crate) const UPDATE_NORMALIZE_REQUIRED_TEXT: &str = "仓储复核人过长";
    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) fn warehouse_product_not_found() -> Error {
        Error::BusinessLogicError("对应仓库与商品的库存余额不存在，请先建立期初或办理入库".into())
    }

    pub(crate) const MOVEMENT_QUANTITY_NOT_POSITIVE: &str = "库存流水数量必须为正数";

    pub(crate) const ADJUSTMENT_QUANTITY_NOT_POSITIVE: &str = "调整数量必须为正数";

    pub(crate) const BALANCE_QUANTITIES_NEGATIVE: &str = "账面现存、有效预占与可用数量均不得为负";

    pub(crate) const RESERVATION_QUANTITIES_NEGATIVE: &str = "预占、消耗与释放数量均不得为负";

    pub(crate) const RESERVATION_MOVEMENT_NOT_POSITIVE: &str = "预占流水数量必须为正数";
}

pub(crate) mod list {
    use crate::Error;

    pub(crate) fn time_disallowed() -> Error {
        Error::ValidationError("发生时间区间下界不得晚于上界".into())
    }
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) fn fulfillment_failed() -> Error {
        Error::Internal("履约入库事实端口未接线".into())
    }

    pub(crate) fn inventory_read_action_required() -> Error {
        Error::ValidationError("库存授权查询只接受读取动作".into())
    }

    pub(crate) fn inventory_query_required() -> Error {
        Error::ValidationError("库存查询必须输出完整对象".into())
    }

    pub(crate) fn inventory_staff_failed() -> Error {
        Error::Internal("库存调整人员事实端口未接线".into())
    }

    pub(crate) fn matching_sku_ids_product_failed() -> Error {
        Error::Internal("商品搜索端口未接线".into())
    }

    pub(crate) fn object_required() -> Error {
        Error::ValidationError("操作对象标识不能为空".into())
    }

    pub(crate) fn persist_failed() -> Error {
        Error::Internal("审计端口未接线".into())
    }

    pub(crate) fn product_failed() -> Error {
        Error::Internal("商品事实端口未接线".into())
    }

    pub(crate) fn warehouse_failed() -> Error {
        Error::Internal("仓库事实端口未接线".into())
    }
}

pub(crate) mod returns {
    use crate::Error;

    pub(crate) fn post_reship_with_store_warehouse_inventory_unavailable() -> Error {
        Error::BusinessLogicError("目标仓库可用库存不足，无法补发；请先处理库存或改走其他方式".into())
    }

    pub(crate) fn quantity_disallowed() -> Error {
        Error::ValidationError("入库与不合格隔离数量均不得为负".into())
    }

    pub(crate) fn quantity_must_be_positive() -> Error {
        Error::ValidationError("入库数量必须大于 0".into())
    }

    pub(crate) fn warehouse_inventory_blocked() -> Error {
        Error::BusinessLogicError("目标仓库不合格隔离库存不足，请刷新后重试采购退货出库".into())
    }

    pub(crate) fn warehouse_inventory_not_found() -> Error {
        Error::BusinessLogicError("目标仓库库存余额不存在，无法执行采购退货出库".into())
    }

    pub(crate) fn warehouse_inventory_unavailable() -> Error {
        Error::BusinessLogicError("目标仓库可用库存不足，无法执行采购退货出库".into())
    }

    pub(crate) fn warehouse_product_unavailable() -> Error {
        Error::BusinessLogicError("目标仓库无该商品可用库存，无法补发；请先处理库存或改走其他方式".into())
    }

    pub(crate) const REPLACEMENT_QUANTITY_NOT_POSITIVE: &str = "补发数量必须大于 0";

    pub(crate) const RETURN_ISSUE_QUANTITY_NOT_POSITIVE: &str = "退货出库数量必须大于 0";
}

pub(crate) mod scope {
    use crate::Error;

    pub(crate) fn scope_revision_invalid() -> Error {
        Error::ValidationError("范围版本非法".into())
    }

    pub(crate) fn staff_disallowed() -> Error {
        Error::ValidationError("人员筛选不得使用 me".into())
    }
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn inventory_not_found() -> Error {
        Error::BusinessLogicError("库存余额行不存在".into())
    }
}

impl crate::Error {
    pub fn adjustment_people_limit_exceeded() -> Self {
        Self::ValidationError(format!(
            "库存范围超过 {} 个对象，请缩小人员筛选",
            crate::AdjustmentPeopleFact::MAX_CANDIDATES
        ))
    }
}
