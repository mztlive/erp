//! 带参数的错误文案。

macro_rules! reverse_flow {
    (approval_status_changed, $($args:tt)*) => {
        ::std::format!("{}的审批状态已变化，未能提交审批，请刷新后核对", $($args)*)
    };
    (number_handle_not_found, $($args:tt)*) => {
        ::std::format!("未找到编号为「{return_no}」的销售售后处理单", $($args)*)
    };
    (procurement_return_blocked, $($args:tt)*) => {
        ::std::format!("采购第 {} 行申请退货 {}，当前最多可退 {}", $($args)*)
    };
    (purchase_return_quantity_exceeded, $($args:tt)*) => {
        ::std::format!("采购退货数量（{total_req}）超过当前可退仓库合格入库余量（{}）", $($args)*)
    };
    (refund_disallowed, $($args:tt)*) => {
        ::std::format!("{}不能办理此项退款或冲正终审操作，请核对当前单据", $($args)*)
    };
    (refund_submission_already_submitted, $($args:tt)*) => {
        ::std::format!("退款或冲正已提交但结果读取失败: {error}", $($args)*)
    };
    (return_refund_invalid, $($args:tt)*) => {
        ::std::format!("{}不适用此退货或退款审批操作，请从对应审批待办办理", $($args)*)
    };
}

pub(crate) use reverse_flow;
