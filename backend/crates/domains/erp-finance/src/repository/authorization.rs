//! 固定资金查询根、真实来源关系及数据库内关联投影。
mod whole;

mod facts;
use std::collections::BTreeMap;
use std::sync::Arc;

use erp_identity::entity::authorization::{
    AccessContext, AccessFact, FactKind, QueryModel, QueryModelKey, QueryOutput, RelationKey,
};
use erp_identity::ports::{QueryFragment, RelationMapping};
use erp_identity::{AccessMapping, Result};
pub use facts::{FinancialSourceFacts, financial_source_facts};
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};

use super::{CostExt, PayableExt, PurchasePaymentRequestExt, ReceivableExt};

/// 同一个固定根连接销售、采购与结算来源，不由请求选择政策。
pub struct FundsMapping {
    model: QueryModel,
    sources: BTreeMap<RelationKey, Arc<dyn AccessMapping>>,
    stages: Vec<Document>,
    assigned_task: fn(&AccessContext) -> Result<QueryFragment>,
}
impl FundsMapping {
    /// 初始化固定资金根和它全部可能的来源，供财务来源范围使用。
    ///
    /// # 参数
    /// resource 为已登记的资金资源。
    ///
    /// # 返回
    /// 只在数据库内准备完整关系的固定映射。
    ///
    /// # 错误
    /// 未支持的资源或映射描述非法时拒绝。
    pub fn new(
        resource: &str,
        sales: Arc<dyn AccessMapping>,
        purchase: Arc<dyn AccessMapping>,
        settlement: Arc<dyn AccessMapping>,
        assigned_task: fn(&AccessContext) -> Result<QueryFragment>,
    ) -> Result<Self> {
        let model = query_model(resource)?;
        let mut sources = BTreeMap::new();
        for (key, resource, mapping) in [
            ("sales_source", "sales_order", sales),
            ("purchase_source", "purchase_order", purchase),
            ("settlement_source", "supplier_settlement_statement", settlement),
        ] {
            if mapping.model().resource != resource {
                return Err(crate::query_errors::funds_source_resource_mismatch());
            }
            sources.insert(RelationKey::parse(key)?, mapping);
        }
        Ok(Self {
            model,
            sources,
            assigned_task,
            stages: source_projection(if resource == "cost_allocation" { "cost_entry" } else { resource })?,
        })
    }
}
impl AccessMapping for FundsMapping {
    fn model(&self) -> &QueryModel {
        &self.model
    }
    fn relations(&self) -> BTreeMap<RelationKey, Arc<dyn AccessMapping>> {
        self.sources.clone()
    }
    fn stages(&self) -> Vec<Document> {
        self.stages.clone()
    }
    fn key(&self, _: &AccessContext) -> Result<Bson> {
        Ok("$id".into())
    }
    fn records(&self, _: &AccessContext) -> Result<QueryFragment> {
        Ok(QueryFragment::Match(doc! { "deleted_at": 0, "__funds_sources_valid": true }))
    }
    fn predicate(&self, fact: &AccessFact, context: &AccessContext) -> Result<QueryFragment> {
        if self.model.resource == "purchase_payment_request" && fact == &AccessFact::AssignedTo {
            return (self.assigned_task)(context);
        }
        Err(crate::query_errors::funds_root_fact_unsupported())
    }
    fn relation(&self, key: &RelationKey, _: &AccessContext) -> Result<RelationMapping> {
        let mapping = self.sources.get(key).ok_or_else(crate::query_errors::funds_source_relation_unknown)?;
        let field = match key.as_str() {
            "sales_source" => "__funds_sales_ids",
            "purchase_source" => "__funds_purchase_ids",
            "settlement_source" => "__funds_settlement_ids",
            _ => return Err(crate::query_errors::funds_source_unknown()),
        };
        Ok(RelationMapping { expected_ids: format!("${field}").into(), mapping: mapping.clone() })
    }
}

