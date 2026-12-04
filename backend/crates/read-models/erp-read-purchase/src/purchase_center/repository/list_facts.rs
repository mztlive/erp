//! 采购单列表投影批量事实（PROC-R05）。
//!
//! 分页投影仍由 [`PurchaseOrderFilter`] 承担过滤、软删除、稳定排序与总数语义；
//! 本模块在同一调用方 executor 下一次批量返回列表行所需的全部关联事实：
//! 供应商当前法定名称、来源销售单业务单号、销售负责人与客户名称、采购负责人展示名、
//! 当前提交/版本表头与财务核销状态。
//! 指针选择、缺失校验、金额格式化与 View 回退由 Service 负责；本模块只做
//! 持久化读取，查询次数与页大小无关，不得出现逐行 N+1。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{
    CustomerAccountId, PurchaseOrderId, PurchaseOrderRevisionId, PurchaseOrderSubmissionId, SalesOrderId,
    SupplierAccountId,
};
use erp_core::money::Amount;
use erp_customer::CustomerExt;
use erp_customer::repository::prelude::*;
use erp_finance::entity::payable::PayableAccountStatus;
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_identity::AccessControlExt;
use erp_identity::repository::prelude::*;
use erp_party::PartyExt;
use erp_procurement::entity::purchase_order::{PurchaseOrderRevision, PurchaseOrderSubmission};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_procurement::repository::purchase_order::scope::PurchaseReadScope;
use erp_procurement::repository::purchase_order::{PurchaseOrderFilter, PurchaseOrderRow};
use erp_sales::entity::sales_order::SalesOrder;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_supplier::SupplierExt;
use erp_supplier::repository::prelude::*;
use mongodb::Database;
use persistence_core::{Executor, PageResult, Result};

/// 采购单列表关联事实。
///
/// 所有映射均以持久化原值返回；缺失键表示关联不存在，由 Service 按
/// 完整性错误或约定回退解释，本层不做业务回退。
#[derive(Debug, Clone, Default)]
pub struct PurchaseOrderListFacts {
    /// 当前页采购单 ID 到财务应付子账状态；付款核销与冲正同步维护。
    pub payment_statuses: HashMap<String, PayableAccountStatus>,
    /// 当前页采购单 ID 到应付子账超付待退总额。
    pub payable_over_settled_totals: HashMap<String, Amount>,
    /// 当前页采购单 ID 到应付子账超收票待冲总额。
    pub payable_over_invoiced_totals: HashMap<String, Amount>,
    /// 供应商账号 ID 到当前法定名称的映射。
    pub supplier_names: HashMap<String, String>,
    /// 来源销售单 ID 到业务单号的映射。
    pub sales_order_nos: HashMap<String, String>,
    /// 来源销售单 ID 到负责销售账号 ID 的映射。
    pub sales_order_owner_ids: HashMap<String, String>,
    /// 来源销售单 ID 到客户账号 ID 的映射。
    pub sales_order_customer_ids: HashMap<String, String>,
    /// 客户账号 ID 到当前法定名称的映射。
    pub customer_names: HashMap<String, String>,
    /// 账号 ID 到展示名的映射（涵盖当前页采购负责人与来源销售单负责销售）。
    pub owner_names: HashMap<String, String>,
    /// 当前指针命中的采购提交头。
    pub submissions: HashMap<String, PurchaseOrderSubmission>,
    /// 当前指针命中的采购生效版本头。
    pub revisions: HashMap<String, PurchaseOrderRevision>,
}

