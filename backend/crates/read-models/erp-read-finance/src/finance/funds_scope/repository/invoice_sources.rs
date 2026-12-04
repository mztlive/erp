//! 发票分配只关联一次当前子账和真实来源，保留存在性与范围资格。
use erp_finance::repository::projections::invoice_sources::{payable_stages, receivable_stages};
use mongodb::bson::{Bson, Document, doc};

use super::super::{FundsAuthorization, FundsLinkedCondition};

// 组装发票分配来源的聚合管道时，销项分配沿应收子账读取当前销售责任，业务条件仅收窄已授权份额。
//
// 调用参数：
// * `authorization` - 已解析销售授权。
// * `condition` - 负责人与组织筛选。
//
// 销售来源存在性与授权份额匹配管道。
pub(super) fn sales_stages(
    authorization: &FundsAuthorization,
    condition: &FundsLinkedCondition,
) -> Vec<Document> {
    let mut stages = receivable_stages();
    stages.extend(authorization.sales_lookup("$_account.sales_order_id".into(), "_source", None));

    stages.push(doc! { "$set": { "order": "$_account.sales_order_id",
        "source_exists": { "$eq": [{ "$type": "$_source" }, "object"] },
        "matched": matched_expression(condition.owner_user_ids.as_deref(), condition.org_unit_ids.as_deref()),
    } });
    stages
}

// 组装发票分配来源的聚合管道时，进项分配严格区分采购和结算来源，同主键不得跨来源串权。
//
// 调用参数：
// * `authorization` - 已解析采购与结算授权。
// * `owners` - 负责人精确条件；`None` 表示不筛选。
// * `organizations` - 组织精确条件；`None` 表示不筛选。
//
// 区分实际来源类型的存在性与授权份额匹配管道。
pub(super) fn purchase_stages(
    authorization: &FundsAuthorization,
    owners: Option<&[String]>,
    organizations: Option<&[String]>,
) -> Vec<Document> {
    let mut stages = payable_stages();
    stages.extend(purchase_source_stages(authorization));

    stages.push(doc! { "$set": {
        "_source": { "$cond": [{ "$eq": ["$_account.source_type", "purchase_order"] },
            "$_purchase", "$_settlement"] },
        "_source_allowed": { "$cond": [{ "$eq": ["$_account.source_type", "purchase_order"] },
            "$_purchase_allowed", "$_settlement_allowed"] },
        "order": { "$cond": [{ "$eq": ["$_account.source_type", "supplier_settlement"] },
            { "$concat": ["supplier_settlement_statement:", "$_account.source_document_id"] },
            "$_account.source_document_id"] },
    } });
    stages.push(doc! { "$set": {
        "source_exists": { "$eq": [{ "$type": "$_source" }, "object"] },
        "matched": matched_expression(owners, organizations),
    } });
    stages
}

// 组装发票分配来源的聚合管道时，两个来源分别使用已经证明的领域范围，错误类型不会命中任一集合。
fn purchase_source_stages(authorization: &FundsAuthorization) -> Vec<Document> {
    let mut stages = authorization.purchase_lookup(typed_reference("purchase_order"), "_purchase", None);
    stages.extend(authorization.settlement_lookup(
        typed_reference("supplier_settlement"),
        "_settlement",
        None,
    ));
    stages
}

// 处理发票分配来源时，来源类型参与引用表达式；同 ID 的另一来源不得补齐损坏引用。
fn typed_reference(source_type: &str) -> Bson {
    Bson::Document(doc! { "$cond": [
        { "$eq": ["$_account.source_type", source_type] }, "$_account.source_document_id", Bson::Null,
    ] })
}

// 应用发票分配来源筛选时，已授权来源再与负责人和组织求交，缺失事实始终失败关闭。
fn matched_expression(owners: Option<&[String]>, organizations: Option<&[String]>) -> Document {
    let mut conditions = vec![
        Bson::String("$_source_allowed".into()),
        Bson::Document(doc! { "$eq": [{ "$type": "$_source" }, "object"] }),
    ];
    if let Some(ids) = owners {
        conditions.push(Bson::Document(doc! { "$in": ["$_source.owner_user_id", ids] }));
    }
    if let Some(ids) = organizations {
        conditions.push(Bson::Document(doc! { "$in": ["$_source.business_org_unit_id", ids] }));
    }
    doc! { "$and": conditions }
}