fn query_model(resource: &str) -> Result<QueryModel> {
    let collection = FundsRoot::for_model(resource)?.collection();
    let model = QueryModel {
        key: QueryModelKey::parse(format!("funds_{resource}"))?,
        resource: resource.into(),
        collection: collection.into(),
        id_field: "id".into(),
        output: if matches!(
            resource,
            "customer_receipt"
                | "supplier_payment"
                | "invoice"
                | "cost_entry"
                | "cost_allocation"
                | "purchase_invoice_allocation"
        ) {
            QueryOutput::Existence { fields: ["id".into()].into() }
        } else {
            QueryOutput::Object
        },
        facts: if resource == "purchase_payment_request" {
            [FactKind::Assignee].into()
        } else {
            Default::default()
        },
    };
    model.validate()?;
    Ok(model)
}

/// 财务跨域查询可使用的固定财务根。
#[derive(Clone, Copy)]
pub enum FundsRoot {
    ReceivableAccount,
    PayableAccount,
    InvoiceRequest,
    PaymentRequest,
    Receipt,
    Payment,
    Invoice,
    Cost,
    Allocation,
    InvoiceAllocation,
}
impl FundsRoot {
    fn for_resource(resource: &str) -> Result<Self> {
        match resource {
            "receivable_account" => Ok(Self::ReceivableAccount),
            "payable_account" => Ok(Self::PayableAccount),
            "sales_invoice_request" => Ok(Self::InvoiceRequest),
            "purchase_payment_request" => Ok(Self::PaymentRequest),
            "customer_receipt" => Ok(Self::Receipt),
            "supplier_payment" => Ok(Self::Payment),
            "invoice" => Ok(Self::Invoice),
            "cost_entry" => Ok(Self::Cost),
            "cost_allocation" => Ok(Self::Allocation),
            "purchase_invoice_allocation" => Ok(Self::InvoiceAllocation),
            _ => Err(crate::query_errors::funds_query_resource_unsupported()),
        }
    }

    /// 成本分配授权模型以成本为根，其他模型直接按资源取根。
    pub fn for_model(resource: &str) -> Result<Self> {
        if resource == "cost_allocation" { Ok(Self::Cost) } else { Self::for_resource(resource) }
    }
    fn for_access(access: &erp_identity::CompiledAccess) -> Result<Self> {
        let model = access.model();
        let root = Self::for_model(&model.resource)?;
        if model.collection != root.collection() || model.id_field != "id" {
            return Err(crate::query_errors::funds_source_resource_mismatch());
        }
        Ok(root)
    }

