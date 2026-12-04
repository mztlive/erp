//! 门户申请、开放资格与独立成功回执的集合访问器。
pub mod application_list;
pub mod portal_grants;

use application_core::{CommandFingerprint, CommandReceipt};
use entity_core::BaseModel;
use entity_macros::Entity;
use mongodb::Database;
use persistence_core::Repository;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{OfferingApplication, QuoteAccessGrant};
use crate::Result;

/// 所有门户命令独立保存成功结果，不依赖审计展示。
#[derive(Debug, Clone, Serialize, Deserialize, Entity)]
pub struct PortalCommandReceipt {
    #[serde(flatten)]
    pub base: BaseModel,
    pub schema_version: u16,
    pub actor_id: String,
    pub supplier_id: String,
    pub action: String,
    pub resource_type: String,
    pub scope_id: Option<String>,
    pub fingerprint: String,
    pub fingerprint_algorithm: String,
    pub key_hash: String,
    pub result: Value,
}
impl PortalCommandReceipt {
    /// 保存规范命令身份和原结果。
    /// 不可变成功回执。
    /// 身份、结果或指纹非法时拒绝。
    /// `command` 来自认证操作人和原载荷；`supplier_id` 来自有效绑定。
    pub fn new(command: &CommandReceipt, supplier_id: &str, result: &Value) -> Result<Self> {
        let value = Self {
            base: BaseModel::new(command.id().to_string()),
            schema_version: 1,
            actor_id: command.actor_id().to_string(),
            supplier_id: supplier_id.to_string(),
            action: command.action().to_string(),
            resource_type: command.resource_type().to_string(),
            scope_id: command.scope_id().map(str::to_string),
            fingerprint: command.fingerprint().as_str().to_string(),
            fingerprint_algorithm: "sha256-canonical-v1".to_string(),
            key_hash: command.idempotency_key_hash().digest_hex().to_string(),
            result: result.clone(),
        };
        value.validate()?;
        Ok(value)
    }
    /// 验证回执持久化合同，禁止未知或软删除回执作为未执行重跑。
    /// 合法回执成功。
    /// 损坏或未知schema失败关闭。
    pub fn validate(&self) -> Result<()> {
        CommandFingerprint::parse(self.fingerprint.clone())
            .map_err(|_| crate::error::messages::portal::command_receipt_corrupt())?;
        if self.schema_version != 1
            || self.base.is_deleted()
            || self.base.version == 0
            || self.fingerprint_algorithm != "sha256-canonical-v1"
            || self.result.is_null()
            || [&self.base.id, &self.actor_id, &self.supplier_id, &self.action, &self.resource_type]
                .iter()
                .any(|v| v.trim().is_empty())
        {
            return Err(crate::error::messages::portal::portal_command_receipt_corrupt());
        }
        if self.scope_id.as_deref().is_some_and(|scope| scope != self.supplier_id) {
            return Err(crate::error::messages::portal::command_receipt_owner_mismatch());
        }
        if self.key_hash.len() != 64 || !self.key_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(crate::error::messages::portal::command_receipt_corrupt());
        }
        Ok(())
    }
    /// 按完整命令身份恢复结果。
    /// 原成功结果。
    /// 异载荷冲突，身份损坏失败关闭。
    /// `command` 必须使用原操作号和载荷。
    pub fn replay(&self, command: &CommandReceipt) -> Result<Value> {
        self.validate()?;

        if self.base.id != command.id()
            || self.actor_id != command.actor_id()
            || self.action != command.action()
            || self.resource_type != command.resource_type()
            || self.scope_id.as_deref() != command.scope_id()
            || self.key_hash != command.idempotency_key_hash().digest_hex()
        {
            return Err(crate::error::messages::portal::command_receipt_mismatch());
        }

        if self.fingerprint != command.fingerprint().as_str() {
            return Err(crate::error::messages::portal::submission_conflict());
        }
        Ok(self.result.clone())
    }
}
/// 门户拥有的集合访问器。
pub trait PortalSupplyExt {
    /// 商业申请集合。
    const PORTAL_APPLICATIONS: &'static str = "supplier_portal_offering_applications";
    /// SKU定向开放集合。
    const PORTAL_QUOTE_GRANTS: &'static str = "supplier_portal_quote_grants";
    /// 命令成功回执集合。
    const PORTAL_COMMAND_RECEIPTS: &'static str = "supplier_portal_command_receipts";
    /// 取得申请仓储。
    /// 调用方执行器驱动的CAS仓储。
    fn portal_applications(&self) -> Repository<'_, OfferingApplication>;
    /// 取得定向开放仓储。
    /// 授权记录仓储。
    fn portal_quote_grants(&self) -> Repository<'_, QuoteAccessGrant>;
    /// 取得独立回执仓储。
    /// 成功回执仓储。
    fn portal_command_receipts(&self) -> Repository<'_, PortalCommandReceipt>;
}
impl PortalSupplyExt for Database {
    fn portal_applications(&self) -> Repository<'_, OfferingApplication> {
        Repository::new(self, Self::PORTAL_APPLICATIONS)
    }
    fn portal_quote_grants(&self) -> Repository<'_, QuoteAccessGrant> {
        Repository::new(self, Self::PORTAL_QUOTE_GRANTS)
    }
    fn portal_command_receipts(&self) -> Repository<'_, PortalCommandReceipt> {
        Repository::new(self, Self::PORTAL_COMMAND_RECEIPTS)
    }
}

/// 读取同一供应商和供给待确认的调价、停供申请，多取一条用于判断是否超限。
pub async fn pending_offering_changes(
    db: &Database,
    supplier_id: &str,
    offering_id: &str,
    max_items: u32,
    executor: &mut dyn persistence_core::Executor,
) -> persistence_core::Result<Vec<OfferingApplication>> {
    persistence_core::mongo_ops::find_many(
        &db.portal_applications().collection(),
        pending_filter(supplier_id, offering_id),
        mongodb::options::FindOptions::builder()
            .sort(mongodb::bson::doc! {"created_at":-1,"id":1})
            .limit(i64::from(max_items) + 1)
            .build(),
        executor,
    )
    .await
}

fn pending_filter(supplier_id: &str, offering_id: &str) -> mongodb::bson::Document {
    mongodb::bson::doc! {
        "supplier_id": supplier_id,
        "snapshot.offering_id": offering_id,
        "status": "SUBMITTED",
        "snapshot.kind": {"$in": ["TERMS_CHANGE", "STOP_SUPPLY"]},
        "deleted_at": entity_core::NOT_DELETED_TIMESTAMP_BSON,
    }
}

#[cfg(test)]
mod pending_tests {
    use entity_core::NOT_DELETED_TIMESTAMP_BSON;

    use super::pending_filter;
    #[test]
    fn pending_filter_requires_exact_source_and_submitted_change_kind() {
        let filter = pending_filter("supplier-a", "offering-a");
        assert_eq!(filter.get_str("supplier_id").unwrap(), "supplier-a");
        assert_eq!(filter.get_str("snapshot.offering_id").unwrap(), "offering-a");
        assert_eq!(filter.get_str("status").unwrap(), "SUBMITTED");
        assert_eq!(filter.get_document("snapshot.kind").unwrap().get_array("$in").unwrap().len(), 2);
        assert_eq!(filter.get_i64("deleted_at").unwrap(), NOT_DELETED_TIMESTAMP_BSON);
        assert!(!filter.contains_key("$or"));
    }
}
