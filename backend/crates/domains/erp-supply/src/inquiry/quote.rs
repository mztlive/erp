//! 采购内部报价的不可变版本及准确需求作用域。
use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::ids::{SkuId, SupplierAccountId, SupplierOfferingId};
use erp_core::validation::normalize_required_text;
use serde::{Deserialize, Serialize};

use super::{InquiryQuoteUse, QuoteTerms};
use crate::Result;

/// 内部报价适用的精确询价需求版本；需求变化必须建立新版本报价。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InquiryQuoteScope {
    pub inquiry_id: String,
    pub requirement_version: u32,
    pub line_id: String,
}

/// 内部报价持久化数据；没有销售供给价字段。
/// 与基础信息展开为同一文档，读取时须容纳 MongoDB 的 `_id`；请求字段由独立命令严格校验。
#[derive(Clone, Serialize, Deserialize)]
pub struct InquiryQuoteData {
    pub quote_id: String,
    pub revision_no: u32,
    pub feedback_round: u32,
    #[serde(flatten)]
    pub scope: InquiryQuoteScope,
    pub supplier_id: SupplierAccountId,
    pub supplier_offering_id: SupplierOfferingId,
    pub sku_id: SkuId,
    pub terms: QuoteTerms,
    pub internal_note: String,
    pub recorded_by: String,
}

/// 供应领域独立保存的采购内部报价；只能经采购权限投影返回。
#[derive(Clone, Serialize, Deserialize, Entity)]
pub struct InquiryQuote {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub data: InquiryQuoteData,
}

impl InquiryQuote {
    /// 创建不可变内部报价版本。
    /// 返回尚未持久化的报价版本。
    /// 作用域、供应身份、条款或内部资料非法时拒绝。
    pub fn new(id: String, mut data: InquiryQuoteData) -> Result<Self> {
        if id.trim().is_empty()
            || data.revision_no == 0
            || data.feedback_round == 0
            || data.scope.requirement_version == 0
        {
            return Err(crate::error::messages::inquiry::inquiry_revision_missing());
        }
        for value in [
            &data.quote_id,
            &data.scope.inquiry_id,
            &data.scope.line_id,
            data.supplier_id.as_ref(),
            data.supplier_offering_id.as_ref(),
            data.sku_id.as_ref(),
        ] {
            if value.trim().is_empty() || value.len() > 128 {
                return Err(crate::error::messages::inquiry::inquiry_invalid());
            }
        }

        data.recorded_by = normalize_required_text(
            data.recorded_by,
            crate::error::messages::inquiry::NEW_NORMALIZE_REQUIRED_TEXT,
            128,
            crate::error::messages::inquiry::QUOTE_NORMALIZE_REQUIRED_TEXT,
        )?;
        if data.terms.unavailable && data.internal_note.trim().is_empty() {
            return Err(crate::error::messages::inquiry::reason_unavailable());
        }
        if data.internal_note.chars().count() > 4000 {
            return Err(crate::error::messages::inquiry::inquiry_note_too_long());
        }

        data.terms = data.terms.validated()?;
        Ok(Self { base: BaseModel::new(id), data })
    }

    /// 判断是否已登记完全相同的供应商回复，不依赖导入文件名或客户端报价ID。
    /// 原记录未删除且回复身份、条款和备注完全一致时为真。
    pub fn matches_reply(
        &self,
        scope: &InquiryQuoteScope,
        round: u32,
        supplier: &SupplierAccountId,
        offering: &SupplierOfferingId,
        terms: &QuoteTerms,
        note: &str,
    ) -> bool {
        !self.base.is_deleted()
            && self.data.scope == *scope
            && self.data.feedback_round == round
            && self.data.supplier_id == *supplier
            && self.data.supplier_offering_id == *offering
            && self.data.terms == *terms
            && self.data.internal_note == note
    }

    pub(super) fn ensure_next_revision(&self, prior: Option<&InquiryQuote>) -> Result<()> {
        let next = prior.map_or(Some(1), |value| value.data.revision_no.checked_add(1));
        if next != Some(self.data.revision_no)
            || prior.is_some_and(|value| {
                value.data.scope != self.data.scope
                    || value.data.supplier_id != self.data.supplier_id
                    || value.data.supplier_offering_id != self.data.supplier_offering_id
                    || value.data.sku_id != self.data.sku_id
            })
        {
            return Err(crate::error::messages::inquiry::revision_source_disallowed());
        }
        Ok(())
    }

    /// 校验精确需求和供应身份后核对条款，不修改报价历史。
    /// 作用域和商业条件全部匹配时成功。
    /// 跨询价、跨需求版本、换SKU或供应商及条款失效时拒绝。
    pub fn ensure_applicable(&self, usage: &InquiryQuoteUse) -> Result<()> {
        if self.base.is_deleted()
            || self.data.scope.inquiry_id != usage.inquiry_id
            || self.data.scope.requirement_version != usage.requirement_version
            || self.data.scope.line_id != usage.line_id
            || self.data.sku_id != usage.sku_id
            || self.data.supplier_id != usage.supplier_id
        {
            return Err(crate::error::messages::inquiry::inquiry_blocked());
        }
        self.data.terms.ensure_applicable(usage)
    }
}
