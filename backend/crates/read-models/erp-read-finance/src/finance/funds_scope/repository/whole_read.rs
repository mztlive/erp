//! 对当前已读取的完整实际引用执行统一完整单据视图。

use erp_finance::repository::authorization::FundsRoot;
use mongodb::bson::{Bson, Document, doc};
use persistence_core::Executor;

use super::super::{FundsAccess, FundsAuthorization};
use crate::Result;

impl FundsAccess {
    // 需要交付资金整单信息时，沿原事务按当前根身份和仓储读取的完整来源引用查询整单可见性。
    //
    // 调用参数：
    // authorization 为当前读取凭证，id 为根身份，sales/purchases 为仓储实际读取的完整引用。
    //
    // identity 的完整视图包含该根时为 true。
    //
    // 失败边界：
    // 未知根模型、授权失效或数据库读取失败保留对应错误。
    pub(in crate::finance::funds_scope) async fn whole_allowed(
        &self,
        authorization: &FundsAuthorization,
        id: &str,
        sales: &[String],
        purchases: &[String],
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let root = match authorization.context.resource.as_str() {
            "customer_receipt" => FundsRoot::Receipt,
            "supplier_payment" => FundsRoot::Payment,
            "invoice" => FundsRoot::Invoice,
            _ => return Err(crate::errors::whole_funds_model_unknown()),
        };
        authorization.validate(executor).await?;

        let mut pipeline = vec![
            doc! { "$match": { "id": id, "deleted_at": 0 } },
            super::whole_facts::fields(
                Bson::Array(sales.iter().cloned().map(Bson::String).collect()),
                Bson::Array(purchases.iter().cloned().map(Bson::String).collect()),
                true.into(),
            ),
        ];
        pipeline.extend(authorization.whole.stages());
        pipeline.extend([doc! { "$match": { "scope_whole": true } }, doc! { "$project": { "id": 1 } }]);
        let rows: Vec<Document> = root.project(&self.db, pipeline, executor).await?;

        authorization.validate(executor).await?;
        Ok(!rows.is_empty())
    }
}
