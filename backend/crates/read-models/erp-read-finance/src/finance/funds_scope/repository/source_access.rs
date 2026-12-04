//! 来源条件只供固定身份、版本及责任投影，不能转换为领域完整对象凭证。
use std::sync::Arc;

use erp_identity::CompiledAccess;
use erp_identity::entity::authorization::{QueryModel, RelationKey};
pub(crate) use erp_sales::repository::sales_order::funds_scope::SalesSourceFact;
use mongodb::Database;
use mongodb::bson::Document;
use persistence_core::Executor;
use persistence_core::aggregate::IdVersion;

use crate::Result;

/// 同一根授权固定来源的内部查询；字段私有，不能构造通用领域 Scope。
#[derive(Clone)]
pub(crate) struct SourceQuery {
    root: Arc<CompiledAccess>,
    relation: RelationKey,
    model: QueryModel,
}

impl SourceQuery {
    // 装配财务来源范围时，绑定根凭证中已有的固定来源，不生成新的授权凭证。
    //
    // 调用参数：
    // root 为本次根凭证，relation 为服务端固定关系。
    //
    // 该入口提供来源时返回其内部查询，否则返回 None。
    //
    // 固定关系标识非法时拒绝。
    pub(crate) fn new(root: Arc<CompiledAccess>, relation: &str) -> Result<Option<Self>> {
        let relation = RelationKey::parse(relation)?;
        let Ok(model) = root.source_model(&relation).cloned() else {
            return Ok(None);
        };
        use erp_procurement::repository::PurchaseOrderExt;
        use erp_sales::repository::SalesOrderExt;
        use erp_supply::repository::SupplierSettlementExt;
        let (resource, collection) = match relation.as_str() {
            "sales_source" => ("sales_order", Database::SALES_ORDERS),
            "purchase_source" => ("purchase_order", Database::PURCHASE_ORDERS),
            "settlement_source" => {
                ("supplier_settlement_statement", Database::SUPPLIER_SETTLEMENT_STATEMENTS)
            },
            _ => return Err(crate::errors::funds_source_model_mismatch()),
        };
        root.source_id_stages(&relation, resource, collection)?;
        Ok(Some(Self { root, relation, model }))
    }

    // 处理财务来源范围时，给出原根授权内固定来源条件，仅用于本模块的投影查询。
    //
    // 原根绑定关系的数据库阶段。
    //
    // 失败边界：
    // 构造已检查来源存在，凭证内关系不可变。
    pub(crate) fn stages(&self) -> &[Document] {
        self.root.source_stages(&self.relation).expect("SourceQuery构造已校验固定来源，根凭证不可变")
    }

    // 处理财务来源范围时，仅读取本批实际来源的身份，不交付完整订单对象。
    //
    // 调用参数：
    // db 为数据库，ids 为本批引用，executor 为原执行器。
    //
    // 本批授权身份集合。
    //
    // 边界失效、必要版本缺失或查询失败时拒绝。
    pub(crate) async fn ids_in(
        &self,
        db: &Database,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<Vec<String>> {
        Ok(self.versions_in(db, ids, executor).await?.into_iter().map(|row| row.id).collect())
    }

    // 使用固定字段取得身份和版本，不开放调用方投影选择。
    //
    // 调用参数：
    // db 为数据库，ids 为实际来源，executor 为原执行器。
    //
    // 固定版本投影，按身份排序。
    //
    // 边界失效、版本缺失或查询失败时拒绝。
    pub(crate) async fn versions_in(
        &self,
        db: &Database,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<Vec<IdVersion>> {
        match self.model.resource.as_str() {
            "sales_order" => {
                erp_sales::repository::sales_order::funds_scope::versions(db, &self.root, ids, executor).await
            },
            "purchase_order" => {
                erp_procurement::repository::purchase_order::funds_scope::versions(
                    db, &self.root, ids, executor,
                )
                .await
            },
            "supplier_settlement_statement" => {
                erp_supply::repository::supplier_settlement::funds_scope::versions(
                    db, &self.root, ids, executor,
                )
                .await
            },
            _ => Err(crate::errors::funds_source_model_mismatch()),
        }
    }

    // 处理财务来源范围时，读取真实销售来源所需的最小责任事实。
    //
    // 调用参数：
    // db 为数据库，id 为实际销售引用，executor 为原执行器。
    //
    // 当前可读销售的身份、版本、单号及责任；不存在或无权时为 None。
    //
    // 来源资源错配、阶段失效或必要字段缺失时拒绝。
    pub(crate) async fn sales_fact(
        &self,
        db: &Database,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesSourceFact>> {
        if self.model.resource != "sales_order" {
            return Err(crate::errors::funds_sales_source_model_mismatch());
        }
        erp_sales::repository::sales_order::funds_scope::sales_fact(db, &self.root, id, executor).await
    }
}
