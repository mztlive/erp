//! 采购列表的一致授权快照；范围与业务版本跨页携带。
//! 采购负责人候选由采购人员目录提供，不从采购单集合生成。

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use application_core::{AuditActor, PageView};
use erp_core::ids::{SalesOrderId, SupplierAccountId};
use erp_permissions::purchase_order as purchase_order_permissions;
use erp_procurement::PurchaseResolvedScope;
use erp_procurement::dto::purchase_order::{PurchaseOrderListParams, SortDir};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_procurement::repository::purchase_order::scope::{PurchaseReadScope, PurchaseVersion};
use erp_procurement::repository::purchase_order::{PurchaseOrderFilter, PurchaseOrderRow};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use serde::Serialize;
use validator::Validate;

use super::PurchaseOrderReadService;
use super::access::PurchaseAccess;
use super::dto::PurchaseOrderListItemView;
use super::repository::list_facts::keyword_reference_ids;
use super::repository::{PurchaseOrderListFacts, load_purchase_order_list_page};
use crate::Result;

/// 查询直接复用领域 DTO，scope_version 与原有数值参数均在 URL 边界解码。
pub type PurchaseListParams = PurchaseOrderListParams;

/// 列表响应保持分页、归属口径与授权时点，不传输负责人候选。
#[derive(Serialize)]
pub struct PurchaseListView {
    /// 分页结果。
    #[serde(flatten)]
    pub data: PageView<PurchaseOrderListItemView>,
    /// 当前采购责任口径，不代表组织隔离已生效。
    pub ownership_basis: &'static str,
    /// 跨页与导出必须原样回传的范围版本。
    pub scope_version: String,
    /// RBAC 策略版本。
    pub policy_version: u64,
    /// 组织配置版本。
    /// 授权解析时点。
    pub as_of: String,
    /// 预留空结果原因；完整授权查询当前返回 `None`。
    pub empty_reason: Option<&'static str>,
    /// 当前采购范围口径摘要，不含内部授权证明。
    pub scope_summary: &'static str,
}

/// 同一事务内的列表快照，供跨页版本复核。
pub(super) struct PurchaseSnapshot {
    /// 当前页投影行。
    pub page: persistence_core::PageResult<PurchaseOrderRow>,
    /// 当前页关联事实。
    pub facts: PurchaseOrderListFacts,
    /// 页码。
    pub page_no: u64,
    /// 单页条数。
    pub page_size: u32,
    /// 身份授权上下文。
    pub context: PurchaseResolvedScope,
}

impl PurchaseOrderReadService {
    // 读取采购单列表时，授权、总数与业务身份版本全部在同一个事务读取。
    //
    // 返回带范围版本的列表快照，不含负责人候选。
    //
    // 缺范围版本的后续页、范围变化、筛选非法或仓储失败时拒绝。
    //
    // 业务边界：
    // 负责人筛选只收窄授权结果，不生产人员候选，也不授予改派资格。
    pub(super) async fn list_snapshot(
        &self,
        params: &PurchaseOrderListParams,
        actor: &AuditActor,
    ) -> Result<PurchaseSnapshot> {
        let db = self.db.clone();
        let access = self.access();
        let params = params.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (mut context, scope, filter) =
                        list_query(&db, &access, &params, &actor, executor).await?;
                    let (page, facts) = load_purchase_order_list_page(&db, &filter, &scope, executor).await?;

                    let versions = db.purchase_orders().query_versions(&filter, &scope, executor).await?;
                    context.scope_version = list_scope_version(&context.scope_version, &versions)?;

                    scope.validate(executor).await?;
                    Ok(PurchaseSnapshot {
                        page,
                        facts,
                        page_no: filter.page,
                        page_size: filter.page_size,
                        context,
                    })
                })
            })
            .await
    }

    // 为采购单列表绑定范围版本时，在独立快照中重新解析授权和关键词，只读取完整匹配版本。
    //
    // 调用参数：
    // * `params` - 与首次列表相同的查询参数
    //
    // 返回当前授权与全部匹配采购单版本组成的范围版本。
    //
    // 动作权限、筛选、历史参与或版本集合超限时拒绝；仓储失败向上传播。
    //
    // 业务边界：
    // 关键词关联事实必须重新读取；不得复用首拍授权、历史参与或匹配 ID。
    pub(super) async fn scope_fingerprint(
        &self,
        params: &PurchaseOrderListParams,
        actor: &AuditActor,
    ) -> Result<String> {
        let db = self.db.clone();
        let access = self.access();
        let params = params.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (context, scope, filter) =
                        list_query(&db, &access, &params, &actor, executor).await?;
                    let versions = db.purchase_orders().query_versions(&filter, &scope, executor).await?;
                    let version = list_scope_version(&context.scope_version, &versions)?;
                    scope.validate(executor).await?;
                    Ok(version)
                })
            })
            .await
    }
}

