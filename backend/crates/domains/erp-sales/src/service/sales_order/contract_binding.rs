//! 加载后补合同核对依据；所有读取沿用命令执行器。
use persistence_core::Executor;

use super::SalesOrderService;
use crate::Result;
use crate::entity::sales_order::contract_terms::ContractTerms;
use crate::entity::sales_order::{
    CommercialStatus, SalesOrder, SalesOrderId, SalesOrderWorkingCopy, SubmissionStatus, WorkingPurpose,
};
use crate::repository::SalesOrderExt;
use crate::repository::prelude::*;

/// 已保存的销售条款和可编辑来源；绑定事务写回副本以防并发修改。
pub struct ContractBindingBasis {
    pub terms: ContractTerms,
    pub label: String,
    pub working_copy: Option<SalesOrderWorkingCopy>,
}

impl SalesOrderService {
    /// 按当前商业状态加载补合同依据，禁止用本次请求的新条款参与核对。
    /// 结果：生效单取当前版本，草稿取有效副本，审批中取最新冻结提交。
    /// 来源缺失、归属冲突、作废或审批状态冲突时拒绝。
    ///
    /// 输入约定：
    /// - `order`：当前事务已授权读取的销售单
    /// - `executor`：原命令执行器
    pub async fn contract_binding_basis(
        &self,
        order: &SalesOrder,
        executor: &mut dyn Executor,
    ) -> Result<ContractBindingBasis> {
        match order.commercial_status {
            CommercialStatus::Voided => Err(
                crate::error::messages::sales_order::contract_binding_basis_void_sales_order_already_voided(),
            ),
            CommercialStatus::Effective => self.contract_revision_basis(order, executor).await,
            CommercialStatus::Draft => {
                let copy = self
                    .db
                    .sales_order_working_copies()
                    .find_active_by_order_and_purpose(
                        &SalesOrderId::new(&order.base.id),
                        WorkingPurpose::FirstSubmission,
                        executor,
                    )
                    .await?
                    .ok_or_else(crate::error::messages::sales_order::save_draft_conflict)?;
                if copy.customer_id != order.customer_id
                    || copy.settlement_party_id != order.settlement_party_id
                {
                    return Err(crate::error::messages::sales_order::draft_owner_mismatch());
                }

                Ok(ContractBindingBasis {
                    terms: ContractTerms {
                        payment: copy.payment_term_snapshot.clone(),
                        invoice: copy.invoice_requirement_snapshot.clone(),
                    },
                    label: "当前已保存草稿".into(),
                    working_copy: Some(copy),
                })
            },
            CommercialStatus::PendingReview => self.contract_submission_basis(order, executor).await,
        }
    }

    // 为已生效销售单补合同前，读取归属本单的当前正式条款；正式版本缺失或串单则拒绝。
    async fn contract_revision_basis(
        &self,
        order: &SalesOrder,
        executor: &mut dyn Executor,
    ) -> Result<ContractBindingBasis> {
        let id = order.current_revision_id().ok_or_else(
            crate::error::messages::sales_order::sales_order_effective_revision_contract_missing_disallowed,
        )?;
        let revision = self
            .db
            .sales_order_revisions()
            .find_by_id(id, executor)
            .await?
            .filter(|row| row.sales_order_id.as_ref() == order.base.id)
            .ok_or_else(
                crate::error::messages::sales_order::sales_order_effective_revision_missing_or_wrong_owner,
            )?;
        Ok(ContractBindingBasis {
            terms: ContractTerms {
                payment: revision.payment_term_snapshot,
                invoice: revision.invoice_requirement_snapshot,
            },
            label: "当前生效版本".into(),
            working_copy: None,
        })
    }

    // 审批中的销售单补合同只能比对正在审批的最新提交，并要求客户和结算主体与主单仍一致。
    async fn contract_submission_basis(
        &self,
        order: &SalesOrder,
        executor: &mut dyn Executor,
    ) -> Result<ContractBindingBasis> {
        let submission = self
            .db
            .sales_order_submissions()
            .find_latest_by_order(&SalesOrderId::new(&order.base.id), executor)
            .await?
            .ok_or_else(crate::error::messages::sales_order::sales_order_save_missing)?;
        if submission.customer_id != order.customer_id
            || submission.settlement_party_id != order.settlement_party_id
            || submission.stable.status != SubmissionStatus::InReview
        {
            return Err(crate::error::messages::sales_order::submission_approval_owner_mismatch());
        }

        Ok(ContractBindingBasis {
            terms: ContractTerms {
                payment: submission.payment_term_snapshot,
                invoice: submission.invoice_requirement_snapshot,
            },
            label: format!("第 {} 次提交", submission.submission_no),
            working_copy: None,
        })
    }
}
