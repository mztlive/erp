//! 进项分配先按真实来源授权，页面与计数同口径，版本和金额独立游标读取。
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use erp_finance::dto::payable::PurchaseInvoiceAllocationListQuery;
use erp_finance::entity::payable::{PayableSourceType, PurchaseInvoiceAllocation};
use erp_finance::repository::PurchaseInvoiceAllocationFilter;
use erp_finance::repository::authorization::FundsRoot;
use erp_finance::repository::projections::allocation::{
    invoice_header_stages, page_projection, summary_projection,
};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, QueryFilter};
use serde::Deserialize;

use super::super::rows::{FundsSummaryView, build_summary, zero_amount};
use super::super::{FundsAuthorization, FundsLinkedCondition};
use super::invoice_sources::purchase_stages;
use super::invoice_summary::InvoiceShare;
use super::page_only_facet;
use crate::Result;

/// 一拍最终授权分配；第二拍只装载相同口径的完整轻量版本。
#[derive(Debug, Default, Deserialize)]
pub(in crate::finance::funds_scope) struct AllocationSnapshot {
    #[serde(default)]
    pub items: Vec<AllocationPageRow>,
    #[serde(default)]
    total: Vec<CountRow>,
    #[serde(default)]
    pub versions: Vec<AllocationVersion>,
    #[serde(default)]
    summary: Vec<InvoiceShare>,
}

/// 当前页原分配实体、已登记票号与已授权来源单号，不装载其它分配。
#[derive(Debug, Deserialize)]
pub(in crate::finance::funds_scope) struct AllocationPageRow {
    pub item: PurchaseInvoiceAllocation,
    pub invoice_no: Option<String>,
    pub source_document_no: Option<String>,
}

/// 最终授权口径的计数，空匹配保持零。
#[derive(Debug, Deserialize)]
struct CountRow {
    count: u64,
}

/// 当前分配与真实来源的完整身份版本，用于原分页指纹协议。
#[derive(Debug, Deserialize)]
pub(in crate::finance::funds_scope) struct AllocationVersion {
    pub id: String,
    pub version: u64,
    pub order: String,
    pub source_version: u64,
}

impl AllocationVersion {
    /// 组装进项发票分配时，保留原分配主键、分配版本、带类型来源关联键及来源版本哈希。
    ///
    /// # 参数
    /// * `fingerprint` - 调用方持有的指纹 hasher。
    ///
    /// # 返回
    /// 按既有协议把分配主键、版本、来源键和来源版本写入 `fingerprint`。
    pub fn hash_into(&self, fingerprint: &mut impl Hasher) {
        self.id.hash(fingerprint);
        self.version.hash(fingerprint);
        Some(self.order.as_str()).hash(fingerprint);
        self.source_version.hash(fingerprint);
    }
}

impl AllocationSnapshot {
    /// 核对进项发票分配边界时，最终已授权匹配超过原 9999 条保护时整体拒绝，禁止截断。
    ///
    /// # 返回
    /// 版本条数少于 10000 时成功。
    ///
    /// # 错误
    /// `versions` 达到 10000 条时返回校验错误，文案为收票查询超过上限。
    pub fn ensure_bounded(&self) -> Result<()> {
        if self.versions.len() >= 10_000 {
            return Err(crate::errors::input_invoice_query_limit());
        }
        Ok(())
    }

    /// 计算进项发票分配金额时，读取同一最终条件的数据库总数，空集合为零。
    ///
    /// # 返回
    /// 数据库最终授权条件的计数；计数分支为空时为零。
    pub fn total(&self) -> u64 {
        self.total.first().map_or(0, |row| row.count)
    }

    /// 汇总进项发票分配时，全部已授权分配沿原正反事实归并，结算来源无负责人时进入未分配分区。
    ///
    /// # 参数
    /// * `version` - 本次范围版本，写入汇总视图。
    ///
    /// # 返回
    /// 按原份额顺序归并的授权份额；结算来源没有负责人时进入未分配。整单金额为份额方向金额之和。
    pub fn summary(&self, version: &str) -> Result<FundsSummaryView> {
        let mut triples = Vec::new();
        let mut owners = HashMap::new();
        let mut total = zero_amount();
        for share in &self.summary {
            let signed = share.signed();
            triples.push((share.id.clone(), signed, Some(share.order.clone())));
            total = total.checked_add(signed);
            if let Some(owner) = &share.owner
                && (share.source_type != Some(PayableSourceType::PurchaseOrder) || !owner.trim().is_empty())
            {
                owners.insert(share.order.clone(), owner.clone());
            }
        }
        build_summary(&triples, &owners, Some(total), version, false)
    }
}

