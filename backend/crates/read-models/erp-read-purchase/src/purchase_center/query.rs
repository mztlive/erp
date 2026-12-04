//! 采购单查询与对象中心视图编排。

pub(super) mod deposit_funds;
mod detail;
mod fulfillment;
mod source_update;

use std::collections::HashMap;

use application_core::AuditActor;
use erp_core::money::Amount;
use erp_finance::entity::payable::PayableAccountStatus;
use erp_identity::AccessControlExt;
use erp_identity::repository::prelude::*;
use erp_permissions::purchase_order;
use erp_procurement::dto::purchase_order::{PageView, PurchaseOrderListParams};
use erp_procurement::entity::purchase_order::{
    ProgressStatus, PurchaseOrderRevision, PurchaseOrderSubmission,
};
use erp_procurement::repository::purchase_order::PurchaseOrderRow;
use erp_procurement::service::purchase_order::access::PurchaseAccess;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::PurchaseOrderReadService;
use super::dto::{PurchaseOrderCenterView, PurchaseOrderListItemView};
use super::repository::PurchaseOrderListFacts;
use super::scope::PurchaseListView;
use crate::{Error, Result};

impl PurchaseOrderReadService {
    /// 处理采购单查询时，分页查询采购单列表。
    ///
    /// 排序字段白名单在 Service 层校验（api-contract §4）；行金额取自当前
    /// 提交/版本表头汇总（批量取回，禁止 N+1）。
    ///
    /// # 返回
    /// 返回带范围版本的分页视图。
    ///
    /// # 错误
    /// * `ValidationError` - 分页参数非法或排序字段不在白名单
    /// * `ConflictError` - 跨页范围版本缺失或已变化
    /// * `Forbidden` - 没有列表动作权限
    /// * `RepositoryError` - 数据库查询失败
    ///
    /// # 关键业务约束
    /// 列表与总数在同一授权快照完成；后续页必须回传范围版本。
    /// 人员候选不由此接口生产，行负责人姓名仍来自当前页单据事实。
    pub async fn purchase_order_list(
        &self,
        params: &PurchaseOrderListParams,
        actor: &AuditActor,
    ) -> Result<PurchaseListView> {
        let expected = params.scope_version.as_deref();
        application_core::ensure_deep_page(params.page.unwrap_or(1), expected)?;
        params.validate()?;

        let snapshot = self.list_snapshot(params, actor).await?;
        if expected.is_some_and(|value| value != snapshot.context.scope_version) {
            return Err(Error::data_scope_requires_refresh());
        }

        let items = map_list_items(snapshot.page.items, &snapshot.facts)?;

        let current = self.scope_fingerprint(params, actor).await?;
        if current != snapshot.context.scope_version {
            return Err(Error::data_scope_or_document_changed());
        }

        Ok(PurchaseListView {
            scope_version: snapshot.context.scope_version,
            policy_version: snapshot.context.policy_version,
            as_of: snapshot.context.as_of.as_utc().to_rfc3339(),
            empty_reason: None,
            scope_summary: "采购单当前负责人及单据业务组织范围",
            ownership_basis: "current_procurement_owner",
            data: PageView {
                items,
                total: snapshot.page.total,
                page: snapshot.page_no,
                page_size: snapshot.page_size,
            },
        })
    }

