//! 采购单对象中心事实 Bundle（PROC-R06）。
//!
//! 一次批量返回单个采购单对象中心所需的全部当前指针事实：采购单、供应商
//! 当前法定名称、来源销售单业务单号、负责人展示名、当前生效版本与版本行、
//! 当前提交与提交行、生效版本销售分配、变更历史与应付汇总。指针选择、缺失
//! 校验、内容优先级、金额格式化与 View 映射由 Service 负责；审批运行时仍由
//! 审批 Repository 提供，本模块不读取审批定义、实例与历史，不做任何审批
//! 政策判断。

use std::slice;

use erp_core::common::time::Instant;
use erp_core::ids::{
    PurchaseOrderId, PurchaseOrderRevisionId, PurchaseOrderRevisionLineId, PurchaseOrderSubmissionId,
    PurchaseReturnOrderId, SalesOrderId, SupplierAccountId,
};
use erp_core::money::Amount;
use erp_finance::entity::payable::PayableAccountStatus;
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_identity::AccessControlExt;
use erp_identity::repository::prelude::*;
use erp_party::PartyExt;
use erp_procurement::entity::purchase_order::{
    PurchaseChangeOrder, PurchaseLineSalesAllocation, PurchaseOrder, PurchaseOrderRevision,
    PurchaseOrderRevisionLine, PurchaseOrderSubmission, PurchaseOrderSubmissionLine,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_returns::entity::returns::{SupplierRefund, SupplierRefundStatus, SupplierSettlementMethod};
use erp_returns::repository::{PurchaseReturnOrderRepositoryExt, ReturnsExt, SupplierRefundRepositoryExt};
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_supplier::SupplierExt;
use mongodb::Database;
use persistence_core::{Executor, NoTransaction, Result};

use crate::purchase_center::dto::PurchaseReturnRefundRecordView;

/// 采购单对象中心事实 Bundle。
///
/// 所有映射均以持久化原值返回；`None`/缺键表示关联不存在，由 Service 按
/// 完整性错误或约定回退解释，本层不做业务回退。
#[derive(Debug, Clone, Default)]
pub struct PurchaseOrderCenterFacts {
    /// 采购单主表。
    pub order: Option<PurchaseOrder>,
    /// 供应商当前法定名称。
    pub supplier_name: Option<String>,
    /// 来源销售单业务单号。
    pub sales_order_no: Option<String>,
    /// 负责人展示名。
    pub owner_name: Option<String>,
    /// 当前生效版本头。
    pub current_revision: Option<PurchaseOrderRevision>,
    /// 当前生效版本行。
    pub revision_lines: Vec<PurchaseOrderRevisionLine>,
    /// 当前提交头。
    pub current_submission: Option<PurchaseOrderSubmission>,
    /// 当前提交行。
    pub submission_lines: Vec<PurchaseOrderSubmissionLine>,
    /// 生效版本销售分配。
    pub allocations: Vec<PurchaseLineSalesAllocation>,
    /// 本采购单的变更单。
    pub changes: Vec<PurchaseChangeOrder>,
    /// 应付往来子账。
    pub payable: Option<PurchasePayableFact>,
    /// 本采购单关联的供应商退货退款/留抵记录。
    pub return_refund_records: Vec<PurchaseReturnRefundRecordView>,
}

/// 读取采购详情关联事实时，批量加载采购单对象中心事实。
///
/// # 参数
/// * `order_id` - 采购单主键
/// * `executor` - 数据访问执行器，由 Service 决定事务边界；事务内重验必须复用调用方 executor
///
/// # 返回
/// 返回单个采购单的全部当前指针事实；采购单不存在时 `order` 为 `None`，由
/// Service 映射为 `NotFound`。关联缺失以 `None`/空集合表达，由 Service 按
/// 完整性错误或约定回退解释。
///
/// # 错误
/// MongoDB 查询或反序列化失败时返回错误；不负责缺失校验，软删除已由基类
/// 查询过滤。
///
/// # 约束
/// 查询次数固定有界：主表、供应商名称、销售单、负责人、当前版本与版本行、
/// 当前提交与提交行、销售分配、变更历史与应付汇总各至多一次批量读取，不随
/// 行数增长。只沿 `current_submission_id` 或 `current_revision_id` 读取，
/// 历史提交与历史版本不进入结果；不得读取审批运行时，不得做事务或审批政策
/// 判断。
pub async fn load_purchase_order_center_facts(
    db: &Database,
    order_id: &str,
    executor: &mut dyn Executor,
) -> Result<PurchaseOrderCenterFacts> {
    let Some(order) = db.purchase_orders().find_by_id(order_id, executor).await? else {
        return Ok(PurchaseOrderCenterFacts::default());
    };
    if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
        return load_parallel_facts(db, order).await;
    }
    load_serial_facts(db, order, executor).await
}

