//! 无 I/O 校验；不猜测缺失字段或修复 OCR 错字。
use ContractField::*;
use erp_core::common::time::BusinessDate;

use super::{ContractField, ContractValues, ImportFailure, MatchedIdentity, OcrDocument};
use crate::error::messages::recognition::{
    CONTRACT_DATE_INVALID, CONTRACT_FIELD_REQUIRED, SUPPORTED_INVOICE_TYPE_REQUIRED,
    SUPPORTED_PAYMENT_TERMS_REQUIRED, SUPPORTED_TAX_POINT_REQUIRED, VALIDITY_END_BEFORE_START,
};

type Result<T> = std::result::Result<T, ImportFailure>;

impl OcrDocument {
    /// 校验实际 PDF 页数与 OCR 覆盖一致。
    /// 全部页面可识别时成功。
    /// `page_count` 由本地 PDF 解析器独立计算的页数。
    /// 缺页、重复页、不可读页或结果过大。
    pub fn validate(&self, page_count: u32) -> Result<()> {
        if page_count == 0 || page_count > 200 || self.pages.len() != usize::try_from(page_count).unwrap_or(0)
        {
            return Err(ImportFailure::new(
                crate::error::messages::recognition::PAGE_COVERAGE,
                crate::error::messages::recognition::CONTRACT_EXCEEDED,
            ));
        }
        if self.provider.trim().is_empty()
            || self.provider.len() > 256
            || self.version.trim().is_empty()
            || self.version.len() > 256
        {
            return Err(ImportFailure::new(
                crate::error::messages::recognition::OCR_METADATA,
                crate::error::messages::recognition::SERVICE_REVISION_ERROR,
            ));
        }

        let mut bytes = 0_usize;
        for (index, page) in self.pages.iter().enumerate() {
            bytes = bytes.saturating_add(page.text.len());
            if usize::try_from(page.number).ok() != Some(index + 1)
                || !page.readable
                || page.blank != page.text.trim().is_empty()
                || page.text.len() > 100_000
                || bytes > 2_000_000
            {
                let mut error = ImportFailure::new(
                    crate::error::messages::recognition::PAGE_UNREADABLE,
                    crate::error::messages::recognition::USIZE_TRY_FROM_PAGE_ERROR,
                );
                error.page = Some(page.number);
                return Err(error);
            }
        }
        Ok(())
    }
}

/// 已通过确认校验的结构化业务值。
pub struct ValidatedFields {
    pub contract_no: String,
    pub payment_code: String,
    pub payment_name: String,
    pub invoice_type: String,
    pub tax_point: String,
    pub signed_at: BusinessDate,
    pub valid_from: BusinessDate,
    pub valid_to: Option<BusinessDate>,
}

impl ContractValues {
    // 校验确认后的合同字段，不补默认值、不修正识别错字。
    // 通过校验的结构化业务值。有效期止为「长期」时 `valid_to` 为 `None`。
    // 必填缺失、开票类型或税率不在允许集合、日期无效，或有效期止早于生效日时返回 `ImportFailure`。
    pub(super) fn validate_values(&self) -> Result<ValidatedFields> {
        let contract_no = self.required(ContractNo)?;
        for field in [CustomerName, CompanyName] {
            self.required(field)?;
        }

        let (payment_code, payment_name) = self.payment()?;
        let invoice_type = self.required(InvoiceType)?;
        if !["增值税专用发票", "增值税普通发票", "不开发票"].contains(&invoice_type) {
            return Err(self.failure(InvoiceType, "UNMATCHED_TERMS", SUPPORTED_INVOICE_TYPE_REQUIRED));
        }
        let tax_point = self.required(TaxPoint)?;
        let tax_point = tax_point.strip_suffix('%').unwrap_or(tax_point).trim();
        if !["0", "1", "3", "6", "9", "13"].contains(&tax_point) {
            return Err(self.failure(TaxPoint, "UNMATCHED_TAX", SUPPORTED_TAX_POINT_REQUIRED));
        }

        let signed_at = self.date(SignedAt)?;
        let valid_from = self.date(ValidFrom)?;
        let valid_to = if self.required(ValidTo)? == "长期" { None } else { Some(self.date(ValidTo)?) };
        if valid_to.is_some_and(|end| end < valid_from) {
            return Err(self.failure(ValidTo, "INVALID_DATES", VALIDITY_END_BEFORE_START));
        }

        Ok(ValidatedFields {
            contract_no: contract_no.into(),
            payment_code,
            payment_name,
            invoice_type: invoice_type.into(),
            tax_point: tax_point.into(),
            signed_at,
            valid_from,
            valid_to,
        })
    }