    /// 处理采购单查询时，查询采购单对象中心。
    ///
    /// # 参数
    /// * `id` - 采购单 ID
    /// * `actor` - 已认证操作人；缺少身份时拒绝读取
    ///
    /// # 返回
    /// 返回对象中心视图（当前内容按 版本 > 提交 > 草稿 优先级取用）。
    ///
    /// # 错误
    /// * `NotFound` - 采购单不存在或不可见
    /// * `Unauthenticated` - 缺少当前操作人
    /// * `ConflictError` - 原读取阶段或授权有效期已失效
    /// * `RepositoryError` - 数据库查询失败
    ///
    /// # 关键业务约束
    /// 列表已授权不能作为详情凭证；完整详情与交付检查使用同一授权快照。
    pub async fn purchase_order_detail(
        &self,
        id: &str,
        actor: Option<&AuditActor>,
    ) -> Result<PurchaseOrderCenterView> {
        let actor = actor.ok_or_else(crate::errors::purchase_detail_actor_required)?.clone();
        let service = self.clone();
        let id = id.to_owned();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { service.detail_snapshot(&id, &actor, executor).await })
            })
            .await
    }

    /// 组装采购单查询时，在发送用例的原事务内读取采购邮件依据。
    ///
    /// # 参数
    /// `id` 为采购单身份，`actor` 为当前操作人，`executor` 为发送用例的原事务执行器。
    ///
    /// # 返回
    /// 发送资格和真实采购对象均已授权的当前采购视图。
    ///
    /// # 错误
    /// 发送资格或对象范围拒绝、采购单缺失及关联事实读取失败时返回错误。
    pub async fn purchase_order_email_source(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<PurchaseOrderCenterView> {
        PurchaseAccess::new(self.db.clone(), self.data_scope.clone())
            .require_object(actor, &purchase_order::CORRESPONDENCE_SEND_PURCHASE_EMAIL, id, executor)
            .await?;
        self.detail_view(id, executor).await
    }

    // 读取采购单查询时，在原快照完成详情授权、关联资料读取与结果交付检查。
    async fn detail_snapshot(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<PurchaseOrderCenterView> {
        let (_, _, scope) = self.access().resolve_detail(actor, id, executor).await?;
        let view = self.detail_view(id, executor).await?;
        scope.validate(executor).await?;
        Ok(view)
    }

    // 确定采购单查询的适用条件时，批量解析账号展示姓名。
    //
    // 用于采购创建依据「负责人」列：把销售单创建人解析为账号姓名，避免把账号 ID 直接展示给用户。
    // 采购单列表与对象中心已改用 Repository 批量事实，不再经由本 helper。
    //
    // 调用参数：
    // * `account_ids` - 账号 ID 列表（可重复；空串会被忽略）
    // * `executor` - 当前读取用例的事务执行器。
    //
    // 返回账号 ID → 姓名映射；账号不存在时不写入该键。
    //
    // 失败边界：
    // * `RepositoryError` - 数据库查询失败
    pub(super) async fn resolve_account_names(
        &self,
        account_ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, String>> {
        let unique = application_core::dedup_trimmed_nonempty(account_ids.iter().map(String::as_str));
        if unique.is_empty() {
            return Ok(HashMap::new());
        }
        let accounts = self.db.accounts().list_by_ids(&unique, executor).await?;
        Ok(accounts.into_iter().map(|account| (account.base.id, account.name)).collect())
    }
}

// 读取采购单查询时，按指针命名空间解析列表行金额。
//
// 调用参数：
// * `submission_pointer` - 行当前提交指针
// * `revision_pointer` - 行当前版本指针
// * `submissions` - 当前提交头映射
// * `revisions` - 当前版本头映射
//
// 结果：
// 返回 `(含税, 不含税, 税额)` 字符串；提交指针只查提交映射，版本指针只查
// 版本映射，缺失时返回空字符串三元组.
//
// 调用约束：
// 两种命名空间不得交叉；历史表头不进入映射.
fn list_row_totals(
    submission_pointer: Option<&str>,
    revision_pointer: Option<&str>,
    submissions: &HashMap<String, PurchaseOrderSubmission>,
    revisions: &HashMap<String, PurchaseOrderRevision>,
) -> (String, String, String) {
    if let Some(id) = submission_pointer {
        if let Some(submission) = submissions.get(id) {
            return (
                submission.gross_amount.to_string(),
                submission.net_amount.to_string(),
                submission.tax_amount.to_string(),
            );
        }
        return (String::new(), String::new(), String::new());
    }
    if let Some(id) = revision_pointer
        && let Some(revision) = revisions.get(id)
    {
        return (
            revision.gross_amount.to_string(),
            revision.net_amount.to_string(),
            revision.tax_amount.to_string(),
        );
    }
    (String::new(), String::new(), String::new())
}

// 生成采购单查询视图时，把当前页投影行映射为列表视图。
//
// 调用参数：
// * `rows` - 已授权的当前页投影；行字段移入返回视图
// * `facts` - 同一快照下的关联事实
//
// 返回列表行视图。
//
// 来源销售单号缺失时返回内部错误。
//
// 业务边界：
// 映射不得改变授权集合；金额取自当前提交或版本指针。
fn map_list_items(
    rows: Vec<PurchaseOrderRow>,
    facts: &PurchaseOrderListFacts,
) -> Result<Vec<PurchaseOrderListItemView>> {
    rows.into_iter()
        .map(|row| -> Result<PurchaseOrderListItemView> {
            let sales_order_id = row.sales_order_id.to_string();
            let sales_order_no =
                sales_no_for(facts.sales_order_nos.get(&sales_order_id).map(String::as_str))?;
            let sales_owner_id = facts
                .sales_order_owner_ids
                .get(&sales_order_id)
                .map(String::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty());
            let sales_owner_name = optional_display_name(
                sales_owner_id,
                sales_owner_id.and_then(|id| facts.owner_names.get(id).map(String::as_str)),
            );
            let customer_id = facts
                .sales_order_customer_ids
                .get(&sales_order_id)
                .map(String::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty());
            let customer_name = optional_display_name(
                customer_id,
                customer_id.and_then(|id| facts.customer_names.get(id).map(String::as_str)),
            );
            let supplier_id = row.supplier_id.as_ref();
            let supplier_name =
                supplier_display(supplier_id, facts.supplier_names.get(supplier_id).map(String::as_str));

            let totals = list_row_totals(
                row.current_submission_id.as_deref(),
                row.current_revision_id.as_deref(),
                &facts.submissions,
                &facts.revisions,
            );

            let owner_user_id = row.owner_user_id.filter(|owner| !owner.trim().is_empty());
            let owner_id = owner_user_id.as_deref();
            let owner_name = owner_display(
                owner_id,
                facts.owner_names.get(owner_id.unwrap_or_default()).map(String::as_str),
            );

            let payment_progress = payment_progress(facts.payment_statuses.get(&row.id).copied());
            let payable_over_settled_total =
                facts.payable_over_settled_totals.get(&row.id).copied().unwrap_or_else(Amount::zero);
            let payable_over_invoiced_total =
                facts.payable_over_invoiced_totals.get(&row.id).copied().unwrap_or_else(Amount::zero);
            Ok(PurchaseOrderListItemView {
                id: row.id,
                purchase_no: row.purchase_no,
                sales_order_id,
                sales_order_no,
                sales_owner_name,
                customer_name,
                supplier_id: row.supplier_id.to_string(),
                supplier_name,
                purchase_type: row.purchase_type,
                fulfillment_responsibility: row.fulfillment_responsibility,
                payment_term_code: row.payment_term_code,
                owner_name,
                owner_user_id,
                status: row.status,
                review_status: row.review_status,
                gross_amount: totals.0,
                net_amount: totals.1,
                tax_amount: totals.2,
                payment_progress,
                payable_over_settled_total,
                payable_over_invoiced_total,
                invoice_progress: row.invoice_progress,
                fulfillment_progress: row.fulfillment_progress,
                current_submission_id: row.current_submission_id,
                current_revision_id: row.current_revision_id,
                version: row.version,
                created_at: row.created_at,
            })
        })
        .collect()
}

// 处理采购单查询时，付款进度只转换财务子账状态；无应付账时无已确认付款。
fn payment_progress(status: Option<PayableAccountStatus>) -> ProgressStatus {
    match status {
        None | Some(PayableAccountStatus::Open) => ProgressStatus::None,
        Some(PayableAccountStatus::PartiallySettled | PayableAccountStatus::OverSettled) => {
            ProgressStatus::Partial
        },
        Some(PayableAccountStatus::Settled) => ProgressStatus::Completed,
    }
}

// 生成采购单查询视图时，解析供应商展示名。
//
// 调用参数：
// * `supplier_id` - 供应商账号 ID
// * `name` - 对应的供应商法定名称
//
// 返回已登记名称；缺失或空白时返回明确的名称缺失提示。
//
// 调用约束：
// 账号标识仅用于定位名称，不能作为供应商名称展示。
pub(super) fn supplier_display(supplier_id: &str, name: Option<&str>) -> String {
    name.map(str::trim)
        .filter(|name| !name.is_empty() && *name != supplier_id)
        .unwrap_or("供应商名称不可用")
        .to_owned()
}

// 处理采购单查询时，解析来源销售单业务单号。
//
// 调用参数：
// * `no` - 对应的来源销售单业务单号
//
// 返回业务单号；缺失时返回完整性内部错误.
//
// 失败边界：
// * `Internal` - 采购单关联的销售单不存在
//
// 调用约束：
// 缺失不得回退为 ID，必须失败关闭.
fn sales_no_for(no: Option<&str>) -> Result<String> {
    no.map(str::to_owned).ok_or_else(crate::errors::purchase_related_sales_order_missing)
}

// 生成采购单查询视图时，过滤空白及与对象 ID 相同的污染名称；缺失时返回 `None`。
fn optional_display_name(object_id: Option<&str>, name: Option<&str>) -> Option<String> {
    let trimmed = name.map(str::trim).filter(|value| !value.is_empty())?;
    let object_id = object_id.map(str::trim).filter(|value| !value.is_empty());
    if object_id.is_some_and(|id| id == trimmed) {
        return None;
    }
    Some(trimmed.to_owned())
}

// 生成采购单查询视图时，解析负责人展示名。
//
// 调用参数：
// * `owner_user_id` - 已去空白的负责人 ID
// * `name` - 查得的账号展示名
//
// 优先使用查得的名称；缺失时按是否有负责人返回 `责任账号不可用` 或 `未指定`。
//
// 调用约束：
// 缺失语义与历史实现完全一致，不得改变回退文案.
fn owner_display(owner_user_id: Option<&str>, name: Option<&str>) -> String {
    name.unwrap_or(if owner_user_id.is_some() { "责任账号不可用" } else { "未指定" }).to_owned()
}

// 处理采购单查询时，解析对象中心内容来源优先级。
//
// 调用参数：
// * `has_revision` - 当前版本是否存在
// * `submission_source` - 当前提交的内容来源
//
// 版本存在时返回 `REVISION`，否则有提交时返回提交来源，无内容时返回 `DRAFT`.
//
// 调用约束：
// 优先级固定为版本大于提交大于草稿，不得改变.
fn center_content_source(has_revision: bool, submission_source: Option<&str>) -> String {
    if has_revision {
        return "REVISION".to_string();
    }
    if let Some(source) = submission_source {
        return source.to_string();
    }
    "DRAFT".to_string()
}

#[cfg(test)]
mod detail_authorization_tests {
    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_identity::testing::unavailable_authorization;
    use erp_procurement::FailClosedPurchaseDataScopePort;
    use mongodb::Client;
    use persistence_core::ReadExecutor;

    use super::PurchaseOrderReadService;
    use crate::Error;

    async fn service() -> PurchaseOrderReadService {
        let client = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1").await.unwrap();
        PurchaseOrderReadService::new(
            client.database("purchase_detail_authorization"),
            unavailable_authorization(),
            FailClosedPurchaseDataScopePort::shared(),
            |_, _, _| panic!("授权失败时不得读取销售修订材料"),
            crate::purchase_center::unused_coverage(),
        )
    }

    #[tokio::test]
    async fn missing_actor_is_rejected_before_opening_a_detail_transaction() {
        let error = service().await.purchase_order_detail("purchase", None).await.unwrap_err();
        assert!(matches!(
            error,
            Error::Unauthenticated(message) if message == "采购详情必须提供当前身份"
        ));
    }

    #[tokio::test]
    async fn missing_scope_binding_stops_before_loading_purchase_details() {
        let actor = AuditActor::new("user".into(), "user".into(), AccountKind::Admin);
        let error = service()
            .await
            .detail_snapshot("purchase", &actor, &mut ReadExecutor::default())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(message) if message == "采购范围端口未接线"));
    }
}