/// 读取采购列表关联事实时，批量加载采购单列表页与关联事实。
///
/// # 参数
/// * `filter` - 采购单列表筛选与分页条件
/// * `scope` - 已证明的对象范围，必须与筛选求交
/// * `executor` - 数据访问执行器，由 Service 决定事务边界；事务内重验必须复用调用方 executor
///
/// # 返回
/// 返回当前页投影行、总数与同一 executor 下批量取回的关联事实；关联缺失以
/// 缺键形式表达，由 Service 按完整性错误或约定回退解释。
///
/// # 错误
/// MongoDB 查询、计数或反序列化失败时返回错误；不负责缺失校验，软删除已由
/// 基类查询过滤。
///
/// # 约束
/// 查询次数与页大小无关：列表分页、供应商名称、销售单、客户及主体名称、账号姓名、
/// 当前提交与当前版本及财务应付子账各一次批量读取，不得出现逐行 N+1。提交指针只查提交集合、
/// 版本指针只查版本集合，两种命名空间不得交叉；历史提交与历史版本不进入结果；分页
/// 过滤、稳定排序与总数语义与 [`PurchaseOrderFilter`] 完全一致。
/// 授权条件由调用方传入，本层不得按登录用户推断权限。
pub async fn load_purchase_order_list_page(
    db: &Database,
    filter: &PurchaseOrderFilter,
    scope: &PurchaseReadScope,
    executor: &mut dyn Executor,
) -> Result<(PageResult<PurchaseOrderRow>, PurchaseOrderListFacts)> {
    let page = db.purchase_orders().search_purchase_orders(filter, scope, executor).await?;
    if page.items.is_empty() {
        return Ok((page, PurchaseOrderListFacts::default()));
    }

    let supplier_ids = unique_supplier_ids(&page);
    let (payment_statuses, payable_over_settled_totals, payable_over_invoiced_totals) =
        current_payable_list_facts(db, &page, executor).await?;
    let references = db.supplier().supplier_party_ids_by_account_ids(&supplier_ids, executor).await?;
    let supplier_names = db.party().current_legal_names_by_refs(references, executor).await?;

    let sales_ids = unique_sales_ids(&page);
    let sales_orders = db.sales_orders().find_orders_by_ids(&sales_ids, executor).await?;
    let mut sales_order_nos = HashMap::with_capacity(sales_orders.len());
    let mut sales_order_owner_ids = HashMap::with_capacity(sales_orders.len());
    let mut sales_order_customer_ids = HashMap::with_capacity(sales_orders.len());
    for order in &sales_orders {
        sales_order_nos.insert(order.base.id.clone(), order.order_no.clone());
        sales_order_owner_ids.insert(order.base.id.clone(), order.sales_owner_user_id.clone());
        sales_order_customer_ids.insert(order.base.id.clone(), order.customer_id.to_string());
    }
    let customer_ids = unique_customer_ids(&sales_orders);
    let customer_names = current_customer_names_by_account_ids(db, &customer_ids, executor).await?;

    let account_ids = unique_account_ids(&page, sales_order_owner_ids.values().map(String::as_str));
    let owner_names = db.accounts().names_by_ids(&account_ids, executor).await?;

    let (submission_keys, revision_keys) = split_pointer_ids(&page);
    let submission_ids =
        submission_keys.iter().cloned().map(PurchaseOrderSubmissionId::new).collect::<Vec<_>>();
    let submissions = db
        .purchase_order()
        .find_submissions_by_ids(&submission_ids, executor)
        .await?
        .into_iter()
        .map(|submission| (submission.base.id.clone(), submission))
        .collect::<HashMap<_, _>>();

    let revision_ids = revision_keys.iter().cloned().map(PurchaseOrderRevisionId::new).collect::<Vec<_>>();
    let revisions = db
        .purchase_order()
        .find_revisions_by_ids(&revision_ids, executor)
        .await?
        .into_iter()
        .map(|revision| (revision.base.id.clone(), revision))
        .collect::<HashMap<_, _>>();

    Ok((
        page,
        PurchaseOrderListFacts {
            payment_statuses,
            payable_over_settled_totals,
            payable_over_invoiced_totals,
            supplier_names,
            sales_order_nos,
            sales_order_owner_ids,
            sales_order_customer_ids,
            customer_names,
            owner_names,
            submissions,
            revisions,
        },
    ))
}