// 读取采购单列表时，在同一事务重新解析列表授权、历史参与、关键词与筛选。
//
// 调用参数：
// * `db` - 关联事实所在数据库
// * `access` - 采购范围访问器
// * `params` - 原始筛选参数
// * `executor` - 当前快照执行器
//
// 返回授权上下文、对象范围与规范化列表筛选。
//
// 授权、筛选或关联关键词读取失败时拒绝。
async fn list_query(
    db: &Database,
    access: &PurchaseAccess,
    params: &PurchaseOrderListParams,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<(PurchaseResolvedScope, PurchaseReadScope, PurchaseOrderFilter)> {
    let (context, scope) = access.resolve(actor, &purchase_order_permissions::LIST, executor).await?;

    params.validate()?;
    let query = params.normalized()?;
    let (keyword_sales_order_ids, keyword_supplier_ids) =
        keyword_reference_ids(db, query.q.as_deref(), executor).await?;

    let filter = PurchaseOrderFilter {
        owner_user_ids: query.owner_user_ids,
        keyword_sales_order_ids,
        keyword_supplier_ids,
        purchase_no: query.q,
        sales_order_id: query.sales_order_id.map(SalesOrderId::new),
        supplier_id: query.supplier_id.map(SupplierAccountId::new),
        status: query.status,
        purchase_type: query.purchase_type,
        page: query.paging.page,
        page_size: query.paging.page_size,
        sort_by: Some(query.paging.sort_by.to_string()),
        sort_ascending: matches!(query.paging.sort_dir, SortDir::Asc),
    };
    Ok((context, scope, filter))
}

// 沿用完整身份版本集合的哈希绑定，并整体不接受超限。
//
// 调用参数：
// * `scope_version` - 本次独立解析的授权版本
// * `versions` - 仓储按稳定 ID 排序的全部匹配采购单版本
//
// 返回原授权版本与业务指纹组成的版本字符串。
//
// 超过 10000 行时返回原有查询上限错误。
fn list_scope_version(scope_version: &str, versions: &[PurchaseVersion]) -> Result<String> {
    if versions.len() > 10_000 {
        return Err(crate::errors::purchase_order_query_limit());
    }
    let mut fingerprint = DefaultHasher::new();
    versions.hash(&mut fingerprint);
    Ok(format!("{scope_version}:{:x}", fingerprint.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    // 验证采购单列表：指纹保持原先对完整 Vec 哈希的协议，空集合也必须绑定授权版本。
    #[test]
    fn purchase_fingerprint_preserves_full_version_hash_and_empty_scope() {
        let versions = vec![
            PurchaseVersion { id: "po-1".into(), version: 2 },
            PurchaseVersion { id: "po-2".into(), version: 4 },
        ];
        let mut legacy = DefaultHasher::new();
        versions.hash(&mut legacy);
        assert_eq!(
            list_scope_version("policy:org", &versions).unwrap(),
            format!("policy:org:{:x}", legacy.finish())
        );

        let empty = list_scope_version("policy:org", &[]).unwrap();
        assert_ne!(empty, list_scope_version("new-policy:org", &[]).unwrap());
        assert_ne!(empty, list_scope_version("policy:org", &versions).unwrap());
    }

    // 验证采购单列表：非当前页的匹配单据版本和身份变化也必须改变跨页指纹。
    #[test]
    fn purchase_fingerprint_detects_business_versions_and_membership_changes() {
        let mut versions = vec![
            PurchaseVersion { id: "po-1".into(), version: 2 },
            PurchaseVersion { id: "po-2".into(), version: 4 },
        ];
        let first = list_scope_version("scope", &versions).unwrap();
        versions[1].version += 1;
        assert_ne!(first, list_scope_version("scope", &versions).unwrap());

        versions[1].version -= 1;
        versions[1].id = "po-3".into();
        assert_ne!(first, list_scope_version("scope", &versions).unwrap());
    }

    // 验证采购单列表：恰好上限允许完整哈希，超限保持原错误并不得截断成功。
    #[test]
    fn purchase_fingerprint_rejects_over_limit() {
        let mut versions: Vec<_> =
            (0..10_000).map(|index| PurchaseVersion { id: format!("po-{index:05}"), version: 1 }).collect();
        assert!(list_scope_version("scope", &versions).is_ok());
        versions.push(PurchaseVersion { id: "po-over-limit".into(), version: 1 });
        assert!(matches!(
            list_scope_version("scope", &versions),
            Err(Error::ValidationError(message)) if message == "采购单查询超过上限，请收窄供应商或负责人条件"
        ));
    }

    #[test]
    fn scope_version_is_consumed_and_unsupported_owner_alias_is_rejected() {
        let query: PurchaseListParams = serde_json::from_value(
            serde_json::json!({"page": 2, "scope_version": "v1", "owner_user_ids": "a,b"}),
        )
        .unwrap();
        assert_eq!(query.scope_version.as_deref(), Some("v1"));
        assert!(serde_json::from_value::<PurchaseListParams>(serde_json::json!({"owner": "张三"})).is_err());
    }

    // 验证采购单列表：列表响应不携带负责人候选，已授权行仍返回采购负责人姓名。
    #[test]
    fn purchase_list_omits_owner_candidates_and_keeps_row_owner_name() {
        use erp_procurement::entity::purchase_order::{
            FulfillmentResponsibility, ProgressStatus, PurchaseOrderStatus, PurchaseReviewStatus,
            PurchaseType,
        };

        let view = PurchaseListView {
            data: PageView {
                items: vec![PurchaseOrderListItemView {
                    id: "po-1".to_string(),
                    purchase_no: "PO-1".to_string(),
                    sales_order_id: "so-1".to_string(),
                    sales_order_no: "SO-1".to_string(),
                    sales_owner_name: Some("李四".to_string()),
                    customer_name: Some("测试客户".to_string()),
                    supplier_id: "sup-1".to_string(),
                    supplier_name: "供应商".to_string(),
                    purchase_type: PurchaseType::Physical,
                    fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
                    payment_term_code: "NET-30".to_string(),
                    owner_user_id: Some("buyer-1".to_string()),
                    owner_name: "张三".to_string(),
                    status: PurchaseOrderStatus::Draft,
                    review_status: PurchaseReviewStatus::Pending,
                    gross_amount: "1.00".to_string(),
                    net_amount: "1.00".to_string(),
                    tax_amount: "0.00".to_string(),
                    payment_progress: ProgressStatus::None,
                    payable_over_settled_total: erp_core::money::Amount::zero(),
                    payable_over_invoiced_total: erp_core::money::Amount::zero(),
                    invoice_progress: ProgressStatus::None,
                    fulfillment_progress: ProgressStatus::None,
                    current_submission_id: None,
                    current_revision_id: None,
                    version: 1,
                    created_at: 1,
                }],
                total: 1,
                page: 1,
                page_size: 20,
            },
            ownership_basis: "current_procurement_owner",
            scope_version: "scope-v1".to_string(),
            policy_version: 3,
            as_of: "2026-09-23T00:00:00Z".to_string(),
            empty_reason: None,
            scope_summary: "采购单当前负责人及单据业务组织范围",
        };
        let json = serde_json::to_value(&view).unwrap();
        assert!(json.get("owner_options").is_none());
        assert_eq!(json["ownership_basis"], "current_procurement_owner");
        assert_eq!(json["total"], 1);
        assert_eq!(json["page"], 1);
        assert_eq!(json["page_size"], 20);
        assert_eq!(json["scope_version"], "scope-v1");
        assert_eq!(json["items"][0]["owner_user_id"], "buyer-1");
        assert_eq!(json["items"][0]["owner_name"], "张三");
        assert_eq!(json["items"][0]["sales_owner_name"], "李四");
        assert_eq!(json["items"][0]["customer_name"], "测试客户");
    }
}