#[cfg(test)]
mod query_mapping_tests {
    use std::collections::HashMap;
    use std::str::FromStr;

    use erp_core::ids::{PurchaseOrderId, PurchaseOrderSubmissionId, SalesOrderId, SupplierAccountId};
    use erp_core::money::Amount;
    use erp_finance::entity::payable::{PayableAccount, PayableAccountData, PayableSourceType};
    use erp_procurement::entity::purchase_order::{
        FulfillmentResponsibility, PaymentSubjectSnapshot, PaymentTermSnapshot, ProgressStatus,
        PurchaseOrderStatus, PurchaseOrderSubmission, PurchaseOrderSubmissionData, PurchaseReviewStatus,
        PurchaseType, SupplierSnapshot,
    };

    use super::{
        PurchaseOrderListFacts, PurchaseOrderRow, center_content_source, list_row_totals, map_list_items,
        owner_display, sales_no_for, supplier_display,
    };

    // 读取采购单查询时，生成已授权的采购列表行，用于执行实际视图映射。
    fn list_row(id: &str) -> PurchaseOrderRow {
        PurchaseOrderRow {
            id: id.to_string(),
            purchase_no: format!("PO-{id}"),
            sales_order_id: SalesOrderId::new("so-1"),
            supplier_id: SupplierAccountId::new("sup-1"),
            purchase_type: PurchaseType::Physical,
            fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
            payment_term_code: "NET-30".to_string(),
            created_by: "creator-1".to_string(),
            owner_user_id: Some("buyer-1".to_string()),
            status: PurchaseOrderStatus::Effective,
            review_status: PurchaseReviewStatus::Approved,
            payment_progress: ProgressStatus::Partial,
            invoice_progress: ProgressStatus::None,
            fulfillment_progress: ProgressStatus::Completed,
            current_submission_id: Some("sub-1".to_string()),
            current_revision_id: None,
            version: 2,
            created_at: 1_700_000_000,
        }
    }

