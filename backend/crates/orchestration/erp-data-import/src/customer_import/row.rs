use erp_core::common::time::BusinessDate;
use erp_customer::{
    AddressType, CustomerProfileAddressInput, CustomerProfileContactInput, SaveCustomerProfileRequest,
};
use serde::{Deserialize, Serialize};

use crate::errors::messages::customer_import::ADDRESS_TYPE_INVALID;

/// 客户建档工作簿中的一行。新增可选字段缺省时维持原任务的序列化指纹。
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomerImportRow {
    /// Excel 原始行号，表头为第一行。
    pub row_number: u32,
    /// 客户法定名称。
    pub legal_name: String,
    /// 客户简称。
    pub short_name: Option<String>,
    /// 统一社会信用代码。
    pub unified_credit_code: Option<String>,
    /// 工作簿单元格无法作为有效输入读取时的说明。
    pub error: Option<String>,
    /// 联系人姓名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_name: Option<String>,
    /// 联系人手机号。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_mobile: Option<String>,
    /// 联系人职务。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_title: Option<String>,
    /// 联系人固话。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_telephone: Option<String>,
    /// 联系人邮箱。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_email: Option<String>,
    /// 地址类型原文，保留在结果文件供修正。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_type: Option<String>,
    /// 该地址的联系人。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_contact_name: Option<String>,
    /// 详细地址。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

impl CustomerImportRow {
    pub(super) fn profile_request(
        &self,
        idempotency_key: String,
        effective_from: BusinessDate,
    ) -> Result<SaveCustomerProfileRequest, &'static str> {
        Ok(SaveCustomerProfileRequest {
            idempotency_key,
            reuse_existing_party: false,
            expected_party_version: None,
            expected_customer_version: None,
            legal_name: self.legal_name.clone(),
            short_name: self.short_name.clone(),
            unified_credit_code: self.unified_credit_code.clone(),
            default_payment_term_id: None,
            status: None,
            owner_user_id: None,
            contacts: self.contact_input().map(|input| vec![input]),
            addresses: self.address_input()?.map(|input| vec![input]),
            bank_accounts: None,
            effective_from,
            change_reason: "批量导入建档".into(),
        })
    }

    fn contact_input(&self) -> Option<CustomerProfileContactInput> {
        let fields = [
            &self.contact_name,
            &self.contact_mobile,
            &self.contact_title,
            &self.contact_telephone,
            &self.contact_email,
        ];
        let [name, mobile, title, telephone, email] = fields.map(non_blank);
        if [name, mobile, title, telephone, email].iter().all(Option::is_none) {
            return None;
        }
        Some(CustomerProfileContactInput {
            existing_id: None,
            contact_name: name.unwrap_or_default().to_owned(),
            title: title.map(str::to_owned),
            mobile: mobile.map(str::to_owned),
            telephone: telephone.map(str::to_owned),
            email: email.map(str::to_owned),
            is_default: true,
        })
    }

    fn address_input(&self) -> Result<Option<CustomerProfileAddressInput>, &'static str> {
        let [kind, name, address] =
            [&self.address_type, &self.address_contact_name, &self.address].map(non_blank);
        if kind.is_none() && name.is_none() && address.is_none() {
            return Ok(None);
        }
        let address_type = match kind {
            Some("注册地址" | "registered") => AddressType::Registered,
            Some("经营地址" | "operating") => AddressType::Operating,
            None | Some("履约地址" | "收货地址" | "fulfillment") => AddressType::Fulfillment,
            Some(_) => return Err(ADDRESS_TYPE_INVALID),
        };
        Ok(Some(CustomerProfileAddressInput {
            existing_id: None,
            address_type,
            contact_name: name.map(str::to_owned),
            address: address.map(str::to_owned),
            is_default: true,
        }))
    }
}

fn non_blank(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use erp_customer::CustomerProfileOperation;
    use serde_json::{Value, json};

    use super::*;

    fn request(mut data: Value) -> Result<SaveCustomerProfileRequest, &'static str> {
        data["row_number"] = json!(9);
        data["legal_name"] = json!("上海公司");
        let row: CustomerImportRow = serde_json::from_value(data).unwrap();
        row.profile_request("customer-import:job:9".into(), BusinessDate::from_ymd(2026, 11, 23).unwrap())
    }

    #[test]
    fn legacy_row_preserves_credit_code_and_relative_defaults() {
        let request = request(json!({
            "short_name":"上海", "unified_credit_code":"001234567890123456",
            "contact_name":"  ", "address":" "
        }))
        .unwrap();
        assert_eq!(request.effective_from, BusinessDate::from_ymd(2026, 11, 23).unwrap());
        assert_eq!(request.unified_credit_code.as_deref(), Some("001234567890123456"));
        assert!(!request.reuse_existing_party);
        assert!(request.owner_user_id.is_none());
        assert!(request.status.is_none());
        assert!(request.contacts.is_none());
        assert!(request.addresses.is_none());
    }

    #[test]
    fn maps_optional_contact_and_address_into_customer_profile() {
        let request = request(json!({
            "contact_name":" 张三 ", "contact_mobile":"13800000000", "contact_title":"经理",
            "contact_telephone":"075512345678", "contact_email":"contact@example.com",
            "address_contact_name":"李四", "address":" 科技路1号 "
        }))
        .unwrap();
        assert!(request.validate_protocol().is_ok());
        assert!(request.validate_structure(CustomerProfileOperation::Create).is_ok());
        let [contact] = request.contacts.as_deref().unwrap() else { panic!("应只创建一个联系人") };
        assert_eq!(contact.contact_name, "张三");
        assert_eq!(contact.mobile.as_deref(), Some("13800000000"));
        assert_eq!(contact.title.as_deref(), Some("经理"));
        assert_eq!(contact.telephone.as_deref(), Some("075512345678"));
        assert_eq!(contact.email.as_deref(), Some("contact@example.com"));
        assert!(contact.is_default);
        let [address] = request.addresses.as_deref().unwrap() else { panic!("应只创建一个地址") };
        assert_eq!(address.address_type, AddressType::Fulfillment);
        assert_eq!(address.contact_name.as_deref(), Some("李四"));
        assert_eq!(address.address.as_deref(), Some("科技路1号"));
        assert!(address.is_default);
    }

    #[test]
    fn leaves_unfilled_groups_absent_and_rejects_partial_facts_and_unknown_address_type() {
        let contact_only = request(json!({"contact_name":"张三"})).unwrap();
        assert!(contact_only.addresses.is_none());
        assert!(contact_only.validate_structure(CustomerProfileOperation::Create).is_err());

        let address_only = request(json!({"address_type":"注册地址", "address":"科技路1号"})).unwrap();
        assert!(address_only.contacts.is_none());
        assert_eq!(address_only.addresses.unwrap()[0].address_type, AddressType::Registered);

        let incomplete_address = request(json!({"address_contact_name":"李四"})).unwrap();
        assert!(incomplete_address.validate_structure(CustomerProfileOperation::Create).is_err());
        assert!(matches!(
            request(json!({"address_type":"其他", "address":"科技路1号"})),
            Err(ADDRESS_TYPE_INVALID)
        ));
    }
}