    fn collection(self) -> &'static str {
        match self {
            Self::ReceivableAccount => Database::RECEIVABLE_ACCOUNTS,
            Self::PayableAccount => Database::PAYABLE_ACCOUNTS,
            Self::InvoiceRequest => Database::SALES_INVOICE_REQUESTS,
            Self::PaymentRequest => Database::PURCHASE_PAYMENT_REQUESTS,
            Self::Receipt => Database::CUSTOMER_RECEIPTS,
            Self::Payment => Database::SUPPLIER_PAYMENTS,
            Self::Invoice => Database::INVOICES,
            Self::Cost => Database::COST_ENTRIES,
            Self::Allocation => Database::COST_ALLOCATIONS,
            Self::InvoiceAllocation => Database::PURCHASE_INVOICE_ALLOCATIONS,
        }
    }

    /// 在业务选定的固定根上执行跨域投影，结果沿用调用方事务返回。
    pub async fn project<T: serde::de::DeserializeOwned + Send + Sync>(
        self,
        db: &Database,
        stages: Vec<Document>,
        executor: &mut dyn persistence_core::Executor,
    ) -> erp_query_error::Result<Vec<T>> {
        validate_read_stages(&stages)?;
        Ok(persistence_core::aggregate::rows(&db.collection(self.collection()), stages, executor).await?)
    }

    /// 财务根完整可读或存在可见份额时，允许继续核对详情所需的各来源。
    pub async fn visible(
        db: &Database,
        id: &str,
        access: &erp_identity::CompiledAccess,
        executor: &mut dyn persistence_core::Executor,
    ) -> erp_query_error::Result<bool> {
        access.ensure_current(executor)?;
        let mut stages = vec![doc! {"$match":{"id":id}}];
        stages.extend(Self::membership_stages(access));
        stages.push(doc! {"$project":{"id":1}});
        let rows: Vec<Document> = Self::for_access(access)?.project(db, stages, executor).await?;
        access.ensure_current(executor)?;
        Ok(!rows.is_empty())
    }
    /// 按当前记录身份关联财务凭证的固定根，缺少凭证或根模型不匹配时拒绝全部。
    pub fn guard_stages(access: Option<&erp_identity::CompiledAccess>) -> Vec<Document> {
        let Some((access, root)) =
            access.and_then(|access| Self::for_access(access).ok().map(|root| (access, root)))
        else {
            return vec![doc! { "$match": { "$expr": false } }];
        };
        let mut authorized = vec![doc! { "$match": { "$expr": { "$eq": ["$id", "$$root"] } } }];
        authorized.extend(Self::membership_stages(access));
        authorized.push(doc! { "$project": { "_id": 0, "id": 1 } });
        vec![
            doc! { "$lookup": { "from": root.collection(), "let": { "root": "$id" }, "pipeline": authorized, "as": "__funds_root_allowed" } },
            doc! { "$match": { "__funds_root_allowed.0": { "$exists": true } } },
            doc! { "$unset": "__funds_root_allowed" },
        ]
    }

    /// 财务根同时接受匹配份额和完整整账路径，允许有整账职责的真实零分配根。
    pub fn membership_stages(access: &erp_identity::CompiledAccess) -> Vec<Document> {
        let Ok(whole) = access.whole_stages() else {
            return access.stages().to_vec();
        };
        let identity = doc! {"$project": {"_id":0,"id":1}};
        let mut partial = access.stages().to_vec();
        partial.push(identity.clone());
        let mut whole = whole.to_vec();
        whole.push(identity);

        vec![
            doc! {"$facet": {"partial":partial,"whole":whole}},
            doc! {"$match": {"$or": [
                {"partial.0":{"$exists":true}}, {"whole.0":{"$exists":true}}
            ]}},
        ]
    }
    /// 当前财务根是否在指定详情凭证的完整对象范围中。
    pub async fn complete(
        db: &Database,
        id: &str,
        access: &erp_identity::CompiledAccess,
        executor: &mut dyn persistence_core::Executor,
    ) -> erp_query_error::Result<bool> {
        let root = Self::for_access(access)?;
        access.ensure_current(executor)?;
        let filter = if matches!(access.model().output, QueryOutput::Object) {
            access.stages()
        } else if let Ok(stages) = access.whole_stages() {
            stages
        } else {
            return Ok(false);
        };
        let mut stages = vec![doc! {"$match":{"id":id,"deleted_at":0}}];
        stages.extend_from_slice(filter);
        stages.push(doc! {"$limit":1});
        stages.push(doc! {"$project":{"id":1}});
        let rows: Vec<Document> = root.project(db, stages, executor).await?;
        access.ensure_current(executor)?;
        Ok(!rows.is_empty())
    }
}
// 只接受已支持的读取阶段，关联、分面和联合的子管道使用同一约束。
fn validate_read_stages(stages: &[Document]) -> erp_query_error::Result<()> {
    for stage in stages {
        validate_stage(stage)?;
    }
    Ok(())
}

fn validate_stage(stage: &Document) -> erp_query_error::Result<()> {
    let invalid = crate::query_errors::invalid_finance_projection;
    if stage.len() != 1 {
        return Err(invalid());
    }
    let (name, body) = stage.iter().next().ok_or_else(invalid)?;
    match name.as_str() {
        "$lookup" | "$unionWith" => {
            if let Some(pipeline) = body.as_document().and_then(|document| document.get("pipeline")) {
                validate_child_pipeline(pipeline)?;
            }
        },
        "$facet" => {
            for pipeline in body.as_document().ok_or_else(invalid)?.values() {
                validate_child_pipeline(pipeline)?;
            }
        },
        "$match" | "$set" | "$addFields" | "$sort" | "$project" | "$count" | "$unwind" | "$group"
        | "$skip" | "$limit" | "$unset" | "$replaceRoot" | "$replaceWith" => {},
        _ => return Err(invalid()),
    }
    Ok(())
}

fn validate_child_pipeline(value: &Bson) -> erp_query_error::Result<()> {
    let invalid = crate::query_errors::invalid_finance_projection;
    for stage in value.as_array().ok_or_else(invalid)? {
        validate_stage(stage.as_document().ok_or_else(invalid)?)?;
    }
    Ok(())
}