    // 验证采购单查询：消费投影行后保持授权行序、身份、指针及负责人回退。
    #[test]
    fn list_mapping_preserves_row_order_and_owned_fields() {
        let mut facts = PurchaseOrderListFacts::default();
        facts.sales_order_nos.insert("so-1".to_string(), "SO-1".to_string());
        facts.sales_order_owner_ids.insert("so-1".to_string(), "seller-1".to_string());
        facts.sales_order_customer_ids.insert("so-1".to_string(), "cust-1".to_string());
        facts.customer_names.insert("cust-1".to_string(), "星辰科技".to_string());
        facts.owner_names.insert("buyer-1".to_string(), "张三".to_string());
        facts.owner_names.insert("seller-1".to_string(), "李四".to_string());
        facts.submissions.insert("sub-1".to_string(), submission("sub-1", "10.00"));
        let mut second = list_row("po-1");
        second.owner_user_id = Some("  ".to_string());

        let items = map_list_items(vec![list_row("po-2"), second], &facts).unwrap();
        assert_eq!(items.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["po-2", "po-1"]);
        assert_eq!(items[0].purchase_no, "PO-po-2");
        assert_eq!(items[0].sales_owner_name.as_deref(), Some("李四"));
        assert_eq!(items[0].customer_name.as_deref(), Some("星辰科技"));
        assert_eq!(items[0].payment_term_code, "NET-30");
        assert_eq!(items[0].current_submission_id.as_deref(), Some("sub-1"));
        assert_eq!(items[0].current_revision_id, None);
        assert_eq!(items[0].gross_amount, "10.00");
        assert_eq!(items[0].supplier_name, "供应商名称不可用");
        assert_eq!(items[0].owner_user_id.as_deref(), Some("buyer-1"));
        assert_eq!(items[0].owner_name, "张三");
        assert_eq!((items[0].version, items[0].created_at), (2, 1_700_000_000));

        assert_eq!(items[1].owner_user_id, None);
        assert_eq!(items[1].owner_name, "未指定");
        assert_eq!(items[1].sales_owner_name.as_deref(), Some("李四"));
        assert_eq!(items[1].customer_name.as_deref(), Some("星辰科技"));
    }

