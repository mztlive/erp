//! 历史原审核依据只能按不可变提交身份读取，不能以当前申请资料代替。

use application_core::AuditActor;
use erp_finance::entity::payable::PurchasePaymentRequest;
use erp_finance::repository::PurchasePaymentRequestSnapshotExt;
use erp_permissions::purchase_payment_request as payment_permissions;
use persistence_core::{Executor, Transactional};

use super::access::PaymentReadScope;
use super::previews::frozen_previews;
use super::{
    PaymentRequestMaterialReference, PurchasePaymentRequestReadService, PurchasePaymentRequestSubmissionView,
};
use crate::Result;

impl PurchasePaymentRequestReadService {
    /// 处理付款申请不可变提交时，给出指定提交版本的完整原审核材料，重新提交不得改变旧结果。
    ///
    /// # 参数
    /// * `actor` / `id` / `version` - 当前身份、申请及精确提交版本。
    ///
    /// # 返回
    /// 返回完整原始金额、来源预览、脱敏账户和冻结附件。
    ///
    /// # 错误
    /// 任一历史采购来源不可读、版本缺失或冻结关系不一致时拒绝。
    pub async fn submission(
        &self,
        actor: &AuditActor,
        id: &str,
        version: u32,
    ) -> Result<PurchasePaymentRequestSubmissionView> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (request, scope) = this.authorized_submission(&actor, &id, version, executor).await?;

                    let (purchase_previews, sales_previews) =
                        frozen_previews(&request.lines, &request.payer_party_id)?;
                    let attachments = this.attachments(&request, executor).await?;

                    scope.deliver(executor).await?;
                    Ok(PurchasePaymentRequestSubmissionView {
                        request,
                        purchase_previews,
                        sales_previews,
                        attachments,
                    })
                })
            })
            .await
    }

    /// 确定付款申请不可变提交的适用条件时，历史下载沿历史逐采购资格及精确提交冻结文件版本复验。
    ///
    /// # 参数
    /// * `actor` / `id` / `version` / `asset_id` - 当前身份、申请、提交版本和文件。
    ///
    /// # 返回
    /// 返回历史文件下载前后可比较的关系证明。
    ///
    /// # 错误
    /// 历史资格失效、文件不在原清单或治理/内容版本改变时拒绝。
    pub async fn require_submission_material(
        &self,
        actor: &AuditActor,
        id: &str,
        version: u32,
        asset_id: &str,
    ) -> Result<PaymentRequestMaterialReference> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        let asset_id = asset_id.to_owned();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (request, scope) = this.authorized_submission(&actor, &id, version, executor).await?;
                    let material = this.material(&request, &asset_id, executor).await?;
                    scope.deliver(executor).await?;
                    Ok(material)
                })
            })
            .await
    }

    async fn authorized_submission(
        &self,
        actor: &AuditActor,
        id: &str,
        version: u32,
        executor: &mut dyn Executor,
    ) -> Result<(PurchasePaymentRequest, PaymentReadScope)> {
        let scope = self.source_scope(actor, &payment_permissions::DETAIL, executor).await?;
        let request = self
            .db
            .purchase_payment_request_snapshots()
            .find_for_version(id, version, executor)
            .await?
            .filter(|snapshot| {
                snapshot.request_id == id
                    && snapshot.request.base.id == id
                    && snapshot.request.submission_version == version
                    && snapshot.request.approval_instance_id.as_deref()
                        == Some(snapshot.approval_instance_id.as_str())
            })
            .map(|snapshot| snapshot.request)
            .ok_or_else(crate::errors::payment_submission_not_visible)?;

        if !self.readable(&request, &scope, executor).await? {
            return Err(crate::errors::payment_submission_not_visible());
        }
        Ok((request, scope))
    }
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;
    use erp_identity::testing::unavailable_authorization;
    use mongodb::Client;
    use persistence_core::testing::SnapshotExecutor;

    use super::*;
    use crate::Error;

    #[tokio::test]
    async fn historical_submission_authorization_failure_stops_before_frozen_request_reads() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("payment_request_submission_qualification");
        let service = PurchasePaymentRequestReadService::new(db, unavailable_authorization());
        let actor = AuditActor::new("reader".into(), "reader".into(), AccountKind::Admin);
        let result = service
            .authorized_submission(&actor, "historical-request", 3, &mut SnapshotExecutor::default())
            .await;
        assert!(matches!(result, Err(Error::Internal(reason)) if reason == "测试授权设施不可用"));
    }
}
