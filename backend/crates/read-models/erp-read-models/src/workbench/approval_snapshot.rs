//! 审批展示快照的事务内捕获与授权后装载。
use std::collections::{BTreeSet, HashSet};

use erp_workflow::ApprovalIntegrationExt;
use erp_workflow::entity::approval_integration::ApprovalSubjectSnapshot;
use erp_workflow::entity::approval_integration::display_snapshot::ApprovalDisplaySnapshot;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::prelude::*;
use persistence_core::Executor;

use super::facts::object_policy;
use super::{
    ObjectKind, WorkbenchFactsReader, WorkbenchObjectFactMap, WorkbenchReadService, WorkbenchSubjectDisplay,
};
use crate::errors::{Error, Result};

/// 生成审批展示快照视图时，在已授权提交的事务内捕获当前业务展示，不读取历史覆盖，也不授予任何权限。
///
/// # 参数
/// * `db` - 当前数据库
/// * `document_type` / `id` - 由正式提交用例确定的业务对象
/// * `executor` - 必须使用审批启动事务的执行器
///
/// # 返回
/// 返回与责任队列采用同一定义的不可变展示。
///
/// # 错误
/// 业务对象或展示缺失、字段越界、仓储读取失败时中止提交。
pub async fn capture_approval_display(
    db: &mongodb::Database,
    document_type: DocumentType,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<ApprovalDisplaySnapshot> {
    let policy = object_policy(WorkItemType::DocumentApproval, document_type.as_str())
        .ok_or_else(|| Error::ValidationError("此类单据不支持查看审批摘要，请从原单据查看处理进度".into()))?;
    let key = (policy.object_kind, id.to_owned());
    let reader = WorkbenchReadService::new(db.clone());
    let mut facts = reader.load_live_object_facts(&HashSet::from([key.clone()]), executor).await?;
    let fact = facts.remove(&key).ok_or_else(|| Error::ValidationError("审批单据不存在".into()))?;

    let snapshot = ApprovalDisplaySnapshot {
        root_document_id: fact.display.root_document_id,
        counterparty_label: fact.display.counterparty_label,
        impact_summary: fact.display.impact_summary,
        source: fact.display.brief_source.ok_or_else(|| Error::ValidationError("审批单据摘要缺失".into()))?,
        invoice_request: None,
        source_sales: Vec::new(),
    };
    snapshot.validate()?;
    Ok(snapshot)
}

impl WorkbenchFactsReader<'_> {
    // 读取审批展示快照时，批量加载不可变展示；只覆盖已存在业务事实的同类型、同版本摘要，不改变授权事实。
    //
    // 调用参数：
    // * `keys` - 本批任务引用的对象键
    // * `facts` - 已有对象事实表
    //
    // 已把查到的审批展示快照套到对应事实的展示上。
    //
    // 审批主体快照批量查询失败时返回对应错误。
    pub(super) async fn load_approval_displays(
        &self,
        keys: &HashSet<(ObjectKind, String)>,
        facts: &mut WorkbenchObjectFactMap,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let objects = DocumentType::ALL
            .iter()
            .flat_map(|kind| {
                let policy = object_policy(WorkItemType::DocumentApproval, kind.as_str());
                keys.iter()
                    .filter(move |(object_kind, _)| policy.is_some_and(|p| p.object_kind == *object_kind))
                    .map(move |(_, id)| (*kind, id.clone()))
            })
            .collect::<Vec<_>>();
        for snapshot in
            self.db.approval_subject_snapshots().list_by_business_objects(&objects, executor).await?
        {
            apply_snapshot(facts, snapshot);
        }
        Ok(())
    }
}