// 依据客户账号批量解析现行主体法定名称；缺失客户、主体或当前修订的账号省略。
async fn current_customer_names_by_account_ids(
    db: &Database,
    customer_ids: &[CustomerAccountId],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, String>> {
    if customer_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let accounts = db.customer_accounts().find_accounts_by_ids(customer_ids, executor).await?;
    let party_ids = application_core::dedup_ordered(accounts.iter().map(|account| account.party_id.clone()));
    let party_names = db.party().current_legal_names_by_party_ids(&party_ids, executor).await?;
    Ok(accounts
        .into_iter()
        .filter_map(|account| {
            party_names
                .get(account.party_id.as_ref())
                .cloned()
                .map(|legal_name| (account.base.id, legal_name))
        })
        .collect())
}

type PayableListFactMaps =
    (HashMap<String, PayableAccountStatus>, HashMap<String, Amount>, HashMap<String, Amount>);

// 依据当前授权页批量读取财务核销状态与超付/超收票总额，查询次数与页大小无关。
async fn current_payable_list_facts(
    db: &Database,
    page: &PageResult<PurchaseOrderRow>,
    executor: &mut dyn Executor,
) -> Result<PayableListFactMaps> {
    let order_ids: Vec<PurchaseOrderId> = page.items.iter().map(|row| row.id.clone().into()).collect();
    let accounts = db.payable_accounts().find_by_purchase_orders(&order_ids, executor).await?;
    let mut statuses = HashMap::with_capacity(accounts.len());
    let mut over_settled = HashMap::with_capacity(accounts.len());
    let mut over_invoiced = HashMap::with_capacity(accounts.len());
    for account in accounts {
        let po_id = account.source_document_id;
        statuses.insert(po_id.clone(), account.stable.status);
        over_settled.insert(po_id.clone(), account.over_settled_total);
        over_invoiced.insert(po_id, account.over_invoiced_total);
    }
    Ok((statuses, over_settled, over_invoiced))
}

// 定位采购列表关联事实关联时，提取当前页采购负责人与来源销售单负责销售的去重账号 ID。
//
// 调用参数：
// * `page` - 当前页投影行与总数
// * `sales_owner_ids` - 来源销售单负责销售账号 ID
//
// 返回去重、去空白后的账号 ID；空集合表示无需查询。
//
// 调用约束：
// 去重只用于缩小 `$in` 范围，不改变任何业务语义；空白与缺失由 Service 回退。
fn unique_account_ids<'a>(
    page: &'a PageResult<PurchaseOrderRow>,
    sales_owner_ids: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    application_core::dedup_trimmed_nonempty(
        page.items.iter().filter_map(|row| row.owner_user_id.as_deref()).chain(sales_owner_ids),
    )
}

// 定位采购列表关联事实关联时，提取来源销售单去重后的客户账号 ID。
fn unique_customer_ids(sales_orders: &[SalesOrder]) -> Vec<CustomerAccountId> {
    application_core::dedup_ordered(sales_orders.iter().map(|order| order.customer_id.clone()))
}

// 定位采购列表关联事实关联时，提取列表页去重后的供应商账号 ID。
//
// 调用参数：
// * `page` - 当前页投影行与总数
//
// 返回按首次出现顺序去重后的供应商 ID；空页返回空集合。
//
// 调用约束：
// 去重只用于缩小 `$in` 范围，不改变任何业务语义。
fn unique_supplier_ids(page: &PageResult<PurchaseOrderRow>) -> Vec<SupplierAccountId> {
    application_core::dedup_ordered(page.items.iter().map(|row| row.supplier_id.clone()))
}

// 定位采购列表关联事实关联时，提取列表页去重后的来源销售单 ID。
//
// 调用参数：
// * `page` - 当前页投影行与总数
//
// 返回按首次出现顺序去重后的销售单 ID；空页返回空集合。
//
// 调用约束：
// 去重只用于缩小 `$in` 范围，不改变过滤、排序与总数语义。
fn unique_sales_ids(page: &PageResult<PurchaseOrderRow>) -> Vec<SalesOrderId> {
    application_core::dedup_ordered(page.items.iter().map(|row| row.sales_order_id.clone()))
}

