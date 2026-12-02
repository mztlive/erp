//! 按业务能力管理的错误文案。

pub(crate) mod command_receipt {
    use crate::Error;

    pub(crate) fn command_invalid() -> Error {
        Error::Internal("业务命令收据格式无效".into())
    }

    pub(crate) fn submission_conflict() -> Error {
        Error::ConflictError("同一操作号已用于不同提交，请重新发起操作".into())
    }
}

pub(crate) mod cost {
    use crate::Error;

    pub(crate) const ADD_AMOUNT_DISALLOWED: &str = "成本分配金额不能为负";
    pub(crate) const AMOUNT_DISALLOWED: &str = "分配含税金额不得小于分配不含税金额";
    pub(crate) const AMOUNT_MUST_BE_POSITIVE: &str = "金额必须大于 0";
    pub(crate) const AMOUNT_OVERFLOW: &str = "成本分配金额合计溢出";
    pub(crate) const AMOUNT_REQUIRED: &str = "成本分配合计必须等于成本事实金额";
    pub(crate) const AMOUNT_SCOPE_OUT_OF_RANGE: &str = "盈亏金额超出范围";
    pub(crate) const CATEGORY_INVALID: &str = "返点只能由财务登记";
    pub(crate) const COST_ENTRY_DETAIL_WITH_EXECUTOR_NOT_FOUND: &str = "成本事实不存在";
    pub(crate) const COVERAGE_GAPS_SCOPE_OUT_OF_RANGE: &str = "确认成本超出范围";
    pub(crate) const DATE_DISALLOWED: &str = "发生日期不能晚于今天";
    pub(crate) const FEE_DISALLOWED: &str = "费用说明不能超过 200 字";
    pub(crate) const FEE_REQUIRED: &str = "费用说明不能为空";
    pub(crate) const FEE_RESTRICTED: &str = "只能冲减财务登记的附加费用";
    pub(crate) const FEE_SALES_ORDER_MISSING: &str = "附加费用缺少归属销售单";
    pub(crate) fn fulfillment_procurement_disallowed() -> Error {
        Error::BusinessLogicError("履约采购成本不含税金额不得超过含税金额".into())
    }

    pub(crate) fn fulfillment_procurement_out_of_range() -> Error {
        Error::BusinessLogicError("履约采购成本税额超出范围".into())
    }

    pub(crate) fn fulfillment_quantity_disallowed() -> Error {
        Error::BusinessLogicError("履约数量不得超出冻结采购销售分配数量".into())
    }

    pub(crate) const GENERATE_RECORD_INVALID: &str = "无需生成成本记录时不会记录零成本金额";
    pub(crate) const LINES_INVALID: &str = "至少提供一条成本分配";
    pub(crate) fn model_collection_matches_invalid() -> Error {
        Error::ValidationError("成本候选授权模型不匹配".into())
    }

    pub(crate) fn proportional_allocation_amounts_shipment_overflow() -> Error {
        Error::BusinessLogicError("发货实际含税成本计算溢出".into())
    }

    pub(crate) const READ_HANDLE_UNREADABLE: &str = "当前无法读取一致的成本处理结果，请刷新后重试";
    pub(crate) const SALES_ORDER_REQUIRED: &str = "成本分配必须落到销售单";
    pub(crate) const SCOPE_BLOCKED: &str = "商城消费成本范围已停用";
    pub(crate) const SCOPE_OUT_OF_RANGE: &str = "实际成本超出范围";
    pub(crate) fn settlement_order_disallowed() -> Error {
        Error::BusinessLogicError(
            "结算单上我方接受的差额暂不能计入成本，请先核对原成本、税率及该笔成本的分摊记录".into(),
        )
    }

    pub(crate) fn shipment_overflow() -> Error {
        Error::BusinessLogicError("发货实际不含税成本计算溢出".into())
    }

    pub(crate) const SOURCE_LINE_REQUIRED: &str = "来源明细行不能为空";
    pub(crate) const SOURCE_LINE_TOO_LONG: &str = "来源明细行编号过长";
    pub(crate) const SOURCE_REVISION_TOO_LONG: &str = "来源版本过长";
    pub(crate) const TAX_RATE_DISALLOWED: &str = "进项税率不得为负";
    pub(crate) const TAX_RATE_REQUIRED: &str = "税率必须在 0 到 1 之间";
    pub(crate) const UPDATE_INVALID: &str = "正式事实过账后不可更新，请追加差额成本事实";
    pub(crate) const VALIDATE_AMOUNTS_AMOUNT_DISALLOWED: &str = "成本金额不得为负";
    pub(crate) const VALIDATE_BASIS_INVALID: &str = "商城消费成本必填取值基础";
}