// 处理进项发票分配时，来源授权与人员筛选在页面、完整版本与汇总分支之前完成。
//
// 调用参数：
// * `db` - 进项分配集合所在数据库。
// * `query` - 已规范化的进项分配查询。
// * `authorization` - 已解析授权。
// * `condition` - 负责人、经办人与组织条件。
// * `materialize` - 为 true 时同时读取当前页和金额流。
//
// 最终授权分配页、计数和完整版本；`materialize` 为 false 时页与金额流为空。
//
// 聚合、解码失败，分页投影缺失，或版本达到 10000 条时拒绝。
pub(in crate::finance::funds_scope) async fn allocation_snapshot(
    db: &Database,
    query: &PurchaseInvoiceAllocationListQuery,
    authorization: &FundsAuthorization,
    condition: &FundsLinkedCondition,
    materialize: bool,
    executor: &mut dyn Executor,
) -> Result<AllocationSnapshot> {
    authorization.validate(executor).await?;
    let result: crate::Result<_> = async {
        let base = allocation_pipeline(query, authorization, condition);
        let mut pipeline = base.clone();
        let sort = doc! { "created_at": -1, "id": -1 };
        let projection = doc! { "_id": 0, "id": 1, "version": 1, "order": 1,
        "source_version": "$_source.version" };
        pipeline.extend([
            doc! { "$sort": sort.clone() },
            doc! { "$limit": 10000 },
            doc! { "$project": projection },
        ]);
        let versions = FundsRoot::InvoiceAllocation.project(db, pipeline, executor).await?;
        let mut snapshot = AllocationSnapshot { versions, ..Default::default() };
        snapshot.ensure_bounded()?;

        if materialize {
            let page = allocation_page(db, base.clone(), query, sort.clone(), executor).await?;
            snapshot.items = page.items;
            snapshot.total = page.total;

            let mut summary = base;
            summary.extend([
                doc! { "$sort": sort },
                doc! { "$limit": 10000 },
                doc! { "$project": summary_projection() },
            ]);
            snapshot.summary = FundsRoot::InvoiceAllocation.project(db, summary, executor).await?;
        }
        Ok(snapshot)
    }
    .await;

    let result = result?;
    authorization.validate(executor).await?;
    Ok(result)
}

// 处理进项发票分配时，最终授权后的页面和计数共用一个分支，完整版本与金额独立游标读取。
async fn allocation_page(
    db: &Database,
    mut pipeline: Vec<Document>,
    query: &PurchaseInvoiceAllocationListQuery,
    sort: Document,
    executor: &mut dyn Executor,
) -> Result<AllocationSnapshot> {
    pipeline.push(page_only_facet(query.paging.page, query.paging.page_size, sort, page_projection()));
    let mut result = FundsRoot::InvoiceAllocation.project(db, pipeline, executor).await?;
    result.pop().ok_or_else(crate::errors::allocation_page_projection_missing)
}

// 组装进项发票分配的聚合管道时，先定位子账再核对来源存在与实际范围，登记人仅是额外业务筛选。
fn allocation_pipeline(
    query: &PurchaseInvoiceAllocationListQuery,
    authorization: &FundsAuthorization,
    condition: &FundsLinkedCondition,
) -> Vec<Document> {
    let filter = PurchaseInvoiceAllocationFilter {
        payable_account_id: query.payable_account_id.clone(),
        ..Default::default()
    };
    let mut pipeline = vec![doc! { "$match": filter.to_doc() }];
    if let Some(ids) = &condition.operator_user_ids {
        pipeline.extend(invoice_header_stages());
        pipeline.push(doc! { "$match": { "_invoice.created_by": { "$in": ids } } });
    }

    pipeline.extend(authorization.guard_stages());
    pipeline.extend(purchase_stages(
        authorization,
        condition.owner_user_ids.as_deref(),
        condition.org_unit_ids.as_deref(),
    ));
    pipeline.push(doc! { "$match": { "source_exists": true, "matched": true } });

    if condition.operator_user_ids.is_none() {
        pipeline.extend(invoice_header_stages());
    }
    pipeline
}