// 定位采购列表关联事实关联时，按命名空间拆分列表行当前内容指针。
//
// 调用参数：
// * `page` - 当前页投影行与总数
//
// 结果：
// 返回 `(提交指针, 版本指针)`：有当前提交的行进入提交集合，否则有当前版本
// 的行进入版本集合；两者互斥，同一 ID 不得同时进入两个集合。
//
// 调用约束：
// 提交指针只用于提交集合查询，版本指针只用于版本集合查询，不得交叉；
// 历史提交与历史版本不进入集合，缺失指针由 Service 回退零值。
fn split_pointer_ids(page: &PageResult<PurchaseOrderRow>) -> (Vec<String>, Vec<String>) {
    let mut submissions = Vec::new();
    let mut revisions = Vec::new();
    let mut seen_submissions = HashSet::new();
    let mut seen_revisions = HashSet::new();
    for row in &page.items {
        if let Some(pointer) = row.current_submission_id.clone() {
            if seen_submissions.insert(pointer.clone()) {
                submissions.push(pointer);
            }
        } else if let Some(pointer) = row.current_revision_id.clone()
            && seen_revisions.insert(pointer.clone())
        {
            revisions.push(pointer);
        }
    }
    (submissions, revisions)
}

// 读取采购列表关联事实时，在采购分页前解析来源销售单号和供应商名称命中的稳定身份。
//
// 调用参数：
// * `keyword` - 列表查询关键词
//
// 返回销售单和供应商身份集合；无关键词时不查询。
//
// 任一拥有领域查询失败时返回仓储错误。
//
// 调用约束：
// 外域名称只由拥有领域读取，不在采购仓储内查询销售或主体集合。
pub(crate) async fn keyword_reference_ids(
    db: &Database,
    keyword: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<(Vec<SalesOrderId>, Vec<SupplierAccountId>)> {
    use erp_party::PartyExt;

    let Some(keyword) = keyword.filter(|value| !value.trim().is_empty()) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let sales_ids = db.sales_orders().matching_ids_by_number(keyword, executor).await?;
    let party_ids = db.party().matching_current_party_ids_by_name(keyword, executor).await?;
    let supplier_ids = db.supplier_accounts().matching_ids_by_parties(&party_ids, executor).await?;
    Ok((sales_ids, supplier_ids))
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{CustomerAccountId, PartyId, SalesOrderId, SupplierAccountId};
    use erp_procurement::entity::purchase_order::{
        ProgressStatus, PurchaseOrderStatus, PurchaseReviewStatus, PurchaseType,
    };
    use erp_sales::entity::sales_order::{BusinessType, OriginSystem, SalesOrder, SalesOrderData};
    use persistence_core::PageResult;

    use super::{
        split_pointer_ids, unique_account_ids, unique_customer_ids, unique_sales_ids, unique_supplier_ids,
    };

    // 装配采购列表关联事实展示时，生成最小列表行。
    fn row(
        id: &str,
        sales_order_id: &str,
        supplier_id: &str,
        owner: Option<&str>,
        submission: Option<&str>,
        revision: Option<&str>,
    ) -> erp_procurement::repository::purchase_order::PurchaseOrderRow {
        erp_procurement::repository::purchase_order::PurchaseOrderRow {
            id: id.to_string(),
            purchase_no: format!("PO-{id}"),
            sales_order_id: SalesOrderId::new(sales_order_id),
            supplier_id: SupplierAccountId::new(supplier_id),
            purchase_type: PurchaseType::Physical,
            fulfillment_responsibility:
                erp_procurement::entity::purchase_order::FulfillmentResponsibility::Warehouse,
            payment_term_code: "NET-30".to_string(),
            created_by: "buyer-1".to_string(),
            owner_user_id: owner.map(str::to_string),
            status: PurchaseOrderStatus::Draft,
            review_status: PurchaseReviewStatus::Pending,
            payment_progress: ProgressStatus::None,
            invoice_progress: ProgressStatus::None,
            fulfillment_progress: ProgressStatus::None,
            current_submission_id: submission.map(str::to_string),
            current_revision_id: revision.map(str::to_string),
            version: 0,
            created_at: 1_800_000_000,
        }
    }

    // 验证采购列表关联事实：负责人与销售账号合并去重，忽略空白与重复输入。
    #[test]
    fn account_ids_merge_and_dedup_skipping_blank() {
        let page = PageResult {
            items: vec![
                row("po-1", "so-1", "sup-1", Some(" buyer-1 "), Some("sub-1"), None),
                row("po-2", "so-1", "sup-1", Some("buyer-1"), None, Some("rev-1")),
                row("po-3", "so-2", "sup-2", Some("   "), None, None),
                row("po-4", "so-2", "sup-2", None, None, None),
            ],
            total: 4,
        };
        assert_eq!(
            unique_account_ids(&page, [" seller-1 ", "buyer-1", "  ", "seller-2"]),
            vec!["buyer-1".to_string(), "seller-1".to_string(), "seller-2".to_string()]
        );
    }

    // 验证采购列表关联事实：来源销售单客户账号按首次出现顺序去重。
    #[test]
    fn sales_customer_ids_dedup() {
        let make_order = |order_no: &str, customer_id: &str| {
            SalesOrder::new(
                SalesOrderId::new(format!("so-{order_no}")),
                SalesOrderData {
                    business_org_unit_id: "org-1".to_string(),
                    sales_owner_user_id: "seller-1".to_string(),
                    order_no: order_no.to_string(),
                    business_type: BusinessType::GoodsService,
                    origin_system: OriginSystem::Erp,
                    source_identity_id: None,
                    customer_id: CustomerAccountId::new(customer_id),
                    contract_id: None,
                    settlement_party_id: PartyId::new("party-1"),
                    source_status_code: None,
                },
                "seller-1",
            )
            .unwrap()
        };
        let orders =
            vec![make_order("SO-1", "cust-1"), make_order("SO-2", "cust-2"), make_order("SO-3", "cust-1")];
        assert_eq!(
            unique_customer_ids(&orders).iter().map(ToString::to_string).collect::<Vec<_>>(),
            vec!["cust-1".to_string(), "cust-2".to_string()]
        );
    }

    // 验证采购列表关联事实：提交与版本指针按命名空间拆分且各自去重。
    #[test]
    fn pointer_ids_split_by_kind_and_dedup() {
        let page = PageResult {
            items: vec![
                row("po-1", "so-1", "sup-1", None, Some("sub-1"), Some("rev-1")),
                row("po-2", "so-1", "sup-1", None, Some("sub-1"), None),
                row("po-3", "so-1", "sup-1", None, None, Some("rev-2")),
                row("po-4", "so-1", "sup-1", None, None, Some("rev-2")),
                row("po-5", "so-1", "sup-1", None, None, None),
            ],
            total: 5,
        };
        assert_eq!(split_pointer_ids(&page), (vec!["sub-1".to_string()], vec!["rev-2".to_string()]));
    }

    // 验证采购列表关联事实：供应商与销售单 ID 去重保持首次顺序。
    #[test]
    fn supplier_and_sales_ids_dedup() {
        let page = PageResult {
            items: vec![
                row("po-1", "so-1", "sup-1", None, None, None),
                row("po-2", "so-1", "sup-2", None, None, None),
                row("po-3", "so-2", "sup-1", None, None, None),
            ],
            total: 3,
        };
        assert_eq!(
            unique_supplier_ids(&page).iter().map(ToString::to_string).collect::<Vec<_>>(),
            vec!["sup-1".to_string(), "sup-2".to_string()]
        );
        assert_eq!(
            unique_sales_ids(&page).iter().map(ToString::to_string).collect::<Vec<_>>(),
            vec!["so-1".to_string(), "so-2".to_string()]
        );
    }
}
