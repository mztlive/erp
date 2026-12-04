//! 供应商资料命令的附件校验和回执视图。
//!
//! 跨主体、附件与审计的创建与更新事务由 `erp-master-data::supplier_profile` 编排。

use erp_core::ids::FileAssetId;
use erp_support::{FileAssetExt, SensitivityClass};
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::dto::supplier::SupplierProfileMutationView;
use crate::entity::supplier::{QualificationType, SupplierProfileCommand};
use crate::error::messages::profile::{attachment_invalid, attachment_not_found};

/// 核对资质附件的敏感级别。优先使用本次待登记附件的级别，否则沿原执行器查询既有资产。
/// 附件不存在、级别不足或查询失败时返回错误。
pub async fn ensure_qualification_attachment(
    db: &Database,
    qualification_type: QualificationType,
    attachment_id: &FileAssetId,
    pending_sensitivity: Option<SensitivityClass>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let sensitivity = match pending_sensitivity {
        Some(sensitivity) => sensitivity,
        None => {
            db.file_assets()
                .find_by_id(attachment_id.as_ref(), executor)
                .await?
                .ok_or_else(attachment_not_found)?
                .sensitivity_class
        },
    };
    if !qualification_type.accepts_attachment_sensitivity(sensitivity) {
        return Err(attachment_invalid());
    }
    Ok(())
}

/// 将命令实体转换为稳定 HTTP 结果。
/// 返回与原 HTTP 契约一致的稳定业务视图。
pub fn command_view(command: SupplierProfileCommand) -> SupplierProfileMutationView {
    SupplierProfileMutationView {
        supplier_id: command.supplier_id,
        supplier_no: command.supplier_no,
        revision_id: command.revision_id,
        revision_no: command.revision_no,
        supplier_version: command.supplier_version,
        effective_from: command.effective_from.to_string(),
        recorded_at: command.base.created_at,
        change_reason: command.change_reason,
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::BusinessDate;
    use erp_core::ids::FileAssetId;
    use erp_support::SensitivityClass;
    use mongodb::Client;
    use persistence_core::{Executor, testing::SnapshotExecutor};

    use super::{command_view, ensure_qualification_attachment};
    use crate::Error;
    use crate::dto::supplier::SaveSupplierProfileRequest;
    use crate::entity::supplier::{
        InvoiceType, QualificationType, ReconciliationCycle, SettlementMode, SupplierProfileCommand,
        SupplierProfileCommandData,
    };

    #[tokio::test]
    async fn staged_attachment_is_validated_without_a_repository_read() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("supplier_attachment_test");
        let mut executor = SnapshotExecutor::default();
        let snapshot = executor.boundary().unwrap();
        let id = FileAssetId::new("pending-file");

        assert!(matches!(
            ensure_qualification_attachment(
                &db, QualificationType::LegalPersonId, &id, Some(SensitivityClass::Sensitive), &mut executor,
            ).await,
            Err(Error::ValidationError(message)) if message == "资质附件敏感级别不足，请按敏感资料重新上传"
        ));
        ensure_qualification_attachment(
            &db,
            QualificationType::LegalPersonId,
            &id,
            Some(SensitivityClass::HighlySensitive),
            &mut executor,
        )
        .await
        .unwrap();
        assert!(snapshot.is_current(&executor));
    }

    #[test]
    fn command_replay_is_bound_to_supplier_and_fingerprint_stable() {
        const FP1: &str = "0000000000000000000000000000000000000000000000000000000000000000";
        const FP1_V1: &str = "sha256-v1:0000000000000000000000000000000000000000000000000000000000000000";
        const FP2: &str = "1111111111111111111111111111111111111111111111111111111111111111";
        let command = SupplierProfileCommand::new(
            "command-1",
            SupplierProfileCommandData {
                idempotency_key: "key-1".to_string(),
                operation: "update".to_string(),
                request_fingerprint: FP1.to_string(),
                supplier_id: "supplier-1".to_string(),
                supplier_no: "SUP-1".to_string(),
                revision_id: "revision-1".to_string(),
                revision_no: 2,
                supplier_version: 3,
                effective_from: BusinessDate::from_ymd(2026, 1, 1).unwrap(),
                change_reason: "修订".to_string(),
            },
        )
        .unwrap();

        assert!(command.ensure_replayable("update", Some("supplier-1"), FP1).is_ok());
        assert!(command.ensure_replayable("update", Some("supplier-1"), FP1_V1).is_ok());

        let replayed = command_view(command.clone());
        assert_eq!(replayed.effective_from, "2026-01-01");
        assert_eq!(replayed.recorded_at, command.base.created_at);
        assert_eq!(replayed.change_reason, "修订");

        assert!(command.ensure_replayable("update", Some("supplier-2"), FP1).is_err());
        assert!(command.ensure_replayable("update", Some("supplier-1"), FP2).is_err());
        assert!(command.ensure_replayable("create", Some("supplier-1"), FP1).is_err());

        assert!(SupplierProfileCommand::ensure_version(3, 3).is_ok());
        assert!(SupplierProfileCommand::ensure_version(3, 2).is_err());
        assert!(matches!(
            SupplierProfileCommand::required_update_version(None, "主体"),
            Err(e) if e.to_string().contains("版本不能为空")
        ));
        assert_eq!(
            SupplierProfileCommand::required_create_identity(Some(" SUP-001 "), "供应商编号").unwrap(),
            "SUP-001"
        );

        let req1 = SaveSupplierProfileRequest {
            idempotency_key: "key-1".to_string(),
            party_no: Some("PARTY-1".to_string()),
            supplier_no: Some("SUP-1".to_string()),
            expected_party_version: None,
            expected_supplier_version: None,
            legal_name: "示例".to_string(),
            short_name: None,
            unified_credit_code: None,
            contact: None,
            clear_contact: false,
            address: None,
            clear_address: false,
            tax_no: None,
            clear_tax_profile: false,
            bank_account: None,
            bank_routing_number: None,
            clear_bank_account: false,
            settlement_mode: SettlementMode::Prepayment,
            reconciliation_cycle: ReconciliationCycle::Monthly,
            payment_term_snapshot: "PREPAY_30".to_string(),
            business_category: None,
            invoice_type: InvoiceType::VatSpecial,
            invoice_tax_rate: Some(erp_core::money::Rate::from_str("0.13").unwrap()),
            invoice_tax_rates: None,
            signing_entity_party_id: erp_core::ids::PartyId::new("party-1"),
            payment_entity_party_id: erp_core::ids::PartyId::new("party-2"),
            maintainer_user_id: Some("buyer-1".to_string()),
            capability_owners: vec![],
            capability_codes: Vec::new(),
            qualifications: Vec::new(),
            rating: None,
            effective_from: BusinessDate::from_ymd(2026, 1, 1).unwrap(),
            change_reason: "首次".to_string(),
        };
        let req2 = req1.clone();
        assert_eq!(req1.fingerprint().unwrap(), req2.fingerprint().unwrap());
        let mut other = req1.clone();
        other.legal_name = "其他".to_string();
        assert_ne!(req1.fingerprint().unwrap(), other.fingerprint().unwrap());
    }
}