    // 验证采购单查询：销售负责人与客户名称缺失、空白或被标识污染时返回 None。
    #[test]
    fn list_mapping_filters_missing_blank_and_id_polluted_sales_and_customer_names() {
        let mut facts = PurchaseOrderListFacts::default();
        facts.sales_order_nos.insert("so-1".to_string(), "SO-1".to_string());
        facts.sales_order_owner_ids.insert("so-1".to_string(), "seller-1".to_string());
        facts.sales_order_customer_ids.insert("so-1".to_string(), "cust-1".to_string());

        // 缺失映射时均为 None
        let items = map_list_items(vec![list_row("po-1")], &facts).unwrap();
        assert_eq!(items[0].sales_owner_name, None);
        assert_eq!(items[0].customer_name, None);

        // 空白或与 ID 相同时均过滤为 None
        facts.owner_names.insert("seller-1".to_string(), "   ".to_string());
        facts.customer_names.insert("cust-1".to_string(), "cust-1".to_string());
        let items = map_list_items(vec![list_row("po-1")], &facts).unwrap();
        assert_eq!(items[0].sales_owner_name, None);
        assert_eq!(items[0].customer_name, None);

        // 带空白的真实名称保留并裁剪
        facts.owner_names.insert("seller-1".to_string(), " 李四 ".to_string());
        facts.customer_names.insert("cust-1".to_string(), " 星辰科技 ".to_string());
        let items = map_list_items(vec![list_row("po-1")], &facts).unwrap();
        assert_eq!(items[0].sales_owner_name.as_deref(), Some("李四"));
        assert_eq!(items[0].customer_name.as_deref(), Some("星辰科技"));
    }