// 读取采购详情关联事实时，非事务展示查询并行装配，各分支使用独立执行器。
//
// 调用参数：
// * `order` - 已加载的采购单主表
//
// 返回全部当前指针事实；语义与串行路径一致.
//
// MongoDB 查询或反序列化失败时返回错误.
//
// 调用约束：
// 独立事实并行 join，两条链内串行、链间并行；不读取审批运行时.
async fn load_parallel_facts(db: &Database, order: PurchaseOrder) -> Result<PurchaseOrderCenterFacts> {
    let order_id = PurchaseOrderId::new(order.base.id.clone());
    let (
        supplier_name,
        sales_order_no,
        owner_name,
        changes,
        (payable, return_refund_records),
        revision_bundle,
        submission_bundle,
    ) = tokio::try_join!(
        async { load_supplier_name(db, &order.supplier_id, &mut NoTransaction).await },
        async { load_sales_no(db, &order.sales_order_id, &mut NoTransaction).await },
        async { load_owner_name(db, &order, &mut NoTransaction).await },
        async { db.purchase_order().list_changes_by_order(&order_id, &mut NoTransaction).await },
        async { load_payable_and_refund_records(db, &order_id, &mut NoTransaction).await },
        async {
            load_revision_chain(db, order.stable.current_revision_id.as_deref(), &mut NoTransaction).await
        },
        async { load_submission_chain(db, order.current_submission_id.as_deref(), &mut NoTransaction).await },
    )?;
    Ok(PurchaseOrderCenterFacts {
        order: Some(order),
        supplier_name,
        sales_order_no,
        owner_name,
        current_revision: revision_bundle.0,
        revision_lines: revision_bundle.1,
        current_submission: submission_bundle.0,
        submission_lines: submission_bundle.1,
        allocations: revision_bundle.2,
        changes,
        payable,
        return_refund_records,
    })
}