// 组装审批展示快照时，以注册对象类型与业务身份精确关联；历史快照缺失保持原缺失规则。
//
// 调用参数：
// * `facts` - 已加载且已授权的业务对象事实。
// * `snapshot` - 当前对象某次提交的不可变审批快照。
//
// 只覆盖快照所属版本的展示，不改变授权事实。
//
// 无对象或无有效展示时保留原缺失规则。
pub(super) fn apply_snapshot(facts: &mut WorkbenchObjectFactMap, snapshot: ApprovalSubjectSnapshot) {
    let Some(policy) = object_policy(WorkItemType::DocumentApproval, snapshot.document_type.as_str()) else {
        return;
    };
    let Some(fact) = facts.get_mut(&(policy.object_kind, snapshot.business_object_id.clone())) else {
        return;
    };

    if snapshot.display.is_none() {
        apply_legacy(fact, &snapshot);
        return;
    }
    let Some(mut display) = snapshot.display.filter(|display| display.validate().is_ok()) else {
        return;
    };

    if snapshot.document_type == DocumentType::PurchaseOrder {
        let customers = display
            .source_sales
            .iter()
            .filter_map(|sales| sales.source.customer.as_deref())
            .filter(|name| !name.trim().is_empty())
            .collect::<BTreeSet<_>>();
        if !customers.is_empty() {
            display.source.list_summary =
                format!("客户：{}", customers.into_iter().collect::<Vec<_>>().join("、"));
        }
    }
    for source in &display.source_sales {
        super::brief::push_document_section(
            &mut display.source.extra_sections,
            "来源销售单",
            Some(&source.document_no),
            Some(&source.document_id),
        );
    }

    fact.display.subject_briefs.insert(
        snapshot.subject_version.to_string(),
        WorkbenchSubjectDisplay {
            counterparty_label: display.counterparty_label,
            impact_summary: display.impact_summary,
            brief_source: Some(display.source),
        },
    );
}

