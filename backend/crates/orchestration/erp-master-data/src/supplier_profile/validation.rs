//! 供应商资料输入校验、附件引用解析与事务恢复。

use std::collections::HashSet;

use application_core::AuditActor;
use erp_audit::execution::recover_command;
use erp_core::ids::PartyId;
use erp_party::PartyExt;
use erp_supplier::{
    QualificationAttachmentSensitivity, SaveSupplierProfileRequest, SupplierProfileQualificationInput,
    SupplierQualificationSelection, validate_profile_selection,
};
use erp_support::{FileAssetExt, PendingAttachmentBatch, SensitivityClass};
use persistence_core::{Executor, Transactional};

use super::commands::SupplierCommandTarget;
use super::{SupplierProfileProcess, SupplierProfileWithAssetsResult};
use crate::{Error, Result};

impl SupplierProfileProcess {
    // 供应商资料写入可能已提交时，以原命令目标、幂等键和指纹在新快照重新授权并只读查证。
    //
    // transaction 为原事务结果，key、fingerprint 为原请求身份，target 为原写命令目标，actor 为当前操作人。
    //
    // 已知结果直接返回；可疑提交仅在原命令重新授权后回读稳定结果。
    //
    // 不可恢复错误保持原语义；恢复时授权、请求核对或数据库读取失败时拒绝。
    pub(super) async fn resolve_transaction_result_with_assets(
        &self,
        transaction: Result<SupplierProfileWithAssetsResult>,
        key: &str,
        target: &SupplierCommandTarget,
        fingerprint: &str,
        actor: &AuditActor,
    ) -> Result<SupplierProfileWithAssetsResult> {
        match transaction {
            Err(error) if error.command_may_have_committed() => {
                let assets_committed = matches!(&error, Error::OutcomeUnknown(_));
                let this = self.clone();
                let actor = actor.clone();
                let key = key.to_owned();
                let target = target.clone();
                let fingerprint = fingerprint.to_owned();

                let recovered = self
                    .db
                    .client()
                    .with_transaction(move |executor| {
                        Box::pin(async move {
                            this.replay_command(&key, &target, &fingerprint, &actor, executor).await
                        })
                    })
                    .await
                    .map(|view| view.map(|view| SupplierProfileWithAssetsResult { view, assets_committed }));
                recover_command(error, recovered)
            },
            other => other,
        }
    }

    // 校验签约或付款主体存在且启用。
    //
    // `party_id`：待引用的企业主体 ID。
    //
    // 主体存在且启用时返回 `Ok(())`。
    //
    // 主体不存在、已停用或仓储查询失败时返回错误。
    pub(super) async fn ensure_party_active(
        &self,
        party_id: &PartyId,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let party = self
            .db
            .party()
            .party(party_id, executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_profile::payment_not_found)?;

        if party.company_profile.is_none() {
            return Err(crate::errors::messages::supplier_profile::payment_maintenance_required());
        }
        if !party.is_active() {
            return Err(crate::errors::messages::supplier_profile::payment_blocked());
        }
        Ok(())
    }

    // 校验资质附件存在且敏感级别符合附件用途。
    //
    // `qualifications`：根资料命令提交的资质集合；`pending_assets`：同命令待登记的文件资产。
    //
    // 全部附件存在且满足资质类型最低敏感级别时返回 `Ok(())`。
    //
    // 附件不存在、敏感级别不足或仓储查询失败时返回错误。
    pub(super) async fn ensure_attachment_references(
        &self,
        qualifications: &[SupplierProfileQualificationInput],
        pending_assets: &dyn PendingAttachmentBatch,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        for qualification in qualifications {
            let Some(attachment_id) = qualification.attachment_id.as_ref() else {
                continue;
            };

            let sensitivity = match pending_assets.sensitivity(attachment_id) {
                Some(sensitivity) => sensitivity,
                None => {
                    self.db
                        .file_assets()
                        .find_by_id(attachment_id.as_ref(), executor)
                        .await?
                        .ok_or_else(crate::errors::messages::supplier_profile::attachment_not_found)?
                        .sensitivity_class
                },
            };
            let sensitivity = match sensitivity {
                SensitivityClass::General => QualificationAttachmentSensitivity::General,
                SensitivityClass::Sensitive => QualificationAttachmentSensitivity::Sensitive,
                SensitivityClass::HighlySensitive => QualificationAttachmentSensitivity::HighlySensitive,
            };
            if !qualification.qualification_type.accepts_attachment_sensitivity(sensitivity) {
                return Err(crate::errors::messages::supplier_profile::attachment_invalid());
            }
        }
        Ok(())
    }

    // 校验根资料能力与资质选择关系。
    //
    // `req`：已通过 DTO 格式校验的根资料命令。
    //
    // 能力、资质身份唯一且资质仅引用已勾选能力时返回 `Ok(())`。
    //
    // 任一纯领域选择规则不满足时返回校验错误。
    pub(super) fn ensure_unique_inputs(&self, req: &SaveSupplierProfileRequest) -> Result<()> {
        let qualifications: Vec<SupplierQualificationSelection<'_>> = req
            .qualifications
            .iter()
            .map(|qualification| SupplierQualificationSelection {
                qualification_type: qualification.qualification_type,
                certificate_no: &qualification.certificate_no,
                capability_codes: &qualification.capability_codes,
            })
            .collect();
        validate_profile_selection(&req.capability_codes, &qualifications)
            .map_err(|error| Error::ValidationError(error.to_string()))
    }
}

// 解析供应商根命令中的临时资质文件引用，并把命中的临时 ID 换成正式 ID。
//
// `req`：根资料请求，资质附件 ID 会被就地替换；`pending_assets`：同一次命令待登记的文件。
//
// 本次命令实际用到的临时文件 ID。
//
// 临时引用无法解析时返回 `pending_assets` 的错误。
pub(super) fn resolve_supplier_file_references(
    req: &mut SaveSupplierProfileRequest,
    pending_assets: &dyn PendingAttachmentBatch,
) -> Result<HashSet<String>> {
    let mut used = HashSet::new();
    for qualification in &mut req.qualifications {
        if let Some(attachment_id) = qualification.attachment_id.as_mut() {
            pending_assets.resolve_id(attachment_id, &mut used)?;
        }
    }
    Ok(used)
}

// 校验敏感事实行归属于令牌限定供应商的 Party。
//
// `actual`：事实行上的主体 ID；`expected`：令牌供应商的主体 ID。
//
// 两者相同时无额外值。
//
// 主体不一致时返回校验错误。
pub(super) fn ensure_sensitive_party(actual: &PartyId, expected: &PartyId) -> Result<()> {
    if actual != expected {
        return Err(crate::errors::messages::supplier_profile::supplier_invalid());
    }
    Ok(())
}
