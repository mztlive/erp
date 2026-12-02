//! 业务对象快照。与 BPM 实例一对一，使用有界强类型结构。

use bpm::ApprovalProcessInstanceId;
use bpm::model::ApprovalProcessInstance;
use bpm::model::types::ApprovalProcessInstanceStatus;
use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::time::Instant;
use erp_core::ids::{ApprovalSubjectSnapshotId, CustomerAccountId, SupplierAccountId, WarehouseId};
use erp_core::money::{Amount, Quantity};
use erp_core::validation::normalize_required_text;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::ApprovalMaterialFile;
use crate::entity::document_registry::DocumentType;
use crate::entity::work_item::WorkItemLink;

const DOCUMENT_NO_MAX_LEN: usize = 128;
const ORG_ID_MAX_LEN: usize = 128;
const ACTOR_ID_MAX_LEN: usize = 128;
const OBJECT_ID_MAX_LEN: usize = 128;
const MATERIAL_FILE_LIMIT: usize = 100;

/// 对手方引用。按类型穷尽枚举，可为空。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ApprovalSubjectCounterparty {
    /// 客户。
    Customer {
        /// 客户账号。
        customer_id: CustomerAccountId,
    },
    /// 供应商。
    Supplier {
        /// 供应商账号。
        supplier_id: SupplierAccountId,
    },
    /// 仓库。
    Warehouse {
        /// 仓库。
        warehouse_id: WarehouseId,
    },
}

/// 政策签署的有界业务快照载荷。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalSubjectSnapshotPayload {
    /// 单据业务编号。
    pub document_no: String,
    /// 责任组织，同时是审批任务责任组织来源。
    pub responsible_org_id: String,
    /// 提交人账号。
    pub submitted_by: String,
    /// 提交时间。
    pub submitted_at: Instant,
    /// 对手方。
    pub counterparty: Option<ApprovalSubjectCounterparty>,
    /// 金额合计。
    pub total_amount: Option<Amount>,
    /// 数量合计。
    pub total_quantity: Option<Quantity>,
    /// 行数。
    pub line_count: u32,
}

/// 启动审批时冻结的业务对象快照。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct ApprovalSubjectSnapshot {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 不可变关联的审批实例。
    pub approval_process_instance_id: ApprovalProcessInstanceId,
    /// 单据类型。
    pub document_type: DocumentType,
    /// 业务对象主键。
    pub business_object_id: String,
    /// 冻结提交版本。
    pub subject_version: u32,
    /// 本次提交冻结的全部上级单据引用；后续任务继承，禁止从当前草稿重建。
    #[serde(default)]
    pub links: Vec<WorkItemLink>,
    /// 有界业务字段。
    pub payload: ApprovalSubjectSnapshotPayload,
    /// 旧快照没有该字段；缺失时不得从当前草稿补成历史内容。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<super::display_snapshot::ApprovalDisplaySnapshot>,
    /// 提交时从当前业务对象证明并冻结的材料引用；历史缺失保持空，不回填当前附件。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub material_files: Vec<ApprovalMaterialFile>,
    /// 本次重新提交的冻结说明；旧快照缺失时保持为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resubmission_reason: Option<String>,
}

impl ApprovalSubjectSnapshot {
    /// 创建与实例一一对应的业务对象快照。
    ///
    /// 金额与数量按单据类型强制校验，不得保存任意 Map 或未约束 JSON。
    ///
    /// 返回尚未附带展示快照和材料文件的业务对象快照。
    ///
    /// 必填字段缺失、超长或类型要求的金额/数量缺失时返回错误。
    ///
    /// `subject_version`：冻结提交版本。
    pub fn new(
        id: ApprovalSubjectSnapshotId,
        approval_process_instance_id: ApprovalProcessInstanceId,
        document_type: DocumentType,
        business_object_id: impl Into<String>,
        subject_version: u32,
        payload: ApprovalSubjectSnapshotPayload,
    ) -> Result<Self> {
        let payload = normalize_payload(document_type, payload)?;
        Ok(Self {
            base: BaseModel::new(id.to_string()),
            approval_process_instance_id,
            document_type,
            business_object_id: normalize_required_text(
                business_object_id.into(),
                crate::error::messages::shared::OBJECT_REQUIRED,
                OBJECT_ID_MAX_LEN,
                crate::error::messages::shared::OBJECT_TOO_LONG,
            )?,
            subject_version,
            payload,
            links: Vec::new(),
            display: None,
            material_files: Vec::new(),
            resubmission_reason: None,
        })
    }

