//! 不可变结算来源证据批次。

use std::collections::HashSet;

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::{SupplierAccountId, SupplierFulfillmentItemId};
use erp_core::validation::normalize_required_text;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::{
    ACTOR_MAX_LEN, BILL_VALUE_MAX_LEN, COMMAND_ID_MAX_LEN, EVIDENCE_REFERENCE_MAX_LEN, MAX_LINES,
    POLICY_VALUE_MAX_LEN, SettlementPeriod, SupplierSettlementSourceEvidenceLine, TIMEZONE_MAX_LEN,
    normalize_hash,
};
use crate::entity::supplier_settlement::statement_digest_parts;

/// 不可变结算来源证据批次创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierSettlementSourceEvidenceData {
    /// 客户端稳定请求 ID。
    pub request_id: String,
    /// 供应商。
    pub supplier_id: SupplierAccountId,
    /// 结算期间开始（含）。
    pub period_start: BusinessDate,
    /// 结算期间结束（含）。
    pub period_end: BusinessDate,
    /// 供应商结算期间策略。
    pub period_policy_id: String,
    /// 期间策略冻结版本。
    pub period_policy_version: String,
    /// 期间策略时区。
    pub timezone: String,
    /// 同一供应商、期间和策略下单调递增的来源版本。
    pub source_version: u64,
    /// 外部账单号。
    pub external_bill_no: String,
    /// 外部账单版本。
    pub external_bill_version: String,
    /// 外部账单头证据引用。
    pub external_bill_evidence_reference_id: String,
    /// 逐行来源证据。
    pub lines: Vec<SupplierSettlementSourceEvidenceLine>,
    /// 本批次覆盖的正式事实水位。
    pub source_as_of: Instant,
    /// 记录人。
    pub recorded_by: String,
    /// 覆盖本批次全部输入与服务端派生金额的摘要。
    pub source_hash: String,
    /// 仅覆盖客户端强命令的幂等指纹。
    pub request_hash: String,
}

impl SupplierSettlementSourceEvidenceData {
    /// 计算覆盖批次身份、策略、账单与全部冻结行的稳定来源摘要。
    /// 摘要排除请求 ID、幂等键、记录人和记录时间，只覆盖可复核的业务事实；行、事实类别和证据引用均按稳定
    /// 顺序编码，调用顺序不影响结果。
    /// 返回 64 位小写 SHA-256 十六进制摘要。
    pub fn canonical_source_hash(&self) -> String {
        let mut parts = vec![
            "supplier-settlement-authoritative-source-v1".to_string(),
            self.supplier_id.to_string(),
            self.period_start.to_string(),
            self.period_end.to_string(),
            self.period_policy_id.trim().to_string(),
            self.period_policy_version.trim().to_string(),
            self.timezone.trim().to_string(),
            self.source_version.to_string(),
            self.external_bill_no.trim().to_string(),
            self.external_bill_version.trim().to_string(),
            self.external_bill_evidence_reference_id.trim().to_string(),
        ];

        let mut lines = self.lines.iter().collect::<Vec<_>>();
        lines.sort_by(|left, right| {
            left.supplier_fulfillment_item_id.as_ref().cmp(right.supplier_fulfillment_item_id.as_ref())
        });
        for line in lines {
            append_line_digest_parts(&mut parts, line);
        }
        statement_digest_parts(&parts)
    }
}

/// 不可变结算来源证据批次。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct SupplierSettlementSourceEvidence {
    #[serde(flatten)]
    pub base: BaseModel,
    pub request_id: String,
    pub supplier_id: SupplierAccountId,
    pub period_start: BusinessDate,
    pub period_end: BusinessDate,
    pub period_policy_id: String,
    pub period_policy_version: String,
    pub timezone: String,
    pub source_version: u64,
    pub external_bill_no: String,
    pub external_bill_version: String,
    pub external_bill_evidence_reference_id: String,
    pub lines: Vec<SupplierSettlementSourceEvidenceLine>,
    pub source_as_of: Instant,
    pub recorded_by: String,
    pub source_hash: String,
    pub request_hash: String,
}

