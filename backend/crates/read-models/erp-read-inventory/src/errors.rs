use crate::Error;

pub(crate) fn stock_adjustment_approval_binding_missing() -> Error {
    Error::ConflictError("这张库存调整单没有可用的审批流程，请联系管理员核对流程设置后再提交".into())
}

pub(crate) fn stock_adjustment_approval_definition_missing() -> Error {
    Error::ConflictError("找不到库存调整单所用的审批流程，请联系管理员核对流程设置".into())
}

pub(crate) fn stock_adjustment_approval_snapshot_mismatch() -> Error {
    Error::ConflictError("本次库存调整的审批记录与提交资料不一致，请联系管理员核对".into())
}

pub(crate) fn stock_adjustment_resubmit_blocked() -> Error {
    Error::ConflictError("这张库存调整单无法再次提交审批，请联系管理员核对历史提交记录".into())
}

pub(crate) fn stock_adjustment_signature_approval_missing() -> Error {
    Error::ConflictError("找不到本次库存调整签署对应的审批记录，请联系管理员核对，勿重复签署".into())
}

pub(crate) fn stock_adjustment_signature_result_mismatch() -> Error {
    Error::ConflictError("库存调整签署结果与本次审批记录不一致，请先核对审批进度，勿重复签署".into())
}

pub(crate) fn stock_adjustment_submission_snapshot_missing() -> Error {
    Error::ConflictError("本次库存调整审批缺少提交时的单据资料，请联系管理员核对".into())
}

pub(crate) fn stock_adjustment_task_progress_mismatch() -> Error {
    Error::ConflictError("库存调整单的审批进度与当前待办不一致，请从待办列表重新打开".into())
}

pub(crate) fn inventory_not_found() -> erp_inventory::Error {
    erp_inventory::Error::NotFound("库存余额不存在".into())
}

pub(crate) fn inventory_read_permission_forbidden() -> erp_inventory::Error {
    erp_inventory::Error::Forbidden("当前账号无库存读取权限".into())
}

pub(crate) fn inventory_read_forbidden() -> erp_inventory::Error {
    erp_inventory::Error::Forbidden("当前账号无库存流水读取权限".into())
}

pub(crate) fn stock_reservation_list_inventory_read_forbidden() -> erp_inventory::Error {
    erp_inventory::Error::Forbidden("当前账号无库存预占读取权限".into())
}

pub(crate) fn search_stock_adjustments_inventory_read_forbidden() -> erp_inventory::Error {
    erp_inventory::Error::Forbidden("当前账号无库存调整读取权限".into())
}

#[cfg(test)]
pub(crate) fn inventory_staff_failed() -> erp_inventory::Error {
    erp_inventory::Error::Internal("库存调整人员事实端口未接线".into())
}

pub(crate) fn matching_sku_ids_product_failed() -> erp_inventory::Error {
    erp_inventory::Error::Internal("商品搜索端口未接线".into())
}

#[cfg(test)]
pub(crate) fn product_failed() -> erp_inventory::Error {
    erp_inventory::Error::Internal("商品事实端口未接线".into())
}

#[cfg(test)]
pub(crate) fn fulfillment_failed() -> erp_inventory::Error {
    erp_inventory::Error::Internal("履约入库事实端口未接线".into())
}

#[cfg(test)]
pub(crate) fn warehouse_failed() -> erp_inventory::Error {
    erp_inventory::Error::Internal("仓库事实端口未接线".into())
}

pub(crate) fn adjustment_people_limit_exceeded() -> erp_inventory::Error {
    erp_inventory::Error::ValidationError(format!(
        "库存范围超过 {} 个对象，请缩小人员筛选",
        crate::inventory_center::people_facts::AdjustmentPeopleFact::MAX_CANDIDATES,
    ))
}
