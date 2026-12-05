//! 授权客户目录与单客详情的跨域展示查询。

mod query;
mod scope;

use std::collections::HashMap;
use std::sync::Arc;

use erp_core::ids::PartyId;
use erp_customer::dto::customer::{CustomerOwnerView, CustomerScope, CustomerView};
use erp_customer::repository::CustomerAccountRow;
use erp_customer::{CustomerAccess, CustomerAssignment};
use erp_identity::{AccountDirectoryService, AuthorizationService};
use erp_party::PartyExt;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

/// 使用共享授权服务读取客户账户及当前主体名称和负责人。
#[derive(Clone)]
pub struct CustomerReadService {
    db: Database,
    access: CustomerAccess,
    accounts: AccountDirectoryService,
}

impl CustomerReadService {
    /// 绑定本次客户查询使用的数据库及共享授权服务。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self {
            access: CustomerAccess::new(db.clone(), authorization),
            accounts: AccountDirectoryService::new(db.clone()),
            db,
        }
    }
}

struct PartyIdentityFact {
    party_id: String,
    party_no: String,
    legal_name: Option<String>,
    short_name: Option<String>,
}

async fn party_identities(
    db: &Database,
    party_ids: &[PartyId],
    executor: &mut dyn Executor,
) -> Result<Vec<PartyIdentityFact>> {
    let (parties, revisions) = db.party().list_with_current_revisions(party_ids, executor).await?;
    let revisions: HashMap<_, _> = revisions.into_iter().map(|r| (r.base.id.clone(), r)).collect();
    Ok(parties
        .into_iter()
        .map(|party| {
            let current = party.stable.current_revision_id.as_ref().and_then(|id| revisions.get(id));
            PartyIdentityFact {
                party_id: party.base.id,
                party_no: party.party_no,
                legal_name: current.map(|revision| revision.legal_name.clone()),
                short_name: current.and_then(|revision| revision.short_name.clone()),
            }
        })
        .collect())
}

// 按客户和主体的稳定 ID 对齐批量查询结果，为目录行补全主体身份及负责人。
//
// 主体身份、负责人与目录标签按 ID 对齐；缺失的主体或归属不补造记录。
//
// # 参数
// * `rows` - 客户角色投影行，决定结果顺序
// * `identities` - 主体身份事实；同一 `party_id` 后者覆盖前者
// * `assignments` - 归属行，按客户分组
// * `actor_user_id` - 当前账号，用于目录标签
// * `requested_scope` - 页面请求的目录范围
// * `account_names` - 账号显示名
//
// 按 `rows` 顺序返回已填充主体、负责人和范围标签的客户视图。
fn assemble_customer_views(
    rows: Vec<CustomerAccountRow>,
    identities: Vec<PartyIdentityFact>,
    assignments: Vec<CustomerAssignment>,
    actor_user_id: &str,
    requested_scope: CustomerScope,
    account_names: HashMap<String, String>,
) -> Vec<CustomerView> {
    let identities: HashMap<String, PartyIdentityFact> =
        identities.into_iter().map(|fact| (fact.party_id.clone(), fact)).collect();
    let mut assignments_by_customer: HashMap<String, Vec<CustomerAssignment>> = HashMap::new();
    for assignment in assignments {
        assignments_by_customer.entry(assignment.customer_id.to_string()).or_default().push(assignment);
    }

    rows.into_iter()
        .map(|row| {
            let identity = identities.get(&row.party_id);
            let assignments = assignments_by_customer.get(&row.id).map(Vec::as_slice).unwrap_or_default();
            let (owner_user_id, owner_user_name, collaborator_count) =
                CustomerAssignment::owner_summary(assignments, &account_names);
            let scope_tags = CustomerScope::tags_for(
                assignments,
                owner_user_id.as_deref(),
                actor_user_id,
                requested_scope,
            );

            let mut view = CustomerView::from_account_parts(
                row.id,
                row.party_id,
                row.customer_no,
                row.default_payment_term_id,
                row.status,
                row.version,
                row.created_at,
                row.updated_at,
            );
            view.party_no = identity.map(|fact| fact.party_no.clone());
            view.legal_name = identity.and_then(|fact| fact.legal_name.clone());
            view.short_name = identity.and_then(|fact| fact.short_name.clone());

            view.owners = CustomerAssignment::owner_ids(assignments)
                .into_iter()
                .map(|user_id| CustomerOwnerView { user_name: account_names.get(&user_id).cloned(), user_id })
                .collect();
            view.owner_user_id = owner_user_id;
            view.owner_user_name = owner_user_name;
            view.collaborator_count = collaborator_count;
            view.scope_tags = scope_tags;
            view
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::BusinessDate;
    use erp_customer::AssignmentRole;

    use super::*;

    #[test]
    fn assemble_views_hydrates_party_and_scope_tags() {
        let mut row = CustomerAccountRow::new("customer-1", "party-1", "C-1");
        row.version = 1;
        row.created_at = 1;
        row.updated_at = 1;
        let identity = PartyIdentityFact {
            party_id: "party-1".to_string(),
            party_no: "P-1".to_string(),
            legal_name: Some("示例".to_string()),
            short_name: Some("示".to_string()),
        };
        let assignment = CustomerAssignment::new(
            erp_customer::entity::customer::CustomerAssignmentId::new("asg-1"),
            erp_customer::entity::customer::CustomerAssignmentData {
                customer_id: erp_customer::entity::customer::CustomerAccountId::new("customer-1"),
                user_id: "actor-1".to_string(),
                assignment_role: AssignmentRole::Owner,
                valid_from: BusinessDate::from_ymd(2026, 1, 1).unwrap(),
                valid_to: None,
                change_reason: "首次指派".to_string(),
            },
        )
        .unwrap();

        let views = assemble_customer_views(
            vec![row],
            vec![identity],
            vec![assignment],
            "actor-1",
            CustomerScope::Mine,
            [("actor-1".to_string(), "张三".to_string())].into_iter().collect(),
        );

        assert_eq!(views[0].party_no.as_deref(), Some("P-1"));
        assert_eq!(views[0].legal_name.as_deref(), Some("示例"));
        assert_eq!(views[0].owner_user_name.as_deref(), Some("张三"));
        assert!(views[0].scope_tags.contains(&CustomerScope::Mine));
    }
}
