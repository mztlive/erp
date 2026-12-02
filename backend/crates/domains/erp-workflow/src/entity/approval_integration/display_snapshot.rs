//! 审批提交时冻结的工作台展示合同；仅保存已筛选的业务字段，不保存任意 JSON 或权限。
use erp_core::money::{Amount, Quantity, UnitPrice};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

pub use super::material_file::ApprovalMaterialFile;

/// 同一审批版本的公共展示；身份只用于关联与导航，不授予阅读权限。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalDisplaySnapshot {
    pub root_document_id: String,
    pub counterparty_label: Option<String>,
    pub impact_summary: Option<String>,
    pub source: ApprovalBriefSource,
    /// 本次开票申请提交的完整资料；历史审批缺失时不回读现行资料。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoice_request: Option<ApprovalInvoiceRequestSnapshot>,
    /// 本次采购提交实际引用的不可变销售版本；历史缺失不读取当前销售单补齐。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_sales: Vec<ApprovalRelatedSalesSnapshot>,
}

/// 提交开票审批时冻结的申请资料，由开票领域校验后写入。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalInvoiceRequestSnapshot {
    pub amount: Amount,
    pub invoice_title: String,
    pub tax_number: String,
    pub seller_name: Option<String>,
    pub seller_tax_number: Option<String>,
    pub invoice_content: String,
    pub reason: String,
    pub lines: Vec<ApprovalInvoiceRequestLine>,
}

/// 冻结的开票内容、数量和含税单价。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalInvoiceRequestLine {
    pub content: String,
    pub quantity: Quantity,
    pub unit_price: UnitPrice,
}

impl ApprovalInvoiceRequestSnapshot {
    fn validate(&self) -> Result<()> {
        let texts = [&self.invoice_title, &self.tax_number, &self.invoice_content, &self.reason]
            .into_iter()
            .chain(self.seller_name.as_ref())
            .chain(self.seller_tax_number.as_ref())
            .chain(self.lines.iter().map(|line| &line.content));
        if self.lines.len() > 100 || texts.into_iter().any(|text| text.chars().count() > 1000) {
            return Err(Error::from(
                crate::error::messages::approval_integration::APPROVAL_INVOICING_OUT_OF_RANGE,
            ));
        }
        Ok(())
    }
}

/// 采购审批中冻结的来源销售摘要；只允许单层关联，不形成通用对象读取入口。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalRelatedSalesSnapshot {
    pub document_id: String,
    pub document_no: String,
    pub revision_id: String,
    pub revision_no: u32,
    pub source: ApprovalBriefSource,
}

impl ApprovalRelatedSalesSnapshot {
    /// 校验准确销售身份和单层摘要边界。
    /// 身份、版本和摘要有效时成功。
    ///
    /// 缺失或越界身份、零版本及无界摘要时拒绝。
    ///
    /// 读取当前冻结字段。
    pub fn validate(&self) -> Result<()> {
        if self.document_no.trim().is_empty()
            || self.revision_id.trim().is_empty()
            || self.revision_no == 0
            || self.document_no.chars().count() > 128
            || self.revision_id.chars().count() > 128
        {
            return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_REVISION_INVALID));
        }
        validate_display(&self.document_id, &self.source, None, None)
    }
}
impl ApprovalDisplaySnapshot {
    /// 以必填根单据构造展示快照；展示维度默认为空。
    /// 返回空展示来源的快照。
    pub fn new(root_document_id: String) -> Self {
        Self {
            root_document_id,
            counterparty_label: None,
            impact_summary: None,
            source: ApprovalBriefSource::default(),
            invoice_request: None,
            source_sales: Vec::new(),
        }
    }
}

/// 经业务读模型筛选的固定展示字段。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ApprovalBriefSource {
    pub customer: Option<String>,
    pub amount_label: Option<String>,
    pub lines: Vec<ApprovalBriefLine>,
    pub more_count: u32,
    pub submitter_name: Option<String>,
    pub list_summary: String,
    pub extra_sections: Vec<ApprovalBriefSection>,
}

impl ApprovalBriefSource {
    /// 当提交人展示缺失或仍为该提交人的内部身份时返回 `true`。
    /// 缺少姓名或错误保存为身份时返回 true。
    ///
    /// `submitter_id`：当前快照载荷保存的提交人身份。
    pub fn needs_submitter_name(&self, submitter_id: &str) -> bool {
        self.submitter_name.as_deref().is_none_or(|name| name.trim().is_empty() || name == submitter_id)
    }

    /// 补齐可读姓名；已有冻结姓名保持原值，无法解析时不展示内部身份。
    /// 就地补齐姓名或清除无法解析的身份值。
    ///
    /// `submitter_id`：快照保存的提交人身份；`name`：授权后读取到的姓名。
    pub fn resolve_submitter_name(&mut self, submitter_id: &str, name: Option<&str>) {
        if self.needs_submitter_name(submitter_id) {
            self.submitter_name = name
                .map(str::trim)
                .filter(|name| !name.is_empty() && *name != submitter_id)
                .map(str::to_owned);
        }
    }
}