// 组装审批展示快照时，旧快照只展示实际保存的金额、数量与提交时间；不得从当前单据补历史字段。
fn apply_legacy(fact: &mut super::WorkbenchObjectFact, snapshot: &ApprovalSubjectSnapshot) {
    use super::brief::{ObjectBriefSource, format_instant_datetime, format_quantity, push_section};
    if super::approval_list::document_summary(fact, Some(snapshot.subject_version)).is_some() {
        return;
    }

    let label = match snapshot.document_type {
        DocumentType::CustomerReceipt => "回款金额",
        DocumentType::CustomerRefund | DocumentType::SupplierRefund => "退款金额",
        DocumentType::ReceiptReversal | DocumentType::PaymentReversal => "冲正金额",
        DocumentType::StockAdjustment => "调整成本",
        DocumentType::SalesReturnCase => "应退/抵扣金额",
        DocumentType::PurchaseReturnOrder => "采购退货扣款金额",
        _ => return,
    };
    let mut source = ObjectBriefSource::default();
    push_section(
        &mut source.extra_sections,
        "历史资料",
        Some("旧审批仅保留基础快照，未保存的明细和业务字段无法还原"),
        false,
    );
    if let Some(amount) = &snapshot.payload.total_amount {
        push_section(
            &mut source.extra_sections,
            label,
            Some(&super::presentation::format_yuan(amount)),
            true,
        );
    }
    if let Some(quantity) = &snapshot.payload.total_quantity {
        push_section(&mut source.extra_sections, "数量", Some(&format_quantity(quantity, None)), true);
    }
    push_section(
        &mut source.extra_sections,
        "提交时间",
        Some(&format_instant_datetime(snapshot.payload.submitted_at)),
        false,
    );
    source.list_summary = "历史审批 · 部分资料未保存".into();

    fact.display.subject_briefs.insert(
        snapshot.subject_version.to_string(),
        WorkbenchSubjectDisplay {
            counterparty_label: None,
            impact_summary: None,
            brief_source: Some(source),
        },
    );
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_workflow::entity::approval_integration::ApprovalSubjectSnapshotPayload;

    use super::super::brief::{BriefSection, ObjectBriefSource};
    use super::*;

    // 验证审批展示快照：六类原本可被草稿覆盖的单据，都必须优先读取对应版本的冻结字段。
    #[test]
    fn snapshots_preserve_history_across_all_mutable_document_types() {
        for kind in [
            DocumentType::CustomerReceipt,
            DocumentType::CustomerRefund,
            DocumentType::SupplierRefund,
            DocumentType::ReceiptReversal,
            DocumentType::PaymentReversal,
            DocumentType::StockAdjustment,
        ] {
            let snapshot = snapshot(kind);
            let policy = object_policy(WorkItemType::DocumentApproval, kind.as_str()).unwrap();
            let mut fact = super::super::WorkbenchObjectFact::from_authority(
                erp_workflow::ports::ObjectFact::new("document", "当前单据", "owner"),
            );
            fact.display.counterparty_label = Some("当前往来方".into());
            fact.display.brief_source =
                Some(ObjectBriefSource { list_summary: "当前草稿".into(), ..Default::default() });
            let mut facts = WorkbenchObjectFactMap::from([((policy.object_kind, "document".into()), fact)]);

            apply_snapshot(&mut facts, snapshot.clone());
            let fact = facts.get_mut(&(policy.object_kind, "document".into())).unwrap();
            fact.display.brief_source.as_mut().unwrap().list_summary = "再次修改".into();
            let old = super::super::approval_list::document_summary(fact, Some(1)).unwrap();
            assert_eq!(old.counterparty_label.as_deref(), Some("原往来方"));
            assert!(old.summary_sections.iter().any(|s| s.value == "原始原因"));
            assert!(!old.list_summary.contains("修改"));
            assert!(super::super::approval_list::document_summary(fact, Some(2)).is_none());

            let mut missing = snapshot;
            missing.subject_version = 3;
            missing.display = None;
            apply_snapshot(&mut facts, missing);
            let old = super::super::approval_list::document_summary(
                &facts[&(policy.object_kind, "document".into())],
                Some(3),
            )
            .unwrap();
            assert!(old.counterparty_label.is_none());
            assert!(old.summary_sections.iter().any(|s| s.label == "历史资料"));
        }
    }

    #[test]
    fn purchase_queue_uses_frozen_customer_without_changing_supplier_identity() {
        use erp_workflow::entity::approval_integration::display_snapshot::ApprovalRelatedSalesSnapshot;
        let mut snapshot = snapshot(DocumentType::PurchaseOrder);
        let display = snapshot.display.as_mut().unwrap();
        display.source.list_summary = "旧供应商摘要".into();
        display.source_sales = vec![ApprovalRelatedSalesSnapshot {
            document_id: "sales-1".into(),
            document_no: "XS-1".into(),
            revision_id: "revision-1".into(),
            revision_no: 1,
            source: ObjectBriefSource { customer: Some("冻结客户".into()), ..Default::default() },
        }];
        let policy =
            object_policy(WorkItemType::DocumentApproval, DocumentType::PurchaseOrder.as_str()).unwrap();
        let fact = super::super::WorkbenchObjectFact::from_authority(erp_workflow::ports::ObjectFact::new(
            "document",
            "采购单",
            "owner",
        ));
        let key = (policy.object_kind, "document".into());
        let mut facts = WorkbenchObjectFactMap::from([(key.clone(), fact)]);

        apply_snapshot(&mut facts, snapshot.clone());
        let summary = super::super::approval_list::document_summary(&facts[&key], Some(1)).unwrap();
        assert_eq!(summary.counterparty_label.as_deref(), Some("原往来方"));
        assert_eq!(summary.list_summary, "客户：冻结客户");

        snapshot.subject_version = 2;
        snapshot.display.as_mut().unwrap().source_sales.clear();
        apply_snapshot(&mut facts, snapshot);
        let summary = super::super::approval_list::document_summary(&facts[&key], Some(2)).unwrap();
        assert_eq!(summary.list_summary, "旧供应商摘要");
    }

    // 验证审批展示快照：快照没有授权对象时不得制造可读事实。
    #[test]
    fn snapshot_does_not_create_authority() {
        let mut facts = WorkbenchObjectFactMap::new();
        apply_snapshot(&mut facts, snapshot(DocumentType::CustomerReceipt));
        assert!(facts.is_empty());
    }

    fn snapshot(kind: DocumentType) -> ApprovalSubjectSnapshot {
        let mut snapshot = ApprovalSubjectSnapshot::new(
            erp_core::ids::ApprovalSubjectSnapshotId::new("snapshot"),
            bpm::ApprovalProcessInstanceId::new("instance"),
            kind,
            "document",
            1,
            ApprovalSubjectSnapshotPayload {
                document_no: "NO-1".into(),
                responsible_org_id: "org".into(),
                submitted_by: "owner".into(),
                submitted_at: Instant::from_unix_secs(1800000000),
                counterparty: None,
                total_amount: Some("100".parse().unwrap()),
                total_quantity: Some("2".parse().unwrap()),
                line_count: 1,
            },
        )
        .unwrap();
        snapshot.display = Some(ApprovalDisplaySnapshot {
            root_document_id: "document".into(),
            counterparty_label: Some("原往来方".into()),
            impact_summary: None,
            source: ObjectBriefSource {
                extra_sections: vec![BriefSection {
                    label: "原因".into(),
                    value: "原始原因".into(),
                    numeric: false,
                    object_id: None,
                }],
                ..Default::default()
            },
            invoice_request: None,
            source_sales: Vec::new(),
        });
        snapshot
    }
}