impl SupplierSettlementSourceEvidence {
    /// 校验来源命令没有重复提交同一履约明细。
    /// 全部明细主键唯一时返回 `Ok(())`。
    /// 存在重复履约明细时返回领域错误。
    pub fn ensure_unique_item_ids(item_ids: &[SupplierFulfillmentItemId]) -> Result<()> {
        let mut unique = HashSet::with_capacity(item_ids.len());
        if item_ids.iter().any(|item_id| !unique.insert(item_id)) {
            return Err(Error::from(crate::error::messages::supplier_settlement::SOURCE_SUPPLIER_DUPLICATE));
        }
        Ok(())
    }

    /// 核对候选来源版本严格高于当前批次。
    /// 候选版本更高时返回 `Ok(())`。
    /// 候选版本小于等于当前版本时返回领域错误。
    pub fn ensure_newer_source_version(&self, candidate: u64) -> Result<()> {
        if candidate <= self.source_version {
            return Err(Error::from(crate::error::formatting::supplier_settlement!(
                source_revision_required,
                self.source_version
            )));
        }
        Ok(())
    }

    /// 判断幂等请求指纹是否与当前不可变批次一致。
    /// 指纹一致时返回 `true`。
    pub fn matches_request_hash(&self, request_hash: &str) -> bool {
        self.request_hash == request_hash
    }

    /// 创建并完整校验一个不可变来源证据批次。
    /// 返回校验通过的不可变来源证据批次。
    /// 身份、周期、策略、账单、行数、逐行配对唯一性或摘要不合法时返回错误。
    pub fn new(id: impl Into<String>, data: SupplierSettlementSourceEvidenceData) -> Result<Self> {
        SettlementPeriod::new(data.period_start, data.period_end, &data.timezone)?;
        if data.source_version == 0 {
            return Err(Error::from(
                crate::error::messages::supplier_settlement::SOURCE_REVISION_MUST_BE_POSITIVE,
            ));
        }
        if data.lines.is_empty() || data.lines.len() > MAX_LINES {
            return Err(Error::from(
                crate::error::messages::supplier_settlement::SUPPLIER_SETTLEMENT_SOURCE_REQUIRED,
            ));
        }

        let request_id = normalize_required_text(
            data.request_id,
            crate::error::messages::supplier_settlement::SOURCE_SUBMISSION_REQUIRED,
            COMMAND_ID_MAX_LEN,
            crate::error::messages::supplier_settlement::SOURCE_SUBMISSION_TOO_LONG,
        )?;
        let period_policy_id = normalize_required_text(
            data.period_policy_id,
            crate::error::messages::supplier_settlement::SETTLEMENT_REQUIRED,
            POLICY_VALUE_MAX_LEN,
            crate::error::messages::supplier_settlement::SUPPLIER_SETTLEMENT_SETTLEMENT_TOO_LONG,
        )?;
        let period_policy_version = normalize_required_text(
            data.period_policy_version,
            crate::error::messages::supplier_settlement::SETTLEMENT_REVISION_REQUIRED,
            POLICY_VALUE_MAX_LEN,
            crate::error::messages::supplier_settlement::SETTLEMENT_REVISION_TOO_LONG,
        )?;
        let timezone = normalize_required_text(
            data.timezone,
            crate::error::messages::supplier_settlement::SUPPLIER_SETTLEMENT_SETTLEMENT_REQUIRED,
            TIMEZONE_MAX_LEN,
            crate::error::messages::supplier_settlement::SETTLEMENT_TOO_LONG,
        )?;

        let external_bill_no = normalize_required_text(
            data.external_bill_no,
            crate::error::messages::supplier_settlement::ORDER_NO_REQUIRED,
            BILL_VALUE_MAX_LEN,
            crate::error::messages::supplier_settlement::ORDER_NO_TOO_LONG,
        )?;
        let external_bill_version = normalize_required_text(
            data.external_bill_version,
            crate::error::messages::supplier_settlement::SUPPLIER_SETTLEMENT_REVISION_REQUIRED,
            BILL_VALUE_MAX_LEN,
            crate::error::messages::supplier_settlement::SUPPLIER_SETTLEMENT_REVISION_TOO_LONG,
        )?;
        let external_bill_evidence_reference_id = normalize_required_text(
            data.external_bill_evidence_reference_id,
            crate::error::messages::supplier_settlement::BATCH_NORMALIZE_REQUIRED_TEXT,
            EVIDENCE_REFERENCE_MAX_LEN,
            crate::error::messages::supplier_settlement::EXTERNAL_BILL_EVIDENCE_REFERENCE_TOO_LONG,
        )?;
        let recorded_by = normalize_required_text(
            data.recorded_by,
            crate::error::messages::supplier_settlement::SOURCE_RECORD_REQUIRED,
            ACTOR_MAX_LEN,
            crate::error::messages::supplier_settlement::SOURCE_RECORD_TOO_LONG,
        )?;
        let source_hash = normalize_hash(data.source_hash)?;
        let request_hash = normalize_hash(data.request_hash)?;

        let mut lines = data.lines;
        let mut identities = HashSet::with_capacity(lines.len());
        for line in &mut lines {
            line.validate()?;
            let identity = (
                line.supplier_fulfillment_order_id.to_string(),
                line.supplier_fulfillment_item_id.to_string(),
            );
            if !identities.insert(identity) {
                return Err(Error::from(
                    crate::error::messages::supplier_settlement::SOURCE_SUPPLIER_LINE_DUPLICATE,
                ));
            }
        }
        lines.sort_by(|left, right| {
            left.supplier_fulfillment_item_id.as_ref().cmp(right.supplier_fulfillment_item_id.as_ref())
        });

        Ok(Self {
            base: BaseModel::new(id.into()),
            request_id,
            supplier_id: data.supplier_id,
            period_start: data.period_start,
            period_end: data.period_end,
            period_policy_id,
            period_policy_version,
            timezone,
            source_version: data.source_version,
            external_bill_no,
            external_bill_version,
            external_bill_evidence_reference_id,
            lines,
            source_as_of: data.source_as_of,
            recorded_by,
            source_hash,
            request_hash,
        })
    }
}