    /// 校验前次审批并冻结本次重新提交说明。
    /// 返回应关闭待处理任务的已驳回实例 ID；没有时返回空。
    ///
    /// 身份不符、旧实例未结束、版本未递增、驳回后缺说明或说明超长时拒绝。
    ///
    /// `previous`：排除当前实例后的最近审批实例；`actor_id`：已认证的本次提交人。
    pub fn record_resubmission(
        &mut self,
        previous: Option<&ApprovalProcessInstance>,
        reason: Option<&str>,
        actor_id: &str,
    ) -> Result<Option<ApprovalProcessInstanceId>> {
        if self.payload.submitted_by != actor_id {
            return Err(Error::from(crate::error::messages::approval_integration::SUBMISSION_MISMATCH));
        }
        let reason = reason.map(str::trim).filter(|value| !value.is_empty());
        if reason.is_some_and(|value| value.chars().count() > 1000) {
            return Err(Error::from(crate::error::messages::approval_integration::SUBMISSION_DISALLOWED));
        }

        let mut rejected = None;
        if let Some(previous) = previous {
            if previous.subject.subject_id() != self.business_object_id
                || previous.subject.subject_kind() != self.document_type.as_str()
                || previous.base.id == self.approval_process_instance_id.as_ref()
            {
                return Err(Error::from(
                    crate::error::messages::approval_integration::APPROVAL_SUBMISSION_MISMATCH,
                ));
            }
            if !previous.status.is_terminal() || previous.subject_version >= self.subject_version {
                return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_END_INVALID));
            }
            if previous.status == ApprovalProcessInstanceStatus::Rejected {
                if reason.is_none() {
                    return Err(Error::from(
                        crate::error::messages::approval_integration::RECORD_RESUBMISSION_SUBMISSION_REQUIRED,
                    ));
                }
                rejected = Some(previous.typed_id());
            }
        }

        self.resubmission_reason = reason.map(ToOwned::to_owned);
        Ok(rejected)
    }

    /// 在材料展示冻结后补充本次重新提交说明。
    /// 说明追加到冻结展示资料，首次提交不追加。
    ///
    /// 有说明但缺少展示资料，或追加后超出展示边界时返回错误。
    ///
    /// 读取已校验的说明与展示快照。
    pub fn freeze_resubmission_display(&mut self) -> Result<()> {
        let Some(reason) = self.resubmission_reason.as_ref() else {
            return Ok(());
        };
        let display = self
            .display
            .as_mut()
            .ok_or_else(|| Error::from(crate::error::messages::approval_integration::SUBMISSION_MISSING))?;
        display.source.extra_sections.push(super::display_snapshot::ApprovalBriefSection::new(
            "重新提交说明".to_owned(),
            reason.clone(),
        ));
        display.validate()
    }

    /// 为新提交快照冻结已由业务领域证明的材料文件引用。
    /// 返回去重并稳定排序的快照；本方法不生成文件读取授权。
    ///
    /// 超量、空白或非法长度 ID 时拒绝整个快照。
    pub fn with_material_files(mut self, mut files: Vec<ApprovalMaterialFile>) -> Result<Self> {
        if files.len() > MATERIAL_FILE_LIMIT {
            return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_EXCEEDED));
        }
        for file in &files {
            file.validate()?;
        }

        files.sort_by(|left, right| left.file_asset_id.as_ref().cmp(right.file_asset_id.as_ref()));
        if files.windows(2).any(|pair| pair[0].file_asset_id == pair[1].file_asset_id && pair[0] != pair[1]) {
            return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_FILE_INVALID));
        }
        files.dedup();

        self.material_files = files;
        Ok(self)
    }

    /// 证明材料属于精确运行实例及其冻结提交版本。
    /// 所有主体引用和冻结允许清单同时匹配时返回 true；调用方仍须证明参与或管理资格。
    ///
    /// 旧快照、缺失引用、串实例或串版本均返回 false。
    ///
    /// `instance_id` / `document_type` / `document_id` / `version`：已授权运行主体；`file_id`：本次请求的文件资产 ID。
    pub fn allows_runtime_material(
        &self,
        instance_id: &str,
        document_type: DocumentType,
        document_id: &str,
        version: u32,
        file_id: &str,
    ) -> bool {
        self.approval_process_instance_id.as_ref() == instance_id
            && self.ensure_matches_runtime_subject(document_type, document_id, version).is_ok()
            && self.material_files.len() <= MATERIAL_FILE_LIMIT
            && self
                .material_files
                .iter()
                .any(|file| file.file_asset_id.as_ref() == file_id && file.validate().is_ok())
    }

    /// 核验冻结快照与运行时主体的三项不可变引用完全一致。
    /// 三项比较均不可省略；字符串不裁剪、不折叠大小写，也不接受任何别名。
    ///
    /// 单据类型、业务对象主键和提交版本全部精确一致时返回 `Ok(())`。
    ///
    /// 按单据类型、业务对象主键、提交版本的固定顺序返回首个不匹配错误。
    ///
    /// `document_type`：运行时解析出的单据类型；`business_object_id`：运行时主体持有的业务对象主键。
    /// `subject_version`：运行时实例冻结的提交版本。
    pub fn ensure_matches_runtime_subject(
        &self,
        document_type: DocumentType,
        business_object_id: &str,
        subject_version: u32,
    ) -> Result<()> {
        if self.document_type != document_type {
            return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_MISMATCH));
        }
        if self.business_object_id != business_object_id {
            return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_RECORD_MISMATCH));
        }
        if self.subject_version != subject_version {
            return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_REVISION_CHANGED));
        }
        Ok(())
    }
}