pub(crate) mod cost_scope {
    use crate::Error;

    pub(crate) fn amount_limit_out_of_range() -> Error {
        Error::ValidationError("成本份额合计超出金额上限".into())
    }
}

pub(crate) mod funds_evidence {
    use crate::Error;

    pub(crate) fn limit_limit_exceeded() -> Error {
        Error::BusinessLogicError("订单资金线索超过上限，请按时间范围核查".into())
    }

    pub(crate) fn page_evidence_limit_limit_exceeded() -> Error {
        Error::ValidationError("资金证据页超过上限".into())
    }

    pub(crate) fn read_limit_invalid() -> Error {
        Error::ValidationError("资金证据读取上限须为1至1000".into())
    }
}

pub(crate) mod funds_matching {
    use crate::Error;

    pub(crate) fn payment_conflict() -> Error {
        Error::ConflictError("充值银行流水对应多个付款，请核对原始证据".into())
    }
}

pub(crate) mod funds_summary {
    use crate::Error;

    pub(crate) fn payable_source_missing() -> Error {
        Error::Internal("应付子账来源引用缺失".into())
    }

    pub(crate) fn receivable_source_missing() -> Error {
        Error::Internal("应收子账来源引用缺失".into())
    }

    pub(crate) fn required_ids_write_off_missing() -> Error {
        Error::Internal("核销分配必要引用缺失".into())
    }

    pub(crate) fn write_off_missing() -> Error {
        Error::Internal("核销分录子账引用缺失".into())
    }
}

pub(crate) mod payable;

pub(crate) mod ports {
    use crate::Error;

    pub(crate) fn organization_failed() -> Error {
        Error::Internal("资金组织事实端口未接线".into())
    }
}

pub(crate) mod receivable;

pub(crate) mod shared {
    use crate::Error;

    pub(crate) const AMOUNT_MUST_BE_POSITIVE: &str = "冲减金额必须为正数";
    pub(crate) const AMOUNT_TAX_AMOUNT_REQUIRED: &str = "含税金额必须等于不含税金额加税额";
    pub(crate) const CREATE_REQUIRED: &str = "创建人不能为空";
    pub(crate) const CREATE_TOO_LONG: &str = "创建人标识过长";
    pub(crate) const DATA_DECREASE_ENTRY_ID_INCREASE_ENTRY_ID_INVALID: &str = "减少分录不能冲减自身";
    pub(crate) const INVOICE_AMOUNT_REQUIRED: &str = "发票分配不含税合计必须等于发票不含税金额";
    pub(crate) const INVOICE_AMOUNT_REQUIRED_MUST_EQUAL: &str = "发票分配合计必须等于发票金额";
    pub(crate) const INVOICE_INVALID: &str = "至少提供一条发票分配";
    pub(crate) const INVOICE_RECORD_MISMATCH: &str = "发票分配记录与分配明细行数不一致，请刷新后重试";
    pub(crate) const INVOICE_TAX_AMOUNT_REQUIRED: &str = "发票分配税额合计必须等于发票税额";
    pub(crate) const LIMIT_EXCEEDED: &str = "分配行数超过序号上限";
    pub(crate) const NORMALIZE_SOURCE_REQUIRED: &str = "来源单据不能为空";
    pub(crate) fn organization_required() -> Error {
        Error::ValidationError("包含下级时必须提供组织筛选".into())
    }

    pub(crate) const PLAN_REVERSE_AMOUNT_MUST_BE_POSITIVE: &str = "反向金额必须为正数";
    pub(crate) fn refund_write_off_exceeded() -> Error {
        Error::BusinessLogicError("退款冲减超过已核销金额".into())
    }

    pub(crate) const SHARED_AMOUNT_MUST_BE_POSITIVE: &str = "分配金额必须为正数";
    pub(crate) const SHARED_START_REQUIRED: &str = "抵销序号必须从 1 开始";
    pub(crate) const SOURCE_NUMBER_TOO_LONG: &str = "来源单据编号过长";
    pub(crate) const SOURCE_REQUIRED: &str = "来源事实类型不能为空";
    pub(crate) const SOURCE_REVISION_REQUIRED: &str = "来源版本不能为空";
    pub(crate) const SOURCE_REVISION_TOO_LONG: &str = "来源版本编号过长";
    pub(crate) const SOURCE_START_REQUIRED: &str = "来源内序号必须从 1 开始";
    pub(crate) const SOURCE_TOO_LONG: &str = "来源事实类型过长";
    pub(crate) const START_REQUIRED: &str = "分配序号必须从 1 开始";
    pub(crate) const TOTAL_AMOUNT_DISALLOWED: &str = "子账汇总金额不得为负";
    pub(crate) const UPDATE_DELETE_INVALID: &str = "正式事实过账后不可更新或删除";
    pub(crate) const UPDATE_INVALID: &str = "正式事实过账后不可更新，纠错请追加反向分录";
    pub(crate) fn write_off_amount_exceeded() -> Error {
        Error::BusinessLogicError("冲正冲减超过已核销金额".into())
    }

