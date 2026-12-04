//! 从持久化询价预览读取本人授权所用事实。
use std::sync::Arc;

use async_trait::async_trait;
use erp_core::common::time::Instant;
use erp_identity::entity::authorization::{AccessContext, FactValue, ObjectFacts};
use erp_identity::{AccessFactsPort, ResourceTargets, Result as IdentityResult};
use erp_sales::entity::sales_inquiry_import::InquiryImportPreview;
use erp_sales::repository::extensions::SalesInquiryImportExt;
use mongodb::Database;
use persistence_core::Executor;

const PREVIEW_RESOURCE: &str = "sales_inquiry_import_preview";

struct PreviewFacts(Database);
#[async_trait]
impl AccessFactsPort for PreviewFacts {
    async fn load(
        &self,
        _: &AccessContext,
        ids: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> IdentityResult<Vec<ObjectFacts>> {
        let mut objects = Vec::new();
        for id in ids.ids() {
            if let Some(preview) = self.0.inquiry_import_previews().find_by_id(id, executor).await? {
                objects.push(preview_facts(&preview));
            }
        }
        Ok(objects)
    }
}

fn preview_facts(preview: &InquiryImportPreview) -> ObjectFacts {
    ObjectFacts {
        resource: PREVIEW_RESOURCE.into(),
        id: preview.base.id.clone(),
        version: preview.base.version.to_string(),
        valid_until: Some(Instant::from_unix_secs(preview.expires_at)),
        owner_id: FactValue::Known(Some(preview.actor_id.clone())),
        ..Default::default()
    }
}

/// 构造询价导入预览的真实事实读取器。
///
/// db 为业务数据库。
///
/// 读取持久化预览发起人及版本的实现。
pub(super) fn preview_facts_reader(db: Database) -> Arc<dyn AccessFactsPort> {
    Arc::new(PreviewFacts(db))
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_sales::entity::sales_inquiry::InquiryRequirementData;

    use super::*;

    #[test]
    fn preview_owner_and_version_come_from_persisted_preview_instead_of_inquiry_owner() {
        let mut preview = InquiryImportPreview {
            base: BaseModel::fake(),
            inquiry_id: "inquiry".into(),
            actor_id: "uploader".into(),
            creation_customer_id: None,
            expected_version: 3,
            input_fingerprint: "a".repeat(64),
            errors: vec![],
            merges: vec![],
            data: InquiryRequirementData::default(),
            expires_at: 100,
            result: None,
        };
        preview.base.id = "preview".into();
        preview.base.version = 7;
        let facts = preview_facts(&preview);
        assert_eq!(facts.resource, PREVIEW_RESOURCE);
        assert_eq!(facts.id, "preview");
        assert_eq!(facts.version, "7");
        assert_eq!(facts.owner_id, FactValue::Known(Some("uploader".into())));
        assert_eq!(facts.assignee_id, FactValue::Missing);
    }
}