/// 冻结明细摘要；完整行数由 more_count 保留。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalBriefLine {
    pub title: String,
    pub quantity: Option<String>,
    pub due_label: Option<String>,
}

/// 有界的业务键值；object_id 仅作关联路由使用。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalBriefSection {
    pub label: String,
    pub value: String,
    pub numeric: bool,
    pub object_id: Option<String>,
}
impl ApprovalBriefSection {
    /// 以必填键值构造展示节；关联默认为空。
    /// 返回非数值型的展示节。
    pub fn new(label: String, value: String) -> Self {
        Self { label, value, numeric: false, object_id: None }
    }
}

impl ApprovalDisplaySnapshot {
    /// 校验快照边界，防止把无限明细或任意大文本写进审批事实。
    ///
    /// 根单据 ID 为空、关联销售超过 100 个或其身份无效、附加字段超过 128 个、明细超过 100 行，或单项文本超过 8192 字符时返回错误。
    pub fn validate(&self) -> Result<()> {
        if self.source_sales.len() > 100 {
            return Err(Error::from(
                crate::error::messages::approval_integration::APPROVAL_REVISION_EXCEEDED,
            ));
        }
        if let Some(invoice_request) = &self.invoice_request {
            invoice_request.validate()?;
        }
        for sales in &self.source_sales {
            sales.validate()?;
        }

        validate_display(
            &self.root_document_id,
            &self.source,
            self.counterparty_label.as_deref(),
            self.impact_summary.as_deref(),
        )
    }
}