pub(super) fn source_projection(resource: &str) -> Result<Vec<Document>> {
    let mut stages = vec![
        doc! { "$set": { "__funds_sales_ids": [], "__funds_purchase_ids": [], "__funds_settlement_ids": [], "__funds_sources_valid": true } },
    ];

    match resource {
        "receivable_account" | "cost_allocation" => {
            stages.push(doc! { "$set": { "__funds_sales_ids": single("$sales_order_id"), "__funds_sources_valid": { "$ne": [{ "$ifNull": ["$sales_order_id", ""] }, ""] } } })
        },
        "sales_invoice_request" => stages.extend(invoice_request_stages()),
        "purchase_payment_request" => stages.extend(payment_request_stages()),
        "payable_account" => stages.push(payable_fields("$$ROOT")),
        "purchase_invoice_allocation" => {
            stages.push(lookup(Database::PAYABLE_ACCOUNTS, "$payable_account_id".into(), "id", "__funds_accounts"));
            stages.push(doc! { "$set": { "__funds_sources_valid": complete(single("$payable_account_id"), "__funds_accounts") } });
            stages.extend(payable_arrays("__funds_accounts"));
        },
        "customer_receipt" => stages.extend(receipt_stages()),
        "supplier_payment" => stages.extend(payment_stages()),
        "invoice" => stages.extend(invoice_stages()),
        "cost_entry" => {
            stages.push(lookup(Database::COST_ALLOCATIONS, "$id".into(), "cost_entry_id", "__funds_allocations"));
            stages.push(doc! { "$set": { "__funds_sales_ids": "$__funds_allocations.sales_order_id" } });
        },
        _ => return Err(crate::query_errors::funds_source_projection_unknown()),
    }
    Ok(stages)
}