    // 验证采购单查询：非空列表关联销售单缺失时必须停止映射。
    #[test]
    fn list_mapping_rejects_missing_sales_order() {
        let error = map_list_items(vec![list_row("po-1")], &PurchaseOrderListFacts::default()).unwrap_err();
        assert!(matches!(error, crate::Error::Internal(_)));
    }

    #[test]
    fn list_payment_progress_follows_posted_finance_totals_and_reversals() {
        let amount = |value| Amount::from_str(value).unwrap();
        let mut account = PayableAccount::new(
            "payable-1".to_string().into(),
            PayableAccountData {
                source_document_id: "po-1".into(),
                supplier_id: "sup-1".to_string().into(),
                source_type: PayableSourceType::PurchaseOrder,
                gross_total: amount("60"),
                settled_total: Amount::zero(),
                invoiceable_total: amount("60"),
                invoiced_total: Amount::zero(),
            },
            "cashier",
        )
        .unwrap();
        let mut facts = PurchaseOrderListFacts::default();
        facts.sales_order_nos.insert("so-1".to_string(), "SO-1".into());

        for (paid, expected) in [
            ("0", ProgressStatus::None),
            ("30", ProgressStatus::Partial),
            ("60", ProgressStatus::Completed),
            ("30", ProgressStatus::Partial),
            ("0", ProgressStatus::None),
        ] {
            account.sync_totals(amount(paid), Amount::zero(), "cashier").unwrap();
            facts.payment_statuses.insert("po-1".into(), account.stable.status);
            let mut row = list_row("po-1");
            row.payment_progress = ProgressStatus::None;
            let items = map_list_items(vec![row], &facts).unwrap();
            assert_eq!(items[0].payment_progress, expected, "paid={paid}");
        }

        facts.payment_statuses.clear();
        let items = map_list_items(vec![list_row("po-1")], &facts).unwrap();
        assert_eq!(items[0].payment_progress, ProgressStatus::None);
        assert_eq!(items[0].payable_over_settled_total, Amount::zero());
        assert_eq!(items[0].payable_over_invoiced_total, Amount::zero());

        facts.payable_over_settled_totals.insert("po-1".into(), amount("25.50"));
        facts.payable_over_invoiced_totals.insert("po-1".into(), amount("12.00"));
        let items = map_list_items(vec![list_row("po-1")], &facts).unwrap();
        assert_eq!(items[0].payable_over_settled_total, amount("25.50"));
        assert_eq!(items[0].payable_over_invoiced_total, amount("12.00"));
    }