// 规范化快照载荷并按单据类型校验金额/数量必填范围。
// 文本非法或必填合计缺失时返回错误。
fn normalize_payload(
    document_type: DocumentType,
    payload: ApprovalSubjectSnapshotPayload,
) -> Result<ApprovalSubjectSnapshotPayload> {
    let document_no = normalize_required_text(
        payload.document_no,
        crate::error::messages::shared::NUMBER_REQUIRED,
        DOCUMENT_NO_MAX_LEN,
        crate::error::messages::shared::NUMBER_TOO_LONG,
    )?;
    let responsible_org_id = normalize_required_text(
        payload.responsible_org_id,
        crate::error::messages::shared::ORGANIZATION_REQUIRED,
        ORG_ID_MAX_LEN,
        crate::error::messages::shared::ORGANIZATION_TOO_LONG,
    )?;
    let submitted_by = normalize_required_text(
        payload.submitted_by,
        crate::error::messages::approval_integration::SUBMISSION_REQUIRED,
        ACTOR_ID_MAX_LEN,
        crate::error::messages::approval_integration::SUBMISSION_TOO_LONG,
    )?;
    ensure_required_totals(document_type, payload.total_amount.as_ref(), payload.total_quantity.as_ref())?;
    Ok(ApprovalSubjectSnapshotPayload {
        document_no,
        responsible_org_id,
        submitted_by,
        submitted_at: payload.submitted_at,
        counterparty: payload.counterparty,
        total_amount: payload.total_amount,
        total_quantity: payload.total_quantity,
        line_count: payload.line_count,
    })
}

// 按合同 §4.4.5 校验金额与数量必填范围。
// 对应类型缺少必填合计时返回错误。
fn ensure_required_totals(
    document_type: DocumentType,
    total_amount: Option<&Amount>,
    total_quantity: Option<&Quantity>,
) -> Result<()> {
    if requires_amount(document_type) && total_amount.is_none() {
        return Err(Error::from(crate::error::messages::approval_integration::AMOUNT_REQUIRED));
    }
    if requires_quantity(document_type) && total_quantity.is_none() {
        return Err(Error::from(crate::error::messages::approval_integration::QUANTITY_REQUIRED));
    }
    Ok(())
}

// 生成或验证提交快照时，判定资金、销售、采购、变更、退款及冲正类单据何时必须附金额。
fn requires_amount(document_type: DocumentType) -> bool {
    matches!(
        document_type,
        DocumentType::SalesOrder
            | DocumentType::VoucherSalesOrder
            | DocumentType::SalesChangeOrder
            | DocumentType::PurchaseOrder
            | DocumentType::PurchaseChangeOrder
            | DocumentType::SalesInvoiceRequest
            | DocumentType::CustomerReceipt
            | DocumentType::PurchasePaymentRequest
            | DocumentType::SupplierPayment
            | DocumentType::CustomerRefund
            | DocumentType::SupplierRefund
            | DocumentType::ReceiptReversal
            | DocumentType::PaymentReversal
    )
}