fn single(field: &str) -> Bson {
    doc! { "$cond": [{ "$ne": [{ "$ifNull": [field, ""] }, ""] }, [field], []] }.into()
}
fn lookup(collection: &str, id: Bson, foreign: &str, alias: &str) -> Document {
    doc! { "$lookup": { "from": collection, "let": { "source": id }, "pipeline": [
        { "$match": { "deleted_at": 0, "$expr": { "$eq": [format!("${foreign}"), "$$source"] } } }
    ], "as": alias } }
}
fn array_lookup(collection: &str, ids: Bson, alias: &str) -> Document {
    doc! { "$lookup": { "from": collection, "let": { "sources": ids }, "pipeline": [
        { "$match": { "deleted_at": 0, "$expr": { "$in": ["$id", { "$ifNull": ["$$sources", []] }] } } }
    ], "as": alias } }
}
fn complete(expected: Bson, actual: &str) -> Bson {
    doc! { "$setEquals": [{ "$ifNull": [expected, []] }, format!("${actual}.id")] }.into()
}
fn payable_fields(prefix: &str) -> Document {
    doc! { "$set": {
        "__funds_purchase_ids": { "$cond": [{ "$eq": [format!("{prefix}.source_type"), "purchase_order"] }, [format!("{prefix}.source_document_id")], []] },
        "__funds_settlement_ids": { "$cond": [{ "$eq": [format!("{prefix}.source_type"), "supplier_settlement"] }, [format!("{prefix}.source_document_id")], []] },
        "__funds_sources_valid": { "$in": [format!("{prefix}.source_type"), ["purchase_order", "supplier_settlement"]] },
    } }
}
fn payable_arrays(alias: &str) -> Vec<Document> {
    let field = |kind: &str| doc! { "$map": { "input": { "$filter": { "input": format!("${alias}"), "as": "account", "cond": { "$eq": ["$$account.source_type", kind] } } }, "as": "account", "in": "$$account.source_document_id" } };
    vec![
        doc! { "$set": { "__funds_purchase_ids": field("purchase_order"), "__funds_settlement_ids": field("supplier_settlement"),
        "__funds_sources_valid": { "$and": ["$__funds_sources_valid", { "$allElementsTrue": [{ "$map": { "input": format!("${alias}"), "as": "account", "in": { "$in": ["$$account.source_type", ["purchase_order", "supplier_settlement"]] } } }] }] } } },
    ]
}
fn receipt_stages() -> Vec<Document> {
    vec![
        lookup("receipt_allocations", "$id".into(), "customer_receipt_id", "__funds_allocations"),
        doc! { "$set": { "__funds_entry_ids": { "$setUnion": ["$__funds_allocations.receivable_entry_id", { "$ifNull": ["$pending_allocations.receivable_entry_id", []] }] } } },
        array_lookup("receivable_entries", "$__funds_entry_ids".into(), "__funds_entries"),
        array_lookup(
            Database::RECEIVABLE_ACCOUNTS,
            "$__funds_entries.receivable_account_id".into(),
            "__funds_accounts",
        ),
        doc! { "$set": { "__funds_sales_ids": "$__funds_accounts.sales_order_id", "__funds_sources_valid": { "$and": [complete("$__funds_entry_ids".into(), "__funds_entries"), complete("$__funds_entries.receivable_account_id".into(), "__funds_accounts")] } } },
    ]
}
fn payment_stages() -> Vec<Document> {
    let mut stages = vec![
        lookup("payment_allocations", "$id".into(), "supplier_payment_id", "__funds_allocations"),
        array_lookup("payable_entries", "$__funds_allocations.payable_entry_id".into(), "__funds_entries"),
        doc! { "$set": { "__funds_account_ids": { "$setUnion": ["$__funds_entries.payable_account_id", { "$ifNull": ["$request_allocations.payable_account_id", []] }] } } },
        array_lookup(Database::PAYABLE_ACCOUNTS, "$__funds_account_ids".into(), "__funds_accounts"),
        doc! { "$set": { "__funds_sources_valid": { "$and": [complete("$__funds_allocations.payable_entry_id".into(), "__funds_entries"), complete("$__funds_account_ids".into(), "__funds_accounts")] } } },
    ];
    stages.extend(payable_arrays("__funds_accounts"));
    stages
}
fn invoice_stages() -> Vec<Document> {
    let mut stages = vec![
        lookup("sales_invoice_allocations", "$id".into(), "invoice_id", "__funds_sales_allocations"),
        lookup(
            Database::PURCHASE_INVOICE_ALLOCATIONS,
            "$id".into(),
            "invoice_id",
            "__funds_purchase_allocations",
        ),
        array_lookup(
            Database::RECEIVABLE_ACCOUNTS,
            "$__funds_sales_allocations.receivable_account_id".into(),
            "__funds_receivables",
        ),
        array_lookup(
            Database::PAYABLE_ACCOUNTS,
            "$__funds_purchase_allocations.payable_account_id".into(),
            "__funds_accounts",
        ),
        doc! { "$set": { "__funds_sales_ids": "$__funds_receivables.sales_order_id", "__funds_sources_valid": { "$and": [complete("$__funds_sales_allocations.receivable_account_id".into(), "__funds_receivables"), complete("$__funds_purchase_allocations.payable_account_id".into(), "__funds_accounts")] } } },
    ];
    stages.extend(payable_arrays("__funds_accounts"));
    stages
}

fn invoice_request_stages() -> Vec<Document> {
    vec![
        lookup(Database::RECEIVABLE_ACCOUNTS, "$receivable_account_id".into(), "id", "__funds_accounts"),
        doc! { "$set": { "__funds_sales_ids": single("$sales_order_id"),
        "__funds_sources_valid": { "$and": [complete(single("$receivable_account_id"), "__funds_accounts"),
            { "$setEquals": [single("$sales_order_id"), "$__funds_accounts.sales_order_id"] }] } } },
    ]
}
fn payment_request_stages() -> Vec<Document> {
    vec![
        array_lookup(Database::PAYABLE_ACCOUNTS, "$data.lines.payable_account_id".into(), "__funds_accounts"),
        doc! { "$set": { "__funds_purchase_ids": { "$cond": [{ "$gt": [{ "$size": { "$ifNull": ["$lines", []] } }, 0] },
        "$lines.purchase_order_id", "$__funds_accounts.source_document_id"] },
        "__funds_sources_valid": { "$and": [complete("$data.lines.payable_account_id".into(), "__funds_accounts"),
            { "$allElementsTrue": [{ "$map": { "input": "$__funds_accounts", "as": "account", "in": { "$eq": ["$$account.source_type", "purchase_order"] } } }] }] } } },
    ]
}