    // 处理采购单查询时，生成最小提交头用于金额映射测试。
    fn submission(id: &str, gross: &str) -> PurchaseOrderSubmission {
        PurchaseOrderSubmission::new(
            PurchaseOrderSubmissionId::new(id.to_string()),
            PurchaseOrderSubmissionData {
                payment_subject: PaymentSubjectSnapshot::new(
                    "party-1".to_string().into(),
                    "我方公司".into(),
                    "so-1".to_string().into(),
                    "sales-rev-1".to_string().into(),
                )
                .unwrap(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                submission_no: format!("SUB-{id}"),
                supplier_id: SupplierAccountId::new("sup-1"),
                purchase_type: PurchaseType::Physical,
                fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
                supplier_revision_id: erp_core::ids::SupplierCommercialProfileRevisionId::new("suprev-1"),
                supplier_snapshot: SupplierSnapshot::new("供应商".to_string()).expect("快照合法"),
                payment_term_snapshot: PaymentTermSnapshot::new(
                    "NET-30".to_string(),
                    false,
                    None,
                    None,
                    crate::purchase_center::test_support::payment_term_fact,
                )
                .expect("条款合法"),
                gross_amount: Amount::from_str(gross).unwrap(),
                net_amount: Amount::from_str(gross).unwrap(),
                tax_amount: Amount::from_str("0").unwrap(),
            },
        )
        .unwrap()
    }

    // 验证采购单查询：提交指针只读提交命名空间，即使版本映射存在同名键也不得交叉。
    #[test]
    fn submission_pointer_never_reads_revision_namespace() {
        let mut submissions = HashMap::new();
        submissions.insert("shared-id".to_string(), submission("shared-id", "10.00"));
        let revisions = HashMap::new();
        assert_eq!(
            list_row_totals(Some("shared-id"), Some("shared-id"), &submissions, &revisions),
            ("10.00".to_string(), "10.00".to_string(), "0".to_string())
        );
        assert_eq!(
            list_row_totals(Some("missing"), Some("shared-id"), &submissions, &revisions),
            (String::new(), String::new(), String::new())
        );
    }

    // 验证采购单查询：版本指针只读版本命名空间。
    #[test]
    fn revision_pointer_reads_revision_only() {
        let submissions = HashMap::new();
        assert_eq!(
            list_row_totals(None, Some("missing-rev"), &submissions, &HashMap::new()),
            (String::new(), String::new(), String::new())
        );
    }

    // 验证采购单查询：供应商缺失、空白或名称被历史标识污染时明确提示，真实名称正常展示。
    #[test]
    fn supplier_display_requires_readable_name() {
        assert_eq!(supplier_display("sup-1", None), "供应商名称不可用");
        assert_eq!(supplier_display("sup-1", Some("  ")), "供应商名称不可用");
        assert_eq!(supplier_display("sup-1", Some("sup-1")), "供应商名称不可用");
        assert_eq!(supplier_display("sup-1", Some("  供应商甲  ")), "供应商甲");
    }

    // 验证采购单查询：缺失销售单必须报完整性错误，不得回退 ID。
    #[test]
    fn missing_sales_order_is_internal_error() {
        assert!(
            matches!(sales_no_for(None), Err(crate::Error::Internal(message)) if message == "采购单关联的销售单不存在")
        );
        assert_eq!(sales_no_for(Some("SO-1")).unwrap(), "SO-1");
        assert_eq!(sales_no_for(Some("")).unwrap(), "");
    }

    // 验证采购单查询：负责人三态回退与历史文案一致。
    #[test]
    fn owner_fallback_matrix() {
        assert_eq!(owner_display(None, None), "未指定");
        assert_eq!(owner_display(Some("buyer-1"), None), "责任账号不可用");
        assert_eq!(owner_display(Some("buyer-1"), Some("张三")), "张三");
        assert_eq!(owner_display(Some("buyer-1"), Some("")), "");
    }

    // 验证采购单查询：内容来源优先级固定为版本大于提交大于草稿。
    #[test]
    fn content_source_priority_is_revision_over_submission_over_draft() {
        assert_eq!(center_content_source(true, Some("SUBMISSION")), "REVISION".to_string());
        assert_eq!(center_content_source(false, Some("SUBMISSION")), "SUBMISSION".to_string());
        assert_eq!(center_content_source(false, None), "DRAFT".to_string());
    }

    // 验证采购单查询：空采购页映射保持为空，不要求关联事实存在。
    #[test]
    fn empty_list_mapping_stays_empty() {
        assert!(map_list_items(Vec::new(), &PurchaseOrderListFacts::default()).unwrap().is_empty());
    }
}