#[cfg(test)]
mod tests {
    use std::collections::hash_map::DefaultHasher;

    use erp_finance::dto::payable::PurchaseInvoiceAllocationListParams;
    use erp_finance::repository::{PayableExt, ReceivableExt};

    use super::super::tests::authorization;
    use super::*;

    // 验证进项发票分配：指定收票经办人时先筛当前票头再查来源，无筛选仍保持缺失发票可返回空票号。
    #[test]
    fn allocation_operator_filter_precedes_source_lookup_only_when_requested() {
        let query = PurchaseInvoiceAllocationListParams::default().normalized().unwrap();
        let condition =
            FundsLinkedCondition { operator_user_ids: Some(vec!["registrar".into()]), ..Default::default() };
        let stages = allocation_pipeline(&query, &authorization(), &condition);
        assert_eq!(
            stages[1].get_document("$lookup").unwrap().get_str("from").unwrap(),
            <Database as ReceivableExt>::INVOICES
        );
        assert_eq!(stages[3], doc! { "$match": { "_invoice.created_by": { "$in": ["registrar"] } } });
        assert_eq!(
            stages[4 + authorization().guard_stages().len()]
                .get_document("$lookup")
                .unwrap()
                .get_str("from")
                .unwrap(),
            <Database as PayableExt>::PAYABLE_ACCOUNTS
        );

        let unrestricted = allocation_pipeline(&query, &authorization(), &FundsLinkedCondition::default());
        assert_eq!(
            unrestricted[1 + authorization().guard_stages().len()]
                .get_document("$lookup")
                .unwrap()
                .get_str("from")
                .unwrap(),
            <Database as PayableExt>::PAYABLE_ACCOUNTS
        );
        assert!(!unrestricted.iter().any(|stage| {
            stage.get_document("$match").is_ok_and(|condition| condition.contains_key("_invoice.created_by"))
        }));
    }

    // 验证进项发票分配：轻量材料保留旧 Option 来源键的哈希形态，并能检测非当前页责任交接。
    #[test]
    fn allocation_versions_keep_typed_source_and_detect_changes() {
        let mut row = AllocationVersion {
            id: "allocation".into(),
            version: 2,
            order: "supplier_settlement_statement:source".into(),
            source_version: 3,
        };
        let mut legacy = DefaultHasher::new();
        row.id.hash(&mut legacy);
        row.version.hash(&mut legacy);
        Some(row.order.clone()).hash(&mut legacy);
        row.source_version.hash(&mut legacy);

        let mut actual = DefaultHasher::new();
        row.hash_into(&mut actual);
        assert_eq!(actual.finish(), legacy.finish());

        row.source_version += 1;
        let mut changed = DefaultHasher::new();
        row.hash_into(&mut changed);
        assert_ne!(changed.finish(), actual.finish());
    }

    // 验证进项发票分配：空页面仍保留数据库总数和完整金额流，尾页不能把汇总归零。
    #[test]
    fn empty_page_retains_total_and_signed_summary() {
        let snapshot: AllocationSnapshot = serde_json::from_value(serde_json::json!({
            "items":[], "total":[{"count":2}], "versions":[], "summary":[
                {"id":"one","order":"po","owner":"buyer","allocated_gross_amount":"80","allocation_action":"apply"},
                {"id":"two","order":"po","owner":"buyer","allocated_gross_amount":"20","allocation_action":"reverse"}
            ]
        })).unwrap();
        assert_eq!(snapshot.total(), 2);
        let summary = snapshot.summary("version").unwrap();
        assert_eq!(summary.whole_total, Some("60".parse().unwrap()));
        assert_eq!(summary.grouped[0].visible_share, "60".parse().unwrap());
    }
}