/// 读取财务根与其全部原始来源引用；调用方在同一事务补齐外域事实。
async fn authorization_rows(
    db: &mongodb::Database,
    resource: &str,
    targets: &erp_identity::ResourceTargets,
    executor: &mut dyn persistence_core::Executor,
) -> Result<Vec<Document>> {
    let mut pipeline =
        vec![doc! {"$match": {"id": {"$in": targets.ids().iter().collect::<Vec<_>>()}, "deleted_at": 0}}];
    pipeline.extend(source_projection(resource)?);
    Ok(persistence_core::aggregate::rows(
        &db.collection(FundsRoot::for_resource(resource)?.collection()),
        pipeline,
        executor,
    )
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn financial_projection_rejects_mutations_and_malformed_stages() {
        for stage in
            [doc! {"$merge":"target"}, doc! {"$out":"target"}, doc! {"$match":{},"$out":"target"}, doc! {}]
        {
            assert!(validate_read_stages(&[stage]).is_err());
        }
        for stage in [
            doc! {"$lookup":{"from":"ledger","pipeline":[{"$merge":"target"}]}},
            doc! {"$facet":{"page":[{"$out":"target"}]}},
            doc! {"$unionWith":{"coll":"ledger","pipeline":[{"$out":"target"}]}},
        ] {
            assert!(validate_read_stages(&[stage]).is_err());
        }
        assert!(validate_read_stages(&[doc! {"$match":{"id":"one"}}, doc! {"$project":{"id":1}}]).is_ok());
    }
    #[test]
    fn every_fixed_financial_root_has_a_complete_static_source_projection() {
        for resource in [
            "receivable_account",
            "sales_invoice_request",
            "payable_account",
            "purchase_payment_request",
            "customer_receipt",
            "supplier_payment",
            "invoice",
            "cost_entry",
            "cost_allocation",
            "purchase_invoice_allocation",
        ] {
            assert!(!FundsRoot::for_resource(resource).unwrap().collection().is_empty());
            let stages = source_projection(resource).unwrap();
            let fields = stages[0].get_document("$set").unwrap();
            for field in ["__funds_sales_ids", "__funds_purchase_ids", "__funds_settlement_ids"] {
                assert_eq!(fields.get_array(field).unwrap().len(), 0);
            }
            assert!(fields.get_bool("__funds_sources_valid").unwrap());
        }

        assert!(source_projection("unknown").is_err());
        assert!(FundsRoot::for_resource("unknown").is_err());
    }

    #[test]
    fn multiple_source_funds_roots_only_expose_membership_identity() {
        for resource in [
            "customer_receipt",
            "supplier_payment",
            "invoice",
            "cost_entry",
            "cost_allocation",
            "purchase_invoice_allocation",
        ] {
            let model = query_model(resource).unwrap();
            assert_eq!(model.output, QueryOutput::Existence { fields: ["id".into()].into() });
            assert_eq!(model.id_field, "id");
            model.validate().unwrap();
        }

        assert_eq!(query_model("cost_allocation").unwrap().collection, "cost_entries");
        assert_eq!(FundsRoot::for_resource("cost_allocation").unwrap().collection(), "cost_allocations");
        assert_eq!(query_model("receivable_account").unwrap().output, QueryOutput::Object);
    }

    #[test]
    fn intermediate_financial_references_require_complete_identity_sets() {
        assert_eq!(
            complete("$entry_ids".into(), "entries"),
            Bson::Document(doc! {
                "$setEquals": [{ "$ifNull": ["$entry_ids", []] }, "$entries.id"]
            })
        );

        let stage = array_lookup("receivable_entries", "$entry_ids".into(), "entries");
        let lookup = stage.get_document("$lookup").unwrap();
        assert_eq!(lookup.get_document("let").unwrap().get_str("sources").unwrap(), "$entry_ids");
        assert_eq!(lookup.get_str("from").unwrap(), "receivable_entries");
    }
}
