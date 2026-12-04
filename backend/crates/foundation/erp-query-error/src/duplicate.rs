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

/// 按完整的索引名称查找已登记的冲突提示。
pub fn message(name: &str) -> Option<&'static str> {
    party(name)
        .or_else(|| supplier(name))
        .or_else(|| supply(name))
        .or_else(|| contract(name))
        .or_else(|| procurement(name))
        .or_else(|| customer(name))
        .or_else(|| workflow(name))
}

/// 对未命名或未知索引返回通用提示。
pub fn conflict_message(index_name: Option<&str>) -> &'static str {
    index_name.and_then(message).unwrap_or("数据已存在，请勿重复提交")
}
