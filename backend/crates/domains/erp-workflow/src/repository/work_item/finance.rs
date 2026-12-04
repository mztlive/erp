use mongodb::bson::{Document, doc};
use persistence_core::{Executor, Repository, Result};

use crate::entity::work_item::{
    FinanceResponsibilityOperation, FinanceResponsibilityRule, WorkItem, WorkItemStatus, WorkItemType,
};
use crate::repository::WorkItemExt;

/// 工作项财务任务集合仓储扩展。
#[allow(async_fn_in_trait)]
pub trait WorkItemRepositoryFinanceExt {
    /// 查询应付子账全部付款执行任务并把最新任务排在前面。
    /// 返回按更新时间、创建时间倒序排列的全部生命周期任务。
    ///
    /// MongoDB 查询或反序列化失败时返回错误。
    async fn list_payment_execution_by_payable_newest_first(
        &self,
        payable_account_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>>;

    /// 按应付子账集合与责任人读取开放付款执行任务。
    /// 只返回数据事实，不判断供应商是否相同或任务是否可合并。
    ///
    /// 返回匹配的开放付款执行任务，不保证顺序。
    ///
    /// MongoDB 查询或反序列化失败时返回错误。
    ///
    /// `payable_account_ids`：候选应付子账 ID；空集合不访问数据库；`owner_user_id`：当前付款责任人。
    async fn list_open_payment_execution_by_payables_and_owner(
        &self,
        payable_account_ids: &[String],
        owner_user_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>>;

    /// 查询付款申请的全部执行任务，最新生命周期任务在前。
    /// 返回只绑定本申请的付款任务。
    ///
    /// 查询或解码失败时返回持久化错误。
    ///
    /// `executor`：同一事务的执行器。
    async fn list_payment_execution_by_request_newest_first(
        &self,
        request_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>>;

    /// 查询应收子账全部销项开票执行任务并把最新任务排在前面。
    /// 返回按更新时间、创建时间倒序排列的全部生命周期任务。
    ///
    /// MongoDB 查询或反序列化失败时返回错误。
    async fn list_sales_invoice_execution_by_receivable_newest_first(
        &self,
        receivable_account_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>>;
}

impl WorkItemRepositoryFinanceExt for Repository<'_, WorkItem> {
    async fn list_payment_execution_by_payable_newest_first(
        &self,
        payable_account_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>> {
        self.find_many_sorted(
            doc! {
                "business_object_type": "payable_account",
                "business_object_id": payable_account_id,
                "work_item_type": WorkItemType::SupplierPaymentExecution.as_str(),
            },
            doc! { "updated_at": -1, "created_at": -1 },
            executor,
        )
        .await
    }

    async fn list_open_payment_execution_by_payables_and_owner(
        &self,
        payable_account_ids: &[String],
        owner_user_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>> {
        if payable_account_ids.is_empty() {
            return Ok(Vec::new());
        }
        self.find_many(
            doc! {
                "status": WorkItemStatus::Open.as_str(),
                "work_item_type": WorkItemType::SupplierPaymentExecution.as_str(),
                "business_object_type": "payable_account",
                "business_object_id": { "$in": payable_account_ids },
                "owner_user_id": owner_user_id,
            },
            executor,
        )
        .await
    }

    async fn list_payment_execution_by_request_newest_first(
        &self,
        request_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>> {
        self.find_many_sorted(
            doc! {
                "business_object_type": "purchase_payment_request",
                "business_object_id": request_id,
                "work_item_type": WorkItemType::SupplierPaymentExecution.as_str(),
            },
            doc! { "updated_at": -1, "created_at": -1 },
            executor,
        )
        .await
    }

    async fn list_sales_invoice_execution_by_receivable_newest_first(
        &self,
        receivable_account_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>> {
        self.find_many_sorted(
            doc! {
                "business_object_type": "receivable_account",
                "business_object_id": receivable_account_id,
                "work_item_type": WorkItemType::SalesInvoiceExecution.as_str(),
            },
            doc! { "updated_at": -1, "created_at": -1 },
            executor,
        )
        .await
    }
}

/// 财务责任规则集合仓储扩展。
#[allow(async_fn_in_trait)]
pub trait FinanceResponsibilityRuleRepositoryExt {
    /// 查询全部未删除财务责任规则。
    /// 返回按业务、匹配层级和创建时间稳定排序的规则。
    ///
    /// MongoDB 查询或反序列化失败时返回错误。
    async fn list_finance_responsibility_rules(
        &self,
        executor: &mut dyn Executor,
    ) -> Result<Vec<FinanceResponsibilityRule>>;

    /// 查询指定业务全部启用财务责任规则。
    /// 返回当前未删除且启用的规则。
    ///
    /// MongoDB 查询或反序列化失败时返回错误。
    ///
    /// `operation`：供应商付款或销项开票。
    async fn list_active_finance_responsibility_rules(
        &self,
        operation: FinanceResponsibilityOperation,
        executor: &mut dyn Executor,
    ) -> Result<Vec<FinanceResponsibilityRule>>;
}

impl FinanceResponsibilityRuleRepositoryExt for Repository<'_, FinanceResponsibilityRule> {
    async fn list_finance_responsibility_rules(
        &self,
        executor: &mut dyn Executor,
    ) -> Result<Vec<FinanceResponsibilityRule>> {
        self.find_many_sorted(
            doc! {},
            doc! { "operation": 1, "scope": 1, "created_at": 1, "id": 1 },
            executor,
        )
        .await
    }

    async fn list_active_finance_responsibility_rules(
        &self,
        operation: FinanceResponsibilityOperation,
        executor: &mut dyn Executor,
    ) -> Result<Vec<FinanceResponsibilityRule>> {
        self.find_many_sorted(
            doc! {
                "operation": operation.as_str(),
                "status": crate::entity::work_item::EnableStatus::Active.as_str(),
            },
            doc! { "scope": 1, "created_at": 1, "id": 1 },
            executor,
        )
        .await
    }
}

/// 为付款申请授权生成当前执行人条件。
pub fn payment_request_assignee(
    context: &erp_identity::entity::authorization::AccessContext,
) -> erp_identity::Result<erp_identity::ports::QueryFragment> {
    Ok(erp_identity::ports::QueryFragment::Exists {
        collection: <mongodb::Database as crate::WorkItemExt>::WORK_ITEMS.into(),
        bindings: doc! { "request": "$id" },
        pipeline: vec![
            doc! { "$match": { "deleted_at": 0, "business_object_type": "purchase_payment_request",
            "work_item_type": WorkItemType::SupplierPaymentExecution.as_str(), "owner_user_id": context.actor.id(),
            "$expr": { "$eq": ["$business_object_id", "$$request"] } } },
        ],
    })
}

/// 仅保留所绑定工作项的当前处理人命中筛选条件的开票申请。
pub fn invoice_request_handler_stages(ids: &[String]) -> [Document; 2] {
    [
        doc! { "$lookup": { "from": mongodb::Database::WORK_ITEMS, "localField": "work_item_id",
        "foreignField": "id", "as": "_task", "pipeline": [{ "$match": handler_filter(ids) }] } },
        doc! { "$match": { "_task.0": { "$exists": true } } },
    ]
}

// 应用开票申请筛选时，工作项处理人采用负责人优先、缺负责人时回退完成人，与展示事实保持一致。
fn handler_filter(ids: &[String]) -> Document {
    doc! { "deleted_at": 0, "$expr": { "$in": [
        { "$ifNull": ["$owner_user_id", "$completed_by"] }, ids,
    ] } }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::Bson;

    use super::*;

    // 验证开票申请：负责人优先；仅空值或缺失才回退完成人，不把两人同时当作处理人。
    #[test]
    fn handler_condition_keeps_owner_precedence_and_completed_fallback() {
        let stages = invoice_request_handler_stages(&["handler".into()]);
        let lookup = stages[0].get_document("$lookup").unwrap();
        assert_eq!(lookup.get_str("from").unwrap(), mongodb::Database::WORK_ITEMS);
        assert_eq!(lookup.get_str("localField").unwrap(), "work_item_id");
        assert_eq!(lookup.get_str("foreignField").unwrap(), "id");
        assert_eq!(stages[1], doc! { "$match": { "_task.0": { "$exists": true } } });
        let filter =
            lookup.get_array("pipeline").unwrap()[0].as_document().unwrap().get_document("$match").unwrap();
        assert_eq!(filter.get_i32("deleted_at").unwrap(), 0);
        let operands = filter.get_document("$expr").unwrap().get_array("$in").unwrap();
        assert_eq!(operands[0], Bson::Document(doc! { "$ifNull": ["$owner_user_id", "$completed_by"] }));
        assert_eq!(operands[1], Bson::Array(vec![Bson::String("handler".into())]));

        let empty = handler_filter(&[]);
        assert!(
            empty.get_document("$expr").unwrap().get_array("$in").unwrap()[1].as_array().unwrap().is_empty()
        );
    }
}