    /// 读取必需字段，不补默认值。
    /// 用户确认值。
    /// `field` 为字段类型。
    /// 必填信息缺失。
    pub fn required(&self, field: ContractField) -> Result<&str> {
        self.fields
            .get(&field)
            .map(|value| value.trim())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| self.failure(field, "MISSING_FIELD", CONTRACT_FIELD_REQUIRED))
    }

    // 把确认值解析为业务日。`年`、`月`、`/` 换成 `-`，去掉 `日`；不猜测残缺日期。
    // 解析后的 [`BusinessDate`]。
    // `field` 为日期字段。
    // 字段缺失，或不是可解析的年月日三段时返回 `ImportFailure`。
    pub(super) fn date(&self, field: ContractField) -> Result<BusinessDate> {
        let raw = self.required(field)?;
        let normalized = raw.replace(['年', '月', '/'], "-").replace('日', "");
        let parts: Vec<_> = normalized.split('-').collect();
        let parsed = (|| {
            if parts.len() != 3 {
                return None;
            }
            BusinessDate::from_ymd(parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?)
        })();
        parsed.ok_or_else(|| self.failure(field, "INVALID_DATE", CONTRACT_DATE_INVALID))
    }

    // 把确认的付款条件匹配到固定代码与展示名。比较前去掉空白。
    // `(代码, 展示名)`。
    // 付款条件缺失或不在支持列表时返回 `ImportFailure`。
    pub(super) fn payment(&self) -> Result<(String, String)> {
        let raw = self.required(PaymentTerms)?;
        let compact = raw.split_whitespace().collect::<String>();
        let terms = [
            ("先款100%", "PREPAY_100", "先款 100%"),
            ("先款50%", "PREPAY_50", "先款 50%"),
            ("先款30%", "PREPAY_30", "先款 30%"),
            ("货到15天", "POSTPAY_NET15", "货到 15 天"),
            ("货到30天", "POSTPAY_NET30", "货到 30 天"),
        ];
        terms
            .iter()
            .find(|(label, _, _)| *label == compact)
            .map(|(_, code, name)| ((*code).into(), (*name).into()))
            .ok_or_else(|| self.failure(PaymentTerms, "UNMATCHED_TERMS", SUPPORTED_PAYMENT_TERMS_REQUIRED))
    }

    fn failure(&self, field: ContractField, code: &str, message: &str) -> ImportFailure {
        ImportFailure { code: code.into(), message: message.into(), field: Some(field), page: None }
    }
}

/// 对有界候选执行名称和信用代码双重一致性检查，拒绝模糊或多义匹配。
/// 唯一身份及其版本。
/// `candidates` 为当前未删除、启用主数据候选。
/// `name` / `credit` - 用户确认的法定名称及可选信用代码。
/// 无匹配、多匹配或信用代码冲突。
pub fn match_identity(
    name: &str,
    credit: Option<&str>,
    candidates: Vec<MatchedIdentity>,
) -> Result<MatchedIdentity> {
    let credit = credit.map(str::trim).filter(|value| !value.is_empty()).map(str::to_ascii_uppercase);
    let mut matches = candidates.iter().filter(|item| {
        credit.as_ref().map_or_else(
            || item.legal_name.trim() == name.trim(),
            |code| item.credit_code.as_ref().is_some_and(|value| value.trim().eq_ignore_ascii_case(code)),
        )
    });
    let matched = matches.next().ok_or_else(|| {
        if let Some(code) = credit.as_deref().filter(|_| !candidates.is_empty()) {
            credit_conflict(name.trim(), code, &candidates)
        } else {
            ImportFailure::new(
                crate::error::messages::recognition::MASTER_NOT_FOUND,
                crate::error::messages::recognition::CODE_CREDIT_AS_DEREF_ERROR,
            )
        }
    })?;
    if matches.next().is_some() {
        return Err(ImportFailure::new(
            crate::error::messages::recognition::MASTER_AMBIGUOUS,
            crate::error::messages::recognition::NAME_DATA_UNAVAILABLE,
        ));
    }

    if matched.legal_name.trim() != name.trim() {
        return Err(ImportFailure::new(
            crate::error::messages::recognition::IDENTITY_CONFLICT,
            &crate::error::formatting::recognition!(
                system_name_mismatch,
                matched.legal_name.trim(),
                name.trim(),
            ),
        ));
    }
    Ok(matched.clone())
}

