pub fn incomplete_resource_grant_history() -> erp_identity::Error {
    erp_identity::Error::ConflictError(
        "原审批、待办或人员分派记录缺失或不一致，无法补齐查看权限，请核对该笔记录".into(),
    )
}

pub fn grant_target_order_missing() -> erp_identity::Error {
    erp_identity::Error::ConflictError("找不到要授权查看的销售单或采购单，请核对所选单据".into())
}

pub const GRANT_HISTORY_BACKFILL_INELIGIBLE: &str =
    "原审批或人员分派资料不符合补齐查看权限的要求，请核对该笔记录";