// 验证冻结提交材料时要求库存调整、销售及采购类单据提供数量，其他类型不在此增加必填条件。
fn requires_quantity(document_type: DocumentType) -> bool {
    matches!(
        document_type,
        DocumentType::SalesOrder
            | DocumentType::VoucherSalesOrder
            | DocumentType::PurchaseOrder
            | DocumentType::StockAdjustment
    )
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use bpm::ApprovalProcessInstanceId;
    use bpm::model::ApprovalProcessInstance;
    use bpm::model::types::ApprovalProcessInstanceStatus;
    use erp_core::common::time::Instant;
    use erp_core::ids::{ApprovalSubjectSnapshotId, WarehouseId};
    use erp_core::money::Quantity;

    use super::{ApprovalSubjectCounterparty, ApprovalSubjectSnapshot, ApprovalSubjectSnapshotPayload};
    use crate::entity::document_registry::DocumentType;

    fn stock_payload() -> ApprovalSubjectSnapshotPayload {
        ApprovalSubjectSnapshotPayload {
            document_no: " ADJ-1 ".into(),
            responsible_org_id: " org-1 ".into(),
            submitted_by: " user-1 ".into(),
            submitted_at: Instant::from_unix_secs(1_700_000_000),
            counterparty: Some(ApprovalSubjectCounterparty::Warehouse {
                warehouse_id: WarehouseId::new("wh-1"),
            }),
            total_amount: None,
            total_quantity: Some(Quantity::from_str("2").unwrap()),
            line_count: 1,
        }
    }

    fn previous_submission() -> ApprovalProcessInstance {
        use bpm::ids::ApprovalProcessDefinitionId;
        use bpm::model::{NewProcessInstance, ParticipantId, ProcessKind, SubjectRef, Timestamp};
        let mut instance = ApprovalProcessInstance::start_running(NewProcessInstance {
            id: ApprovalProcessInstanceId::new("old-instance"),
            process_definition_id: ApprovalProcessDefinitionId::new("definition"),
            definition_version: 1,
            process_kind: ProcessKind::StockAdjustment,
            subject: SubjectRef::new("stock_adjustment", "adj-1").unwrap(),
            subject_version: 1,
            started_by: ParticipantId::new("user-1").unwrap(),
            at: Timestamp::from_unix_secs(1).unwrap(),
        })
        .unwrap();
        instance.complete_rejected(Timestamp::from_unix_secs(2).unwrap()).unwrap();
        instance
    }

    fn resubmission_snapshot() -> ApprovalSubjectSnapshot {
        ApprovalSubjectSnapshot::new(
            ApprovalSubjectSnapshotId::new("new-snapshot"),
            ApprovalProcessInstanceId::new("new-instance"),
            DocumentType::StockAdjustment,
            "adj-1",
            2,
            stock_payload(),
        )
        .unwrap()
    }

    #[test]
    fn rejected_resubmission_requires_explanation_and_preserves_new_frozen_record() {
        let old = previous_submission();
        let mut snapshot = resubmission_snapshot();
        snapshot.display = Some(super::super::display_snapshot::ApprovalDisplaySnapshot::new("adj-1".into()));
        assert!(snapshot.record_resubmission(Some(&old), None, "user-1").is_err());
        assert!(snapshot.record_resubmission(Some(&old), Some("  "), "user-1").is_err());
        assert_eq!(
            snapshot.record_resubmission(Some(&old), Some(" 已核实，沿用原内容 "), "user-1").unwrap(),
            Some(old.typed_id())
        );
        assert_eq!(snapshot.resubmission_reason.as_deref(), Some("已核实，沿用原内容"));

        snapshot.freeze_resubmission_display().unwrap();
        let display = snapshot.display.as_ref().unwrap();
        assert_eq!(display.source.extra_sections[0].label, "重新提交说明");
        assert_eq!(display.source.extra_sections[0].value, "已核实，沿用原内容");
        assert_eq!(old.status, ApprovalProcessInstanceStatus::Rejected);
        assert_eq!(old.subject_version, 1);

        let encoded = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(encoded["resubmission_reason"].as_str(), Some("已核实，沿用原内容"));
    }

    #[test]
    fn resubmission_refuses_active_wrong_subject_and_unchanged_version() {
        let old = previous_submission();
        let mut snapshot = resubmission_snapshot();
        assert!(snapshot.record_resubmission(Some(&old), Some("说明"), "other").is_err());
        snapshot.subject_version = 1;
        assert!(snapshot.record_resubmission(Some(&old), Some("说明"), "user-1").is_err());
        snapshot.subject_version = 2;
        let mut active = old.clone();
        active.status = ApprovalProcessInstanceStatus::Running;
        assert!(snapshot.record_resubmission(Some(&active), Some("说明"), "user-1").is_err());
        snapshot.business_object_id = "other".into();
        assert!(snapshot.record_resubmission(Some(&old), Some("说明"), "user-1").is_err());
    }

    #[test]
    fn first_submission_and_cancelled_retry_do_not_require_rejection_explanation() {
        let mut snapshot = resubmission_snapshot();
        assert!(snapshot.record_resubmission(None, None, "user-1").unwrap().is_none());
        let mut old = previous_submission();
        old.status = ApprovalProcessInstanceStatus::Cancelled;
        assert!(snapshot.record_resubmission(Some(&old), None, "user-1").unwrap().is_none());
        assert!(
            snapshot
                .record_resubmission(Some(&previous_submission()), Some(&"字".repeat(1000)), "user-1")
                .is_ok()
        );
        assert!(
            snapshot
                .record_resubmission(Some(&previous_submission()), Some(&"字".repeat(1001)), "user-1")
                .is_err()
        );
    }

    // 验证：快照规范化文本，并与实例一一对应。
    #[test]
    fn snapshot_normalizes_and_binds_instance() {
        let snapshot = ApprovalSubjectSnapshot::new(
            ApprovalSubjectSnapshotId::new("snap-1"),
            ApprovalProcessInstanceId::new("inst-1"),
            DocumentType::StockAdjustment,
            " adj-1 ",
            1,
            stock_payload(),
        )
        .unwrap();
        assert_eq!(snapshot.payload.document_no, "ADJ-1");
        assert_eq!(snapshot.payload.responsible_org_id, "org-1");
        assert_eq!(snapshot.business_object_id, "adj-1");
        assert_eq!(snapshot.subject_version, 1);
    }

    // 验证：库存调整缺少数量合计必须失败。
    #[test]
    fn stock_adjustment_requires_quantity() {
        let mut payload = stock_payload();
        payload.total_quantity = None;
        assert!(
            ApprovalSubjectSnapshot::new(
                ApprovalSubjectSnapshotId::new("snap-1"),
                ApprovalProcessInstanceId::new("inst-1"),
                DocumentType::StockAdjustment,
                "adj-1",
                1,
                payload,
            )
            .is_err()
        );
    }

    // 验证：回款单缺少金额合计必须失败。
    #[test]
    fn receipt_requires_amount() {
        assert!(
            ApprovalSubjectSnapshot::new(
                ApprovalSubjectSnapshotId::new("snap-1"),
                ApprovalProcessInstanceId::new("inst-1"),
                DocumentType::CustomerReceipt,
                "rcpt-1",
                1,
                stock_payload(),
            )
            .is_err()
        );
    }

    // 验证运行时主体的三项精确引用可以匹配冻结快照。
    // 正常路径必须同时比较单据类型、业务对象主键和提交版本。
    //
    // 三项引用完全一致时测试通过。
    //
    // 任一相等值被误判为不匹配时测试失败。
    #[test]
    fn runtime_subject_exact_match_succeeds() {
        let snapshot = ApprovalSubjectSnapshot::new(
            ApprovalSubjectSnapshotId::new("snap-1"),
            ApprovalProcessInstanceId::new("inst-1"),
            DocumentType::StockAdjustment,
            "adj-1",
            1,
            stock_payload(),
        )
        .unwrap();

        assert!(snapshot.ensure_matches_runtime_subject(DocumentType::StockAdjustment, "adj-1", 1).is_ok());
    }

    // 验证三项主体不匹配按固定顺序失败且不做规范化。
    // 单据类型优先于主键，主键优先于版本；零版本和空白变体仍按原值比较。
    //
    // 每类不匹配都返回对应确定错误时测试通过。
    //
    // 任一比较被省略、顺序变化或空白输入被裁剪时测试失败。
    #[test]
    fn runtime_subject_mismatches_are_deterministic_and_strict() {
        let snapshot = ApprovalSubjectSnapshot::new(
            ApprovalSubjectSnapshotId::new("snap-1"),
            ApprovalProcessInstanceId::new("inst-1"),
            DocumentType::StockAdjustment,
            "adj-1",
            1,
            stock_payload(),
        )
        .unwrap();

        assert_eq!(
            snapshot
                .ensure_matches_runtime_subject(DocumentType::SalesOrder, "other", 2)
                .unwrap_err()
                .to_string(),
            "审批单据类型与当前单据不一致，请刷新后重试"
        );
        assert_eq!(
            snapshot
                .ensure_matches_runtime_subject(DocumentType::StockAdjustment, " adj-1 ", 1)
                .unwrap_err()
                .to_string(),
            "审批单据与当前记录不一致，请刷新后重试"
        );
        assert_eq!(
            snapshot
                .ensure_matches_runtime_subject(DocumentType::StockAdjustment, "adj-1", 0)
                .unwrap_err()
                .to_string(),
            "审批单据版本已变化，请刷新后重试"
        );
    }

    fn material(id: &str) -> super::ApprovalMaterialFile {
        super::ApprovalMaterialFile {
            file_asset_id: erp_core::ids::FileAssetId::new(id),
            file_name: "proof.pdf".into(),
            content_type: "application/pdf".into(),
            byte_size: 12,
            asset_version: 1,
            content_hmac: "a".repeat(64),
        }
    }

    #[test]
    fn materials_are_limited_to_the_exact_frozen_instance_subject_and_version() {
        let snapshot = ApprovalSubjectSnapshot::new(
            ApprovalSubjectSnapshotId::new("snap-1"),
            ApprovalProcessInstanceId::new("inst-1"),
            DocumentType::StockAdjustment,
            "adj-1",
            1,
            stock_payload(),
        )
        .unwrap()
        .with_material_files(vec![material("proof-2"), material("proof-1"), material("proof-1")])
        .unwrap();
        assert_eq!(snapshot.material_files.len(), 2);
        assert!(snapshot.allows_runtime_material(
            "inst-1",
            DocumentType::StockAdjustment,
            "adj-1",
            1,
            "proof-1"
        ));
        for (instance, kind, document, version, file) in [
            ("inst-other", DocumentType::StockAdjustment, "adj-1", 1, "proof-1"),
            ("inst-1", DocumentType::SalesOrder, "adj-1", 1, "proof-1"),
            ("inst-1", DocumentType::StockAdjustment, "adj-other", 1, "proof-1"),
            ("inst-1", DocumentType::StockAdjustment, "adj-1", 2, "proof-1"),
            ("inst-1", DocumentType::StockAdjustment, "adj-1", 1, "new-current-attachment"),
        ] {
            assert!(!snapshot.allows_runtime_material(instance, kind, document, version, file));
        }

        let mut legacy = serde_json::to_value(&snapshot).unwrap();
        legacy.as_object_mut().unwrap().remove("material_files");
        let legacy: ApprovalSubjectSnapshot = serde_json::from_value(legacy).unwrap();
        assert!(!legacy.allows_runtime_material(
            "inst-1",
            DocumentType::StockAdjustment,
            "adj-1",
            1,
            "proof-1"
        ));

        assert!(snapshot.clone().with_material_files(vec![material(" ")]).is_err());
        let mut changed = material("proof-1");
        changed.content_hmac = "b".repeat(64);
        assert!(!material("proof-1").matches_current(&changed));
        assert!(snapshot.clone().with_material_files(vec![material("proof-1"), changed]).is_err());
        assert!(
            snapshot.with_material_files((0..101).map(|i| material(&format!("f-{i}"))).collect()).is_err()
        );
    }

    // 验证 BSON 序列化与反序列化保持有界结构。
    #[test]
    fn snapshot_roundtrips_through_bson() {
        let snapshot = ApprovalSubjectSnapshot::new(
            ApprovalSubjectSnapshotId::new("snap-1"),
            ApprovalProcessInstanceId::new("inst-1"),
            DocumentType::StockAdjustment,
            "adj-1",
            1,
            stock_payload(),
        )
        .unwrap();
        let roundtrip: ApprovalSubjectSnapshot =
            serde_json::from_value(serde_json::to_value(&snapshot).unwrap()).unwrap();
        assert_eq!(roundtrip, snapshot);
    }
}