fn credit_conflict(name: &str, code: &str, candidates: &[MatchedIdentity]) -> ImportFailure {
    let message = if let [candidate] = candidates {
        match candidate.credit_code.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
            Some(existing) => crate::error::messages::recognition::identity_credit_mismatch(
                candidate.legal_name.trim(),
                existing,
                name,
                code,
            ),
            None => crate::error::messages::recognition::identity_credit_missing(
                candidate.legal_name.trim(),
                code,
            ),
        }
    } else {
        crate::error::messages::recognition::identity_credit_ambiguous(name, code)
    };
    ImportFailure::new(crate::error::messages::recognition::IDENTITY_CONFLICT, &message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(name: &str, code: Option<&str>) -> MatchedIdentity {
        MatchedIdentity {
            id: "party-1".into(),
            version: 1,
            revision_id: Some("revision-1".into()),
            legal_name: name.into(),
            credit_code: code.map(str::to_owned),
        }
    }

    #[test]
    fn identity_conflicts_explain_the_field_and_values() {
        let cases = [
            (
                "客户公司",
                identity("客户有限公司", Some("91310000ABCDEF1234")),
                "该信用代码已登记在系统主体档案“客户有限公司”下，与本次填写的公司名称“客户公司”不一致。请核对合同原文；填写有误请修改导入信息，已有档案有误请联系管理员核实更正",
            ),
            (
                "客户公司",
                identity("客户公司", Some("91310000ABCDEF5678")),
                "系统已有“客户公司”的主体档案，登记的统一社会信用代码为“91310000ABCDEF5678”；本次为“客户公司”填写的是“91310000ABCDEF1234”，两者不一致，暂不能继续导入。请核对合同原文；填写有误请修改导入信息，已有档案有误请联系管理员核实更正",
            ),
        ];
        for (name, candidate, message) in cases {
            let error = match_identity(name, Some("91310000ABCDEF1234"), vec![candidate]).unwrap_err();
            assert_eq!(error.code, "IDENTITY_CONFLICT");
            assert_eq!(error.message, message);
        }
    }

    #[test]
    fn missing_master_credit_requires_completion_after_identity_review() {
        for code in [None, Some(""), Some("   ")] {
            let error =
                match_identity("客户公司", Some("91310000ABCDEF1234"), vec![identity("客户公司", code)])
                    .unwrap_err();
            assert_eq!(error.code, "IDENTITY_CONFLICT");
            assert_eq!(
                error.message,
                "系统已有“客户公司”的主体档案，但未登记统一社会信用代码；本次填写的是“91310000ABCDEF1234”，暂时无法确认是否为同一主体。请联系管理员核实并补全已有档案后重试"
            );
        }
    }

    #[test]
    fn multiple_conflicting_candidates_do_not_select_an_arbitrary_master() {
        let error = match_identity(
            "客户公司",
            Some("91310000ABCDEF1234"),
            vec![identity("客户公司", None), identity("客户公司", Some("91310000ABCDEF5678"))],
        )
        .unwrap_err();
        assert_eq!(error.code, "IDENTITY_CONFLICT");
        assert_eq!(
            error.message,
            "系统查到多个相关主体档案，但均未登记本次为“客户公司”填写的信用代码“91310000ABCDEF1234”，无法确定对应关系。请核对填写内容；确认无误后，请联系管理员核实已有档案"
        );
    }

    #[test]
    fn identity_matching_preserves_normalization_and_missing_master_behavior() {
        let candidate = identity("客户公司", Some("91310000ABCDEF1234"));
        assert_eq!(
            match_identity(" 客户公司 ", Some(" 91310000abcdef1234 "), vec![candidate.clone()]),
            Ok(candidate.clone()),
        );
        assert_eq!(match_identity("客户公司", None, vec![candidate.clone()]), Ok(candidate));
        assert_eq!(
            match_identity("客户公司", Some("91310000ABCDEF1234"), vec![]).unwrap_err().code,
            "MASTER_NOT_FOUND",
        );
    }
}