    pub(crate) const WRITE_OFF_AMOUNT_MUST_BE_POSITIVE: &str = "核销金额必须为正数";
    pub(crate) fn write_off_blocked() -> Error {
        Error::BusinessLogicError("子账剩余开放余额不足，核销被拒绝".into())
    }

    pub(crate) const WRITE_OFF_EXCEEDED: &str = "核销计划行数超过待过账行数";
    pub(crate) const WRITE_OFF_MISMATCH: &str = "核销行与待过账顺序不一致";

    pub(crate) const INVOICE_ALLOCATION_OVERFLOW: &str = "发票分配金额合计溢出";
}

pub(crate) mod supplier_deposit;

pub(crate) mod supplier_deposit_automatic {
    use crate::Error;

    pub(crate) fn procurement_limit_limit_exceeded() -> Error {
        Error::BusinessLogicError("本采购已批准余额申请超过上限，请指定出纳核查".into())
    }
}

pub(crate) mod supplier_deposit_query {
    pub(crate) const ACCOUNT_BLOCKED: &str = "账户自动授权过多，请先核查授权配置";
    pub(crate) const ACCOUNT_LIMIT_LIMIT_EXCEEDED: &str = "可选预存款账户超过上限，请先核查账号配置";
    pub(crate) const ACCOUNT_PAGINATION_INVALID: &str = "账户分页上限为一百条";
    pub(crate) const BATCH_QUANTITY_BLOCKED: &str = "待分配充值批次数量过多，请先整理资金来源";
    pub(crate) const COMMAND_INVALID: &str = "余额执行命令前缀无效";
    pub(crate) const LEDGER_BALANCE_AT_BLOCKED: &str = "资金流水余额重建溢出";
    pub(crate) const LIMIT_LIMIT_EXCEEDED: &str = "原余额执行组超过上限，请核查原命令";
    pub(crate) const PAGINATION_SCOPE_INVALID: &str = "分页范围过大";
    pub(crate) const QUERY_MISMATCH: &str = "预存款查询授权模型不匹配";
}

pub(crate) mod supplier_deposit_resolution {
    use crate::Error;

    pub(crate) fn account_handle_blocked() -> Error {
        Error::BusinessLogicError(
            "账户在平衡核对后仍有新的资金风险或处理记录，请先完成最新核对后再操作".into(),
        )
    }

    pub(crate) fn account_handle_limit_exceeded() -> Error {
        Error::BusinessLogicError("账户待处理占用超过上限，请先分批核实原执行".into())
    }

    pub(crate) fn account_source_conflict() -> Error {
        Error::BusinessLogicError("账户仍有未应用资金、来源冲突或未完成核销，请先处理原记录".into())
    }

    pub(crate) fn limit_limit_exceeded() -> Error {
        Error::BusinessLogicError("待人工核验资金超过上限，请先分批处理原资金".into())
    }

    pub(crate) fn query_scope_invalid() -> Error {
        Error::BusinessLogicError("资金查询覆盖范围无效或过大".into())
    }

    pub(crate) fn record_limit_limit_exceeded() -> Error {
        Error::BusinessLogicError("未结案对账记录超过上限，请先分批核实原差异".into())
    }

    pub(crate) fn scope_blocked() -> Error {
        Error::BusinessLogicError("资金证据尚未连续覆盖所选核对范围，请先补查原资金明细".into())
    }

    pub(crate) fn scope_query_incomplete() -> Error {
        Error::BusinessLogicError("所选范围仍有未完成资金查询，不能解除风险限制".into())
    }
}

pub(crate) mod supplier_deposit_settlement {
    use crate::Error;

    pub(crate) fn automatic_settlement_entries_write_off_limit_limit_exceeded() -> Error {
        Error::BusinessLogicError("自动核销增加分录超过上限，请核对原采购应付".into())
    }

    pub(crate) fn automatic_settlement_offsets_write_off_limit_limit_exceeded() -> Error {
        Error::BusinessLogicError("自动核销历史抵销超过上限，请核对原采购应付".into())
    }

    pub(crate) fn write_off_limit_limit_exceeded() -> Error {
        Error::BusinessLogicError("自动核销历史分配超过上限，请核对原采购应付".into())
    }
}