// 读取采购详情关联事实时，事务内串行装配，复用调用方执行器保证读己写。
//
// 调用参数：
// * `order` - 已加载的采购单主表
//
// 返回全部当前指针事实；缺失以空值表达.
//
// MongoDB 查询或反序列化失败时返回错误.
async fn load_serial_facts(
    db: &Database,
    order: PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<PurchaseOrderCenterFacts> {
    let supplier_name = load_supplier_name(db, &order.supplier_id, executor).await?;
    let sales_order_no = load_sales_no(db, &order.sales_order_id, executor).await?;
    let owner_name = load_owner_name(db, &order, executor).await?;

    let (current_revision, revision_lines, allocations) =
        load_revision_chain(db, order.stable.current_revision_id.as_deref(), executor).await?;
    let (current_submission, submission_lines) =
        load_submission_chain(db, order.current_submission_id.as_deref(), executor).await?;

    let order_id = PurchaseOrderId::new(order.base.id.clone());
    let changes = db.purchase_order().list_changes_by_order(&order_id, executor).await?;
    let (payable, return_refund_records) = load_payable_and_refund_records(db, &order_id, executor).await?;

    Ok(PurchaseOrderCenterFacts {
        order: Some(order),
        supplier_name,
        sales_order_no,
        owner_name,
        current_revision,
        revision_lines,
        current_submission,
        submission_lines,
        allocations,
        changes,
        payable,
        return_refund_records,
    })
}

// 为采购详情关联事实取数时，读取采购单应付余额与全部关联供应商退款/留抵记录；沿用调用方执行器。
async fn load_payable_and_refund_records(
    db: &Database,
    order_id: &PurchaseOrderId,
    executor: &mut dyn Executor,
) -> Result<(Option<PurchasePayableFact>, Vec<PurchaseReturnRefundRecordView>)> {
    let returns = db.purchase_return_orders().find_by_purchase_order(order_id, executor).await?;
    let return_ids =
        returns.iter().map(|record| PurchaseReturnOrderId::new(&record.base.id)).collect::<Vec<_>>();
    let refunds = db.supplier_refunds().list_for_purchase(order_id, &return_ids, executor).await?;
    let pending: Vec<SupplierRefund> =
        refunds.iter().filter(|row| row.status == SupplierRefundStatus::InApproval).cloned().collect();
    let return_refund_records = map_return_refund_records(refunds);

    let Some(account) = db.payable_accounts().find_by_purchase_order(order_id, executor).await? else {
        return Ok((None, return_refund_records));
    };
    let available = if account.over_settled_total > Amount::zero() {
        SupplierRefund::available_over_settled(account.over_settled_total, &pending, None)
    } else {
        Amount::zero()
    };
    Ok((
        Some(PurchasePayableFact {
            id: account.base.id,
            status: account.stable.status,
            open_total: account.open_total,
            settled_total: account.settled_total,
            over_settled_total: account.over_settled_total,
            return_refund_available_total: available,
            invoiced_total: account.invoiced_total,
            over_invoiced_total: account.over_invoiced_total,
        }),
        return_refund_records,
    ))
}

pub(crate) fn map_return_refund_records(
    mut rows: Vec<SupplierRefund>,
) -> Vec<PurchaseReturnRefundRecordView> {
    rows.sort_by(|left, right| {
        right.base.created_at.cmp(&left.base.created_at).then_with(|| right.base.id.cmp(&left.base.id))
    });
    rows.into_iter()
        .map(|row| PurchaseReturnRefundRecordView {
            id: row.base.id,
            refund_no: row.refund_no,
            supplier_payment_id: row.original_payment_id.map(|id| id.to_string()).unwrap_or_default(),
            amount: row.amount,
            settlement_mode: match row.settlement_method {
                SupplierSettlementMethod::CashRefund => "CASH_REFUND".to_string(),
                SupplierSettlementMethod::SupplierCredit => "SUPPLIER_CREDIT".to_string(),
            },
            status: match row.status {
                SupplierRefundStatus::Draft => "draft".to_string(),
                SupplierRefundStatus::InApproval => "in_approval".to_string(),
                SupplierRefundStatus::Rejected => "rejected".to_string(),
                SupplierRefundStatus::Posted => "posted".to_string(),
                SupplierRefundStatus::Reversed => "reversed".to_string(),
            },
            created_at: Instant::try_from_unix_secs(i64::try_from(row.base.created_at).unwrap_or(0))
                .unwrap_or_else(|_| Instant::from_unix_secs(0)),
        })
        .collect()
}

// 为采购详情关联事实取数时，读取供应商法定名称，沿用调用方执行器。
//
// 调用参数：
// * `supplier_id` - 供应商账号主键
//
// 返回当前法定名称；缺失时返回 `None`.
//
// MongoDB 查询或反序列化失败时返回错误.
async fn load_supplier_name(
    db: &Database,
    supplier_id: &SupplierAccountId,
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    let references =
        db.supplier().supplier_party_ids_by_account_ids(slice::from_ref(supplier_id), executor).await?;
    let mut names = db.party().current_legal_names_by_refs(references, executor).await?;
    Ok(names.remove(supplier_id.as_ref()))
}

// 为采购详情关联事实取数时，读取来源销售单号，沿用调用方执行器。
//
// 调用参数：
// * `sales_id` - 来源销售单主键
//
// 返回业务单号；缺失时返回 `None`，由 Service 报完整性错误.
//
// MongoDB 查询或反序列化失败时返回错误.
async fn load_sales_no(
    db: &Database,
    sales_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    let orders = db.sales_orders().find_orders_by_ids(slice::from_ref(sales_id), executor).await?;
    Ok(orders.into_iter().find(|item| item.base.id == sales_id.as_ref()).map(|item| item.order_no))
}

// 为采购详情关联事实取数时，读取版本链，链内串行并沿用调用方执行器。
//
// 调用参数：
// * `revision_id` - 当前生效版本指针；为空时返回空链
//
// 返回版本头、版本行与销售分配.
//
// MongoDB 查询或反序列化失败时返回错误.
async fn load_revision_chain(
    db: &Database,
    revision_id: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<(Option<PurchaseOrderRevision>, Vec<PurchaseOrderRevisionLine>, Vec<PurchaseLineSalesAllocation>)>
{
    let Some(revision_id) = revision_id else {
        return Ok((None, Vec::new(), Vec::new()));
    };
    let current_revision = db.purchase_order_revisions().find_by_id(revision_id, executor).await?;
    let Some(revision) = current_revision else {
        return Ok((None, Vec::new(), Vec::new()));
    };
    let lines = db
        .purchase_order()
        .list_revision_lines(&PurchaseOrderRevisionId::new(revision.base.id.clone()), executor)
        .await?;
    let allocations = load_allocations(db, &lines, executor).await?;
    Ok((Some(revision), lines, allocations))
}

// 为采购详情关联事实取数时，读取提交链，链内串行并沿用调用方执行器。
//
// 调用参数：
// * `submission_id` - 当前提交指针；为空时返回空链
//
// 返回提交头与提交行.
//
// MongoDB 查询或反序列化失败时返回错误.
async fn load_submission_chain(
    db: &Database,
    submission_id: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<(Option<PurchaseOrderSubmission>, Vec<PurchaseOrderSubmissionLine>)> {
    let Some(submission_id) = submission_id else {
        return Ok((None, Vec::new()));
    };
    let current_submission = db.purchase_order_submissions().find_by_id(submission_id, executor).await?;
    let Some(submission) = current_submission else {
        return Ok((None, Vec::new()));
    };
    let lines = db
        .purchase_order()
        .list_submission_lines(&PurchaseOrderSubmissionId::new(submission.base.id.clone()), executor)
        .await?;
    Ok((Some(submission), lines))
}

// 读取采购详情关联事实时，批量加载负责人展示名。
//
// 调用参数：
// * `order` - 已加载的采购单主表
// * `executor` - 数据访问执行器，由 Service 决定事务边界
//
// 结果：
// 返回负责人展示名；责任人缺失或空白时返回 `None`，由 Service 按实体校验
// 或约定回退解释。
//
// MongoDB 查询或反序列化失败时返回错误。
//
// 调用约束：
// 只查询账号集合，不做 RBAC 或跨聚合业务判断。
async fn load_owner_name(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    let Some(owner) = order.owner_user_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    let mut names = db.accounts().names_by_ids(slice::from_ref(&owner.to_string()), executor).await?;
    Ok(names.remove(owner))
}

// 读取采购详情关联事实时，批量加载生效版本销售分配。
//
// 调用参数：
// * `revision_lines` - 当前生效版本行
// * `executor` - 数据访问执行器，由 Service 决定事务边界
//
// 返回当前版本行关联的全部销售分配；无版本行时返回空集合。
//
// MongoDB 查询或反序列化失败时返回错误。
//
// 调用约束：
// 一次 `$in` 批量取回，不得出现逐行 N+1。
async fn load_allocations(
    db: &Database,
    revision_lines: &[PurchaseOrderRevisionLine],
    executor: &mut dyn Executor,
) -> Result<Vec<PurchaseLineSalesAllocation>> {
    let line_ids = revision_lines
        .iter()
        .map(|line| PurchaseOrderRevisionLineId::new(line.base.id.clone()))
        .collect::<Vec<_>>();
    if line_ids.is_empty() {
        return Ok(Vec::new());
    }
    db.purchase_line_sales_allocations().find_by_purchase_revision_line_ids(&line_ids, executor).await
}

#[cfg(test)]
mod tests {
    use super::PurchaseOrderCenterFacts;

    // 验证采购详情关联事实：空 Bundle 默认全部为空，由 Service 映射为缺失语义。
    #[test]
    fn default_bundle_is_empty() {
        let facts = PurchaseOrderCenterFacts::default();
        assert!(facts.order.is_none());
        assert!(facts.revision_lines.is_empty());
        assert!(facts.allocations.is_empty());
    }
}

#[cfg(test)]
mod isolation_tests {
    use erp_core::ids::{PurchaseOrderId, SalesOrderId, SupplierAccountId};
    use erp_procurement::entity::purchase_order::{
        FulfillmentResponsibility, PurchaseOrder, PurchaseOrderData, PurchaseOrderStatus, PurchaseType,
    };
    use erp_procurement::repository::PurchaseOrderExt;
    use persistence_core::{NoTransaction, Transactional};
    use test_support::{TestDb, require_mongo};

    use super::load_purchase_order_center_facts;
    use crate::test_indexes::ensure_indexes;

    // 处理采购详情关联事实时，生成最小采购单。
    fn order(id: &str, submission: Option<&str>, revision: Option<&str>) -> PurchaseOrder {
        let mut created = PurchaseOrder::new(
            PurchaseOrderId::new(id),
            PurchaseOrderData {
                business_org_unit_id: "org-procurement".to_string(),
                purchase_no: format!("PO-{id}"),
                sales_order_id: SalesOrderId::new("so-missing"),
                sales_order_revision_id: erp_core::ids::SalesOrderRevisionId::new("rev-1"),
                creation_basis_id: "basis-1".to_string(),
                supplier_id: SupplierAccountId::new("sup-missing"),
                purchase_type: PurchaseType::Physical,
                payment_term_code: "NET-30".to_string(),
                fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
                owner_user_id: "buyer-1".to_string(),
                target_warehouse_id: Some(erp_core::ids::WarehouseId::new("wh-1")),
            },
            "buyer-1",
            crate::purchase_center::test_support::payment_term_fact,
        )
        .expect("采购单构造失败");
        created.current_submission_id = submission.map(str::to_string);
        created.stable.current_revision_id = revision.map(str::to_string);
        created
    }

    // 验证采购详情关联事实：采购单不存在时返回空 Bundle，由 Service 映射为 NotFound。
    //
    // 调用参数：
    // 无，内部创建隔离库。
    //
    // 断言 `order` 为空且其余事实全部为空。
    //
    // 失败边界：
    // MongoDB 连接或事实加载失败时测试失败。
    //
    // 调用约束：
    // Exact 维度：缺失事实由 Service 校验，Repository 只负责读取整形。
    #[tokio::test]
    #[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
    async fn missing_order_returns_empty_bundle() {
        require_mongo!(async {
            let fixture = TestDb::new("proc_po_center_missing").await.expect("测试数据库创建失败");
            ensure_indexes(fixture.db()).await.expect("索引创建失败");
            let facts = load_purchase_order_center_facts(fixture.db(), "po-missing", &mut NoTransaction)
                .await
                .expect("事实加载失败");
            assert!(facts.order.is_none());
            assert!(facts.supplier_name.is_none());
            assert!(facts.sales_order_no.is_none());
            assert!(facts.current_revision.is_none());
            assert!(facts.revision_lines.is_empty());
            assert!(facts.current_submission.is_none());
            assert!(facts.submission_lines.is_empty());
            assert!(facts.allocations.is_empty());
            assert!(facts.changes.is_empty());
            assert!(facts.payable.is_none());
        });
    }

    // 验证采购详情关联事实：只沿当前指针读取，缺失关联以空值表达。
    //
    // 调用参数：
    // 无，内部创建隔离库并写入无关联的最小采购单。
    //
    // 断言主表存在且缺失关联为空，历史事实不进入结果。
    //
    // 失败边界：
    // MongoDB 连接、夹具写入或事实加载失败时测试失败。
    //
    // 调用约束：
    // 正式分配、应付摘要与变更历史缺失时为空集合或空值，不得失败。
    #[tokio::test]
    #[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
    async fn loads_order_with_missing_associations_as_empty() {
        require_mongo!(async {
            let fixture = TestDb::new("proc_po_center_minimal").await.expect("测试数据库创建失败");
            ensure_indexes(fixture.db()).await.expect("索引创建失败");
            fixture
                .db()
                .purchase_orders()
                .create(&order("po-1", None, None), &mut NoTransaction)
                .await
                .expect("采购单写入失败");
            let facts = load_purchase_order_center_facts(fixture.db(), "po-1", &mut NoTransaction)
                .await
                .expect("事实加载失败");
            assert!(facts.order.is_some());
            assert!(facts.supplier_name.is_none());
            assert!(facts.sales_order_no.is_none(), "缺失销售单以空值表达，由 Service 报完整性错误");
            assert!(facts.current_revision.is_none());
            assert!(facts.revision_lines.is_empty());
            assert!(facts.allocations.is_empty());
            assert!(facts.payable.is_none());
            assert!(facts.order.as_ref().expect("主表存在").stable.status == PurchaseOrderStatus::Draft);
        });
    }

    #[test]
    fn map_return_refund_records_sorts_descending_and_normalizes_wire_enums() {
        use std::str::FromStr;

        use erp_core::common::time::Instant;
        use erp_core::ids::{SupplierPaymentId, SupplierRefundId};
        use erp_core::money::Amount;
        use erp_returns::entity::returns::{
            SupplierRefund, SupplierRefundData, SupplierRefundStatus, SupplierSettlementMethod,
        };

        use super::map_return_refund_records;

        let make =
            |id: &str, created_at: u64, method: SupplierSettlementMethod, status: SupplierRefundStatus| {
                let mut row = SupplierRefund::new(
                    SupplierRefundId::new(id),
                    SupplierRefundData {
                        refund_no: format!("SRF-{id}"),
                        purchase_return_order_id: None,
                        supplier_id: SupplierAccountId::new("sup-1"),
                        original_payment_id: Some(SupplierPaymentId::new("pay-1")),
                        original_payable_entry_id: None,
                        reason_code: None,
                        reason_text: "退货退款".into(),
                        amount: Amount::from_str("42.50").unwrap(),
                        handled_by: "op-1".into(),
                        reviewed_by: "rev-1".into(),
                        occurred_at: Instant::from_unix_secs(100),
                        evidence_attachment_id: None,
                    },
                    "op-1",
                )
                .unwrap();
                row.base.created_at = created_at;
                row.settlement_method = method;
                row.status = status;
                row
            };

        let mapped = map_return_refund_records(vec![
            make("old", 100, SupplierSettlementMethod::CashRefund, SupplierRefundStatus::Posted),
            make("new", 200, SupplierSettlementMethod::SupplierCredit, SupplierRefundStatus::InApproval),
        ]);
        assert_eq!(mapped.len(), 2);
        assert_eq!(mapped[0].id, "new");
        assert_eq!(mapped[0].settlement_mode, "SUPPLIER_CREDIT");
        assert_eq!(mapped[0].status, "in_approval");
        assert_eq!(mapped[0].created_at, Instant::from_unix_secs(200));
        assert_eq!(mapped[1].id, "old");
        assert_eq!(mapped[1].settlement_mode, "CASH_REFUND");
        assert_eq!(mapped[1].status, "posted");
        assert_eq!(mapped[1].created_at, Instant::from_unix_secs(100));
    }

    // 验证采购详情关联事实：事务内调用复用调用方 session，读取自身未提交写入。
    //
    // 调用参数：
    // 无，内部创建隔离库。
    //
    // 断言事务内可读到同一 session 刚写入的采购单。
    //
    // 失败边界：
    // MongoDB 连接、事务或事实加载失败时测试失败。
    //
    // 调用约束：
    // 事务内重验必须复用调用方 executor，不得另开连接或独立事务。
    #[tokio::test]
    #[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
    async fn transaction_reads_own_writes_with_same_session() {
        require_mongo!(async {
            let fixture = TestDb::new("proc_po_center_txn").await.expect("测试数据库创建失败");
            ensure_indexes(fixture.db()).await.expect("索引创建失败");
            let db = fixture.db().clone();
            let client = db.client().clone();
            client
                .with_transaction::<_, (), persistence_core::Error>(move |executor| {
                    let db = db.clone();
                    Box::pin(async move {
                        db.purchase_orders().create(&order("po-txn", None, None), executor).await?;
                        let facts = load_purchase_order_center_facts(&db, "po-txn", executor).await?;
                        assert!(facts.order.is_some(), "事务内应能 read-your-writes");
                        Ok(())
                    })
                })
                .await
                .expect("事务内事实加载失败");
        });
    }
}

/// 采购中心消费的应付余额；账户不存在由外层 Option 表达。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchasePayableFact {
    /// 应付账户身份。
    pub id: String,
    /// 与核销金额在同一财务写入中更新的当前状态。
    pub status: PayableAccountStatus,
    /// 原应付账户未结余额。
    pub open_total: Amount,
    /// 原应付账户已付款分摊累计。
    pub settled_total: Amount,
    /// 应付账户超付待退金额。
    pub over_settled_total: Amount,
    /// 扣除审批中退款及留抵后仍可登记的超付余额。
    pub return_refund_available_total: Amount,
    /// 原应付账户已开票分摊累计。
    pub invoiced_total: Amount,
    /// 应付账户超收票待冲金额。
    pub over_invoiced_total: Amount,
}