fn validate_display(
    document_id: &str,
    source: &ApprovalBriefSource,
    counterparty_label: Option<&str>,
    impact_summary: Option<&str>,
) -> Result<()> {
    if document_id.trim().is_empty() || source.extra_sections.len() > 128 || source.lines.len() > 100 {
        return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_INVALID));
    }

    let texts = [document_id, source.list_summary.as_str()]
        .into_iter()
        .chain(counterparty_label)
        .chain(impact_summary)
        .chain(source.customer.as_deref())
        .chain(source.amount_label.as_deref())
        .chain(source.submitter_name.as_deref())
        .chain(source.extra_sections.iter().flat_map(|section| {
            [section.label.as_str(), section.value.as_str()].into_iter().chain(section.object_id.as_deref())
        }))
        .chain(source.lines.iter().flat_map(|line| {
            [line.title.as_str()].into_iter().chain(line.quantity.as_deref()).chain(line.due_label.as_deref())
        }));
    if texts.into_iter().any(|text| text.chars().count() > 8192) {
        return Err(Error::from(crate::error::messages::approval_integration::APPROVAL_TOO_LONG));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn related_sales() -> ApprovalRelatedSalesSnapshot {
        ApprovalRelatedSalesSnapshot {
            document_id: "sales-1".into(),
            document_no: "XS-1".into(),
            revision_id: "revision-1".into(),
            revision_no: 1,
            source: ApprovalBriefSource::default(),
        }
    }

    #[test]
    fn submitter_name_resolves_legacy_identity_and_preserves_frozen_name() {
        let mut source =
            ApprovalBriefSource { submitter_name: Some("account-1".into()), ..Default::default() };
        assert!(source.needs_submitter_name("account-1"));
        source.resolve_submitter_name("account-1", Some("  周晓彤  "));
        assert_eq!(source.submitter_name.as_deref(), Some("周晓彤"));
        source.resolve_submitter_name("account-1", Some("变更后的姓名"));
        assert_eq!(source.submitter_name.as_deref(), Some("周晓彤"));
    }

    #[test]
    fn unavailable_submitter_never_falls_back_to_internal_identity() {
        for name in [None, Some(""), Some("  "), Some("account-1")] {
            let mut source =
                ApprovalBriefSource { submitter_name: Some("account-1".into()), ..Default::default() };
            source.resolve_submitter_name("account-1", name);
            assert_eq!(source.submitter_name, None);
        }
        let mut source = ApprovalBriefSource::default();
        source.resolve_submitter_name("account-1", Some("系统管理员"));
        assert_eq!(source.submitter_name.as_deref(), Some("系统管理员"));
    }

    #[test]
    fn brief_section_new_defaults_to_non_numeric() {
        let section = ApprovalBriefSection::new("k".into(), "v".into());
        assert!(!section.numeric && section.object_id.is_none());
    }

    // 验证：有界快照持久化后按原值还原；拒绝无界文本、字段和空关联。
    #[test]
    fn display_snapshot_roundtrip_and_bounds() {
        let mut display = ApprovalDisplaySnapshot {
            root_document_id: "receipt-1".into(),
            counterparty_label: Some("客户甲".into()),
            impact_summary: None,
            source: ApprovalBriefSource {
                list_summary: "原始回款".into(),
                extra_sections: vec![ApprovalBriefSection {
                    label: "银行流水".into(),
                    value: "BANK-001".into(),
                    numeric: false,
                    object_id: None,
                }],
                ..Default::default()
            },
            invoice_request: None,
            source_sales: Vec::new(),
        };
        display.validate().unwrap();
        assert_eq!(
            serde_json::from_value::<ApprovalDisplaySnapshot>(serde_json::to_value(&display).unwrap())
                .unwrap(),
            display
        );

        display.source.extra_sections[0].value = "字".repeat(8193);
        assert!(display.validate().is_err());
        display.source.extra_sections.clear();
        display.root_document_id.clear();
        assert!(display.validate().is_err());
    }

    #[test]
    fn related_sales_are_bounded_and_legacy_display_keeps_them_missing() {
        let mut display = ApprovalDisplaySnapshot::new("purchase-1".into());
        let legacy = serde_json::to_value(&display).unwrap();
        assert!(legacy.get("source_sales").is_none());
        assert!(serde_json::from_value::<ApprovalDisplaySnapshot>(legacy).unwrap().source_sales.is_empty());

        let source = related_sales();
        display.source_sales.push(source.clone());
        display.validate().unwrap();
        display.source_sales[0].revision_no = 0;
        assert!(display.validate().is_err());
        display.source_sales = vec![source; 101];
        assert!(display.validate().is_err());
    }

    #[test]
    fn related_sales_reuse_display_structure_and_nested_text_limits() {
        let mut sales = related_sales();
        sales.source.lines = vec![
            ApprovalBriefLine {
                title: "商品".into(),
                quantity: Some("1".into()),
                due_label: Some("字".repeat(8192)),
            };
            100
        ];
        sales.source.extra_sections = vec![ApprovalBriefSection::new("字段".into(), "值".into()); 128];
        sales.validate().unwrap();

        sales.source.lines[0].due_label = Some("字".repeat(8193));
        assert_eq!(sales.validate().unwrap_err().to_string(), "审批单据展示文本过长，请精简后重试");
        sales.source.lines[0].due_label = None;
        sales.source.extra_sections[0].object_id = Some("字".repeat(8193));
        assert_eq!(sales.validate().unwrap_err().to_string(), "审批单据展示文本过长，请精简后重试");
        sales.source.extra_sections[0].object_id = None;

        sales.source.lines.push(sales.source.lines[0].clone());
        assert_eq!(sales.validate().unwrap_err().to_string(), "审批单据展示内容过多，请精简后重试");
        sales.source.lines.pop();
        sales.source.extra_sections.push(ApprovalBriefSection::new("字段".into(), "值".into()));
        assert_eq!(sales.validate().unwrap_err().to_string(), "审批单据展示内容过多，请精简后重试");
        sales.source.extra_sections.pop();
        sales.document_id.clear();
        assert_eq!(sales.validate().unwrap_err().to_string(), "审批单据展示内容过多，请精简后重试");
    }

    #[test]
    fn display_validation_preserves_error_precedence() {
        let mut display = ApprovalDisplaySnapshot::new(String::new());
        display.source.list_summary = "字".repeat(8193);
        let mut invalid_sales = related_sales();
        invalid_sales.revision_no = 0;
        display.source_sales = vec![invalid_sales; 101];
        assert_eq!(display.validate().unwrap_err().to_string(), "审批关联销售资料超过100个版本");
        display.source_sales.truncate(1);
        assert_eq!(display.validate().unwrap_err().to_string(), "审批关联销售版本身份无效");
        display.source_sales[0].revision_no = 1;
        assert_eq!(display.validate().unwrap_err().to_string(), "审批单据展示内容过多，请精简后重试");
        display.root_document_id = "purchase-1".into();
        assert_eq!(display.validate().unwrap_err().to_string(), "审批单据展示文本过长，请精简后重试");
    }

    #[test]
    fn display_validation_keeps_optional_root_text_limits() {
        let mut display = ApprovalDisplaySnapshot::new("purchase-1".into());
        display.counterparty_label = Some("字".repeat(8192));
        display.impact_summary = Some("字".repeat(8192));
        display.validate().unwrap();
        display.counterparty_label = Some("字".repeat(8193));
        assert_eq!(display.validate().unwrap_err().to_string(), "审批单据展示文本过长，请精简后重试");
        display.counterparty_label = None;
        display.impact_summary = Some("字".repeat(8193));
        assert_eq!(display.validate().unwrap_err().to_string(), "审批单据展示文本过长，请精简后重试");
    }
}
