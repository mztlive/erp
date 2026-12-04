//! 审批跟踪列表复用责任队列的单据摘要，读取授权与操作授权保持独立。
use std::collections::BTreeMap;

use application_core::AuditActor;
use erp_read_models::workbench::ApprovalBrief;
use erp_read_models::workbench::authority::WorkItemFactsReader;
use erp_workflow::service::approval::execution::runtime_service::{
    RuntimeInstanceListCursor, RuntimeInstanceListItem, RuntimeInstanceListQuery,
};
use futures_util::future::BoxFuture;
use persistence_core::Executor;
use serde::Serialize;

use super::brief::assemble_brief;
use super::dto::{WorkItemBriefLine, WorkItemSummarySection};
use super::{SearchOptions, WorkbenchReadService};
use crate::Result;
use crate::ports::approval_instance::ApprovalInstanceReadPort;

/// 实例授权后的单据摘要；与责任队列使用同一组字段与明细格式。
#[derive(Debug, Clone, Serialize)]
pub struct ApprovalDocumentSummary {
    /// 所属销售单或采购单身份，仅用于路由，不展示内部编号。
    pub root_business_object_id: String,
    pub counterparty_label: Option<String>,
    pub impact_summary: Option<String>,
    pub list_summary: String,
    pub summary_sections: Vec<WorkItemSummarySection>,
    pub brief_lines: Vec<WorkItemBriefLine>,
    pub brief_more_count: u32,
}
/// 保留实例列表协议，仅追加单据摘要。
#[derive(Debug, Serialize)]
pub struct ApprovalListItem {
    pub search_matches: Vec<String>,
    #[serde(flatten)]
    pub instance: RuntimeInstanceListItem,
    pub document_summary: Option<ApprovalDocumentSummary>,
}
/// 已完成运行权限校验和业务摘要装配的分页结果。
pub struct ApprovalListPage {
    pub filter_options: SearchOptions,
    pub items: Vec<ApprovalListItem>,
    pub total: u64,
    pub next_cursor: Option<RuntimeInstanceListCursor>,
    /// 运行服务按相同授权范围返回的单据类型统计。
    pub document_type_counts: Option<BTreeMap<String, u64>>,
}
impl WorkbenchReadService {
    /// 处理工作台审批跟踪时，先由已装配的运行服务执行原列表授权，再批量补齐相同单据摘要。
    ///
    /// # 参数
    /// * `runtime` - 已装配的审批运行服务，负责原列表授权。
    /// * `query` - 运行实例列表查询。
    /// * `executor` - 摘要与提交人姓名读取使用的执行器。
    ///
    /// # 返回
    /// 返回原分页总数与游标，并为能解析到精确提交版本的实例附上单据摘要。
    ///
    /// # 错误
    /// 保留运行服务的权限、参数错误；摘要仓储读取失败返回错误，不伪造完整数据。
    #[inline(never)]
    pub fn approval_instance_list<'a>(
        &'a self,
        runtime: &'a dyn ApprovalInstanceReadPort,
        actor: &'a AuditActor,
        query: RuntimeInstanceListQuery,
        executor: &'a mut dyn Executor,
    ) -> BoxFuture<'a, Result<ApprovalListPage>> {
        Box::pin(async move {
            let page = runtime.instance_list(actor, query).await?;
            let items = self.approval_list_summaries(page.items, executor).await?;
            Ok(ApprovalListPage {
                filter_options: Default::default(),
                items,
                total: page.total,
                next_cursor: page.next_cursor,
                document_type_counts: page.document_type_counts,
            })
        })
    }
    // 计算工作台审批跟踪金额时，为已授权实例补齐精确版本摘要。
    //
    // 调用参数：
    // `instances` 已经运行服务授权，`executor` 沿用查询快照。
    //
    // 返回可显示摘要，不替换缺失历史。
    //
    // 失败边界：
    // 单据或姓名读取失败时传播错误。
    pub(super) async fn approval_list_summaries(
        &self,
        instances: Vec<RuntimeInstanceListItem>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ApprovalListItem>> {
        let mut items = WorkItemFactsReader::new(self.db.clone())
            .approval_briefs(instances, executor)
            .await?
            .into_iter()
            .map(|(instance, brief)| ApprovalListItem {
                instance,
                document_summary: brief.map(document_summary),
                search_matches: Vec::new(),
            })
            .collect::<Vec<_>>();
        self.apply_approval_party_names(&mut items, executor).await?;
        Ok(items)
    }
}

fn document_summary(fact: ApprovalBrief) -> ApprovalDocumentSummary {
    let brief = assemble_brief(fact.source, None);
    ApprovalDocumentSummary {
        root_business_object_id: fact.root_document_id,
        counterparty_label: fact.counterparty_label,
        impact_summary: fact.impact_summary,
        list_summary: brief.list_summary,
        summary_sections: brief
            .sections
            .into_iter()
            .map(|section| {
                WorkItemSummarySection::new(section.label, section.value)
                    .with_numeric(section.numeric.then_some(true))
                    .with_object_id(section.object_id)
            })
            .collect(),
        brief_lines: brief
            .lines
            .into_iter()
            .map(|line| WorkItemBriefLine {
                title: line.title,
                quantity: line.quantity,
                due_label: line.due_label,
            })
            .collect(),
        brief_more_count: brief.more_count,
    }
}

#[cfg(test)]
mod tests {
    use erp_workflow::entity::approval_integration::display_snapshot::{
        ApprovalBriefLine, ApprovalBriefSource,
    };

    use super::*;

    #[test]
    fn document_summary_uses_exact_source_amount_and_lines_without_exposing_actions() {
        let source = ApprovalBriefSource {
            amount_label: Some("¥920".into()),
            lines: vec![ApprovalBriefLine {
                title: "礼盒".into(),
                quantity: Some("1 盒".into()),
                due_label: None,
            }],
            ..Default::default()
        };
        let expected = assemble_brief(source.clone(), None);
        let summary = document_summary(ApprovalBrief {
            root_document_id: "po".into(),
            counterparty_label: Some("供应商".into()),
            impact_summary: None,
            source,
        });
        assert_eq!(summary.brief_lines[0].title, "礼盒");
        assert_eq!(summary.summary_sections.iter().find(|s| s.label == "含税金额").unwrap().value, "¥920");
        assert_eq!(summary.summary_sections.len(), expected.sections.len());
        for (actual, section) in summary.summary_sections.iter().zip(&expected.sections) {
            assert_eq!((&actual.label, &actual.value), (&section.label, &section.value));
        }
        assert!(serde_json::to_value(summary).unwrap().get("allowed_actions").is_none());
    }
}
