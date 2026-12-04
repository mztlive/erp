//! 工作台审批简报的页面展示。
pub(crate) use erp_workflow::entity::approval_integration::display_snapshot::{
    ApprovalBriefLine as BriefLine, ApprovalBriefSection as BriefSection,
    ApprovalBriefSource as ObjectBriefSource,
};

/// 组装后的事项简报。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct AssembledBrief {
    pub sections: Vec<BriefSection>,
    pub lines: Vec<BriefLine>,
    pub more_count: u32,
    pub list_summary: String,
}

// 生成事项简报视图时，按原因码翻译提交来源。
//
// 调用参数：
// * `reason_code` - 任务原因码
//
// 已知来源返回中文；未知返回 `None`。
pub(crate) fn submission_origin_label(reason_code: Option<&str>) -> Option<&'static str> {
    match reason_code.unwrap_or("").trim().replace('-', "_").to_ascii_lowercase().as_str() {
        "procurement_confirmation_dispatched" => Some("初次提交"),
        "procurement_confirmation_resubmitted" => Some("驳回后重提"),
        "low_margin_approved_procurement_confirmation" => Some("低毛利通过后再确认"),
        _ => None,
    }
}

// 生成事项简报视图时，把对象简报源和任务原因码组装成可上屏简报。
//
// 调用参数：
// * `source` - 对象事实上的事项内容
// * `reason_code` - 任务原因码，用于提交来源
//
// 返回详情键值、明细行和列表摘要。
pub(crate) fn assemble_brief(source: ObjectBriefSource, reason_code: Option<&str>) -> AssembledBrief {
    let mut sections = Vec::new();
    push_section(&mut sections, "客户", source.customer.as_deref(), false);
    sections.extend(source.extra_sections);

    if !has_section(&sections, "含税金额") {
        push_section(&mut sections, "含税金额", source.amount_label.as_deref(), true);
    }
    if !has_section(&sections, "提交来源") {
        push_section(&mut sections, "提交来源", submission_origin_label(reason_code), false);
    }
    if !has_section(&sections, "提交人") {
        push_section(&mut sections, "提交人", source.submitter_name.as_deref(), false);
    }

    AssembledBrief {
        sections,
        lines: source.lines,
        more_count: source.more_count,
        list_summary: source.list_summary,
    }
}

// 处理事项简报时，判断简报是否已有同名键值，避免任务类型专属段与默认段重复上屏。
//
// 调用参数：
// * `sections` - 已组装的键值段
// * `label` - 要查找的标签
//
// 已存在同名段时返回 `true`。
fn has_section(sections: &[BriefSection], label: &str) -> bool {
    sections.iter().any(|section| section.label == label)
}

fn push_section(sections: &mut Vec<BriefSection>, label: &str, value: Option<&str>, numeric: bool) {
    if let Some(value) = value.map(str::trim).filter(|text| !text.is_empty()) {
        sections.push(BriefSection { label: label.into(), value: value.into(), numeric, object_id: None });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_amount_without_tax_inclusive_total_keeps_its_label() {
        let source = ObjectBriefSource {
            extra_sections: vec![BriefSection::new("退款金额".into(), "¥500".into())],
            ..Default::default()
        };
        let brief = assemble_brief(source, None);
        assert_eq!(brief.sections.len(), 1);
        assert_eq!(brief.sections[0].label, "退款金额");
        assert_eq!(brief.sections[0].value, "¥500");
    }

    #[test]
    fn origin_labels_use_business_language() {
        assert_eq!(submission_origin_label(Some("procurement_confirmation_dispatched")), Some("初次提交"));
        assert_eq!(submission_origin_label(Some("PROCUREMENT_CONFIRMATION_RESUBMITTED")), Some("驳回后重提"));
        assert_eq!(
            submission_origin_label(Some("low_margin_approved_procurement_confirmation")),
            Some("低毛利通过后再确认")
        );
        assert_eq!(submission_origin_label(Some("other")), None);
    }
}
