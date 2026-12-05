//! 数据库唯一性冲突的固定公开提示。

pub fn party(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_company_names" => Some("公司全称、简称或导入别名已被其他公司使用"),
        "uk_parties_party_no" => Some("主体编号已存在"),
        "uk_parties_credit_code" => Some("统一社会信用代码已存在"),
        "uk_party_bank_accounts_bank_account_no" => Some("银行账户编号已存在"),
        "uk_party_bank_accounts_party_hmac" => Some("该主体下银行账号已存在"),
        _ => None,
    }
}

pub fn supplier(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_supplier_accounts_party" => Some("该主体已绑定供应商角色"),
        "uk_supplier_accounts_supplier_no" => Some("供应商编号已存在"),
        _ => None,
    }
}

pub fn supply(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_supplier_offerings_supplier_sku" => Some("该供应商 SKU 已登记供给"),
        "uk_supplier_delivery_templates_supplier_name" => Some("该供应商已有同名配送模板"),
        "uk_supplier_delivery_templates_default" => Some("该供应商的默认配送模板已变化，请刷新后重试"),
        _ => None,
    }
}

pub fn contract(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_contracts_contract_no" => Some("合同编号已存在"),
        _ => None,
    }
}

pub fn procurement(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_purchase_orders_creation_basis" => Some("该采购来源已生成采购单"),
        "uk_procurement_responsibility_active_selector" => {
            Some("同一匹配条件只能启用一个负责人池，请编辑现有规则添加人员")
        },
        _ => None,
    }
}

pub fn customer(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_customer_accounts_party" => Some("该主体已绑定客户角色"),
        "uk_customer_accounts_customer_no" => Some("客户编号已存在"),
        _ => None,
    }
}

pub fn workflow(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_finance_responsibility_active_selector" => {
            Some("同一匹配条件只能启用一个负责人池，请编辑现有规则添加人员")
        },
        "uk_work_items_open_fulfillment_object" => Some("该履约对象已存在待办任务，请刷新后重试"),
        "uk_work_items_open_customer_acceptance_object" => {
            Some("该销售单已存在待办客户验收任务，请刷新后重试")
        },
        _ => None,
    }
}

pub fn catalog(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_sku_barcode_claims_barcode" => Some("该条码刚被其他建档操作占用，请刷新并重新核对匹配 SKU"),
        "uk_sku_barcode_claims_id" => Some("该条码刚被其他建档操作占用，请刷新并重新核对匹配 SKU"),
        _ => None,
    }
}

pub fn fulfillment(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_purchase_receipts_receipt_no" => Some("采购入库单号重复，请勿重复提交"),
        "uk_deliveries_delivery_no" => Some("发货单号重复，请勿重复提交"),
        "uk_delivery_lines_header_line" => Some("发货行序号重复，请勿重复提交"),
        "uk_electronic_deliveries_fulfillment_no" => Some("电子交付单号重复，请勿重复提交"),
        "uk_service_fulfillments_fulfillment_no" => Some("服务履约单号重复，请勿重复提交"),
        "uk_customer_acceptances_acceptance_no" => Some("客户验收单号重复，请勿重复提交"),
        _ => None,
    }
}

pub fn import(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_legacy_import_batches_batch_no" => Some("导入批次号重复，请勿重复提交"),
        "uk_legacy_import_confirmations_scope_trial" => Some("该批次范围的确认已存在，请勿重复提交"),
        "uk_legacy_import_confirmations_work_item" => Some("该确认任务已关联确认，请勿重复提交"),
        _ => None,
    }
}

pub fn integration(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_inbox_messages_identity" => Some("入站消息已存在，请勿重复提交"),
        "uk_integration_error_tasks_message_class" => Some("该消息的错误任务已存在，请勿重复提交"),
        "uk_reconciliation_differences_object" => Some("该对象的对账差异已存在，请勿重复提交"),
        _ => None,
    }
}

pub fn inventory(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_stock_movements_source" => Some("库存流水来源重复，请勿重复提交"),
        "uk_stock_balances_dimension" => Some("该仓库与 SKU 的库存余额已存在"),
        "uk_stock_reservations_purchase_establish" => Some("库存预占来源重复，请勿重复提交"),
        "uk_stock_reservations_existing_stock_establish" => Some("库存预占来源重复，请勿重复提交"),
        "uk_stock_adjustments_adjustment_no" => Some("库存调整单号重复，请勿重复提交"),
        _ => None,
    }
}

pub fn warehouse(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_warehouses_warehouse_code" => Some("仓库代码重复，请勿重复提交"),
        "uk_warehouse_revisions_revision" => Some("仓库修订序号重复，请勿重复提交"),
        "uk_warehouse_revisions_effective_from" => Some("仓库生效开始日重复，请勿重复提交"),
        "uk_warehouse_sku_policies_start" => Some("仓库SKU预警策略已存在，请勿重复提交"),
        _ => None,
    }
}

pub fn support(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_file_assets_storage_key" => Some("同一文件已登记，请勿重复提交"),
        "uk_external_identity_maps_id" => Some("外部身份映射已存在，请勿重复提交"),
        "uk_external_identity_maps_identity" => Some("外部身份映射已存在，请勿重复提交"),
        "uk_external_identity_targets_id" => Some("外部身份映射已存在，请勿重复提交"),
        "uk_external_identity_targets_link" => Some("外部身份映射已存在，请勿重复提交"),
        "uk_background_jobs_no" => Some("任务编号已存在，请勿重复提交"),
        "uk_background_jobs_request_id" => Some("相同请求已提交，请勿重复提交"),
        _ => None,
    }
}

/// 按完整的索引名称查找已登记的冲突提示。
pub fn message(name: &str) -> Option<&'static str> {
    party(name)
        .or_else(|| supplier(name))
        .or_else(|| supply(name))
        .or_else(|| contract(name))
        .or_else(|| procurement(name))
        .or_else(|| customer(name))
        .or_else(|| workflow(name))
        .or_else(|| catalog(name))
        .or_else(|| fulfillment(name))
        .or_else(|| import(name))
        .or_else(|| integration(name))
        .or_else(|| inventory(name))
        .or_else(|| warehouse(name))
        .or_else(|| support(name))
}

/// 对未命名或未知索引返回通用提示。
pub fn conflict_message(index_name: Option<&str>) -> &'static str {
    index_name.and_then(message).unwrap_or("数据已存在，请勿重复提交")
}