// 将一条冻结来源行按稳定字段顺序加入摘要输入。
// 事实类别和证据引用会先排序，保证摘要与集合输入顺序无关。
fn append_line_digest_parts(parts: &mut Vec<String>, line: &SupplierSettlementSourceEvidenceLine) {
    let mut fact_types = line.source_fact_types.iter().map(|value| value.as_str()).collect::<Vec<_>>();
    fact_types.sort_unstable();
    fact_types.dedup();
    let mut references = line.evidence_reference_ids.iter().map(String::as_str).collect::<Vec<_>>();
    references.sort_unstable();
    references.dedup();
    parts.extend([
        line.supplier_fulfillment_order_id.to_string(),
        line.supplier_fulfillment_item_id.to_string(),
        line.quantity.to_string(),
        fact_types.join(","),
        references.join(","),
        line.order_gross.to_string(),
        line.order_net.to_string(),
        line.order_tax.to_string(),
        line.freight_gross.to_string(),
        line.freight_net.to_string(),
        line.freight_tax.to_string(),
        line.service_fee_gross.to_string(),
        line.service_fee_net.to_string(),
        line.service_fee_tax.to_string(),
        line.refund_gross.to_string(),
        line.refund_net.to_string(),
        line.refund_tax.to_string(),
        line.erp_gross.to_string(),
        line.erp_net.to_string(),
        line.erp_tax.to_string(),
        line.supplier_billed_gross.to_string(),
        line.supplier_billed_net.to_string(),
        line.supplier_billed_tax.to_string(),
    ]);
}
