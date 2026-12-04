//! 采购退货沿实际采购来源执行完整统一授权，分页和版本上限共享同一条件。

use erp_procurement::repository::purchase_order::scope::PurchaseReadScope;
use erp_returns::repository::returns::{
    PurchaseReturnOrderFilter, PurchaseReturnOrderRow, PurchaseReturnVersion, purchase_scope,
};
use mongodb::Database;
use mongodb::bson::doc;
use persistence_core::{Executor, PageResult, QueryFilter};

use crate::Result;

// 处理采购退货时，页行、总数都先沿当前退货单的实际采购来源执行授权。
//
// 调用参数：
// db 是事实数据库；filter 是业务筛选；scope 是当前采购授权；executor 是原事务。
//
// 与完整授权条件一致的当前页及总数。
//
// 授权失效或数据库读取失败时拒绝。
pub(in crate::returns_center) async fn search(
    db: &Database,
    filter: &PurchaseReturnOrderFilter,
    scope: &PurchaseReadScope,
    executor: &mut dyn Executor,
) -> Result<PageResult<PurchaseReturnOrderRow>> {
    scope.ensure_current(executor)?;
    let result = purchase_scope::search(
        db,
        filter,
        scope.related_stages(filter.to_doc(), "$purchase_order_id"),
        executor,
    )
    .await?;
    scope.ensure_current(executor)?;
    Ok(result)
}

// 处理采购退货时，仅对业务筛选与来源授权的交集应用退货版本数量上限。
//
// 调用参数：
// db 是事实数据库；filter 与列表一致；scope 是当前采购授权；executor 是原事务。
//
// 稳定 ID 顺序的最多 10001 个退货版本。
//
// 授权失效或数据库读取失败时拒绝。
pub(in crate::returns_center) async fn versions(
    db: &Database,
    filter: &PurchaseReturnOrderFilter,
    scope: &PurchaseReadScope,
    executor: &mut dyn Executor,
) -> Result<Vec<PurchaseReturnVersion>> {
    scope.ensure_current(executor)?;
    let result = purchase_scope::versions(
        db,
        filter,
        scope.related_stages(filter.to_doc(), "$purchase_order_id"),
        executor,
    )
    .await?;
    scope.ensure_current(executor)?;
    Ok(result)
}

// 处理采购退货时，仅给出已通过实际采购来源完整授权的退货身份及来源身份。
//
// 调用参数：
// db 为退货事实数据库；id 为精确退货身份；scope 为原 DETAIL 凭证；executor 为原事务。
//
// 来源存在且授权命中时返回退货身份与采购来源身份，否则返回 None。
//
// 凭证失效、模型不符或数据库读取失败时拒绝。
pub(in crate::returns_center) async fn identity(
    db: &Database,
    id: &str,
    scope: &PurchaseReadScope,
    executor: &mut dyn Executor,
) -> Result<Option<(String, String)>> {
    scope.ensure_current(executor)?;
    let result = purchase_scope::identity(
        db,
        scope.related_stages(doc! { "id": id, "deleted_at": 0_i64 }, "$purchase_order_id"),
        executor,
    )
    .await?;
    scope.ensure_current(executor)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_identity::entity::access_control::{ResolvedScope, ScopeClause};
    use erp_identity::testing::fixed_authorization;
    use erp_permissions::purchase_order as purchase_order_permissions;
    use erp_procurement::PurchaseDataScope;
    use erp_procurement::authorization::PurchaseMapping;
    use erp_procurement::service::purchase_order::access::PurchaseAccess;
    use mongodb::bson::Bson;
    use persistence_core::testing::SnapshotExecutor;

    use super::*;

    // 验证采购退货：成功编译的详情凭证必须绑定实际来源，授权完成后只交付身份投影。
    #[tokio::test]
    async fn purchase_return_detail_correlates_complete_authorization_to_purchase_source() {
        let client =
            mongodb::Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1").await.unwrap();
        let db = client.database("purchase_return_identity");
        let authorization = fixed_authorization(
            &[purchase_order_permissions::DETAIL],
            ResolvedScope {
                role_clauses: vec![ScopeClause { company: true, ..Default::default() }],
                user_limit: None,
            },
            vec![],
            vec![(
                purchase_order_permissions::DETAIL,
                Arc::new(PurchaseMapping::new("purchase_order").unwrap()),
            )],
        )
        .unwrap();
        let access = PurchaseAccess::new(db.clone(), PurchaseDataScope::shared(db, authorization));
        let actor = AuditActor::new("buyer".into(), "buyer".into(), AccountKind::Admin);
        let (_, scope) = access
            .resolve(&actor, &purchase_order_permissions::DETAIL, &mut SnapshotExecutor::default())
            .await
            .unwrap();

        let pipeline =
            scope.related_stages(doc! { "id": "return", "deleted_at": 0_i64 }, "$purchase_order_id");
        assert_eq!(pipeline[0], doc! { "$match": { "id": "return", "deleted_at": 0_i64 } });
        let lookup = pipeline[1].get_document("$lookup").unwrap();
        assert_eq!(lookup.get_document("let").unwrap(), &doc! { "source_id": "$purchase_order_id" });
        let source = lookup.get_array("pipeline").unwrap();
        let authorization: Vec<_> = scope.stages().iter().cloned().map(Bson::Document).collect();
        assert_eq!(&source[1..1 + authorization.len()], authorization.as_slice());
        assert_eq!(pipeline[2], doc! { "$match": { "__authorized_purchase_source.0": { "$exists": true } } });
    }
}
