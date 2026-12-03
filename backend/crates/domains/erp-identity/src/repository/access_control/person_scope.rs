//! 人员唯一范围仓储；旧集合只允许迁移入口读取。
use mongodb::bson::doc;
use persistence_core::{Executor, Repository, Result};

use crate::entity::access_control::person_scope::PersonDataScope;

/// 为当前人员数据范围集合提供按人查询，不读取旧范围集合。
#[allow(async_fn_in_trait)]
pub trait PersonDataScopeRepositoryExt {
    /// 读取指定人员的未删除范围，按资源和动作稳定排序。资源与动作均可省略，省略时不限制对应维度；数据库错误原样返回。
    async fn for_person(
        &self,
        user: &str,
        resource: Option<&str>,
        action: Option<&str>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PersonDataScope>>;
}
impl PersonDataScopeRepositoryExt for Repository<'_, PersonDataScope> {
    // 将人员与可选资源、动作条件下推到数据库，再按资源和动作排序。
    async fn for_person(
        &self,
        user: &str,
        resource: Option<&str>,
        action: Option<&str>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PersonDataScope>> {
        let mut filter = doc! { "user_id": user };
        if let Some(resource) = resource {
            filter.insert("resource", resource);
        }
        if let Some(action) = action {
            filter.insert("action", action);
        }

        self.find_many_sorted(filter, doc! { "resource": 1, "action": 1 }, executor).await
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use mongodb::bson::{Bson, deserialize_from_document};
    use persistence_core::persisted_document;

    use super::*;
    use crate::entity::organization_change::OrganizationState;

    #[test]
    fn legacy_bson_preserves_scope_and_persists_current_shape_only_when_equivalent() {
        let expected = PersonDataScope::default_for("alice", "sales_order", "detail");
        let current = persisted_document(&expected).unwrap();
        let mut old = current.clone();
        old.insert(
            "expression",
            doc! { "additive": true, "history_read": false, "condition": Bson::Null, "alternatives": [] },
        );

        let legacy: PersonDataScope = deserialize_from_document(old.clone()).unwrap();
        assert!(!legacy.requires_scope_replacement());
        let state = OrganizationState::default();
        let at = Instant::from_unix_secs(10);
        assert_eq!(legacy.resolve(&state, at).unwrap(), expected.resolve(&state, at).unwrap());
        assert_eq!(persisted_document(&legacy).unwrap(), current);

        old.insert(
            "expression",
            doc! { "additive": false, "history_read": true, "condition": [], "alternatives": [] },
        );
        let legacy: PersonDataScope = deserialize_from_document(old).unwrap();
        assert!(legacy.requires_scope_replacement());
        assert_eq!(legacy.resolve(&state, at).unwrap(), PersonDataScope::denied());
        let reencoded = persisted_document(&legacy).unwrap();
        let decoded: PersonDataScope = deserialize_from_document(reencoded).unwrap();
        assert_eq!(decoded.expression, legacy.expression);
    }
}
