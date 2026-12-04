//! 供应商列表查询编排。

use std::collections::HashMap;

use crate::Result;
use erp_party::PartyExt;
use erp_supplier::dto::supplier::{SortDir, SupplierListQuery, SupplierQualificationHealth};
use erp_supplier::entity::supplier::SupplierCommercialProfileRevision;
use erp_supplier::entity::supplier::supplier_commercial_profile_revision::commercial_party_ids;
use erp_supplier::repository::SupplierListSearchInput;
use mongodb::Database;

// 供应商列表业务查询参数的仓储搜索输入组织（保留在 Service）。
// DTO→仓储的健康映射经 [`SupplierQualificationHealth::to_repository_filter`]单一转换入口
// （erp-supplier-008），调用处只剩一句转换。
// 返回携带有效授权凭证的仓储列表搜索输入。
// `keyword_party_ids`：关键词命中的主体 ID，由主体仓储预先解析。
pub(super) fn supplier_list_search_input(
    query: &SupplierListQuery,
    as_of: String,
    keyword_party_ids: Option<Vec<erp_core::ids::PartyId>>,
    authorized_scope: erp_supplier::repository::scope::SupplierReadScope,
) -> SupplierListSearchInput {
    let qualification_health =
        query.qualification_health.map(SupplierQualificationHealth::to_repository_filter);
    SupplierListSearchInput {
        keyword: query.keyword.clone(),
        party_id: query.party_id.clone(),
        keyword_party_ids,
        status: query.status,
        capability_codes: query.capability_codes.clone(),
        qualification_types: query.qualification_types.clone(),
        qualification_health,
        as_of,
        page: query.paging.page,
        page_size: query.paging.page_size,
        sort_by: Some(query.paging.sort_by.to_string()),
        sort_ascending: matches!(query.paging.sort_dir, SortDir::Asc),
        authorized_scope,
        maintainer_user_ids: query.owner_user_ids.as_ref().map(|ids| ids.as_slice().to_vec()),
        capability_owner_user_ids: query
            .capability_owner_user_ids
            .as_ref()
            .map(|ids| ids.as_slice().to_vec())
            .unwrap_or_default(),
    }
}

// 批量读取当前页签约/付款主体的法定名称。
// 返回主体 ID 到法定名称的映射；无主体引用时不访问端口。
// 主体查询失败时返回仓储或映射错误。
pub(super) async fn load_entity_names(
    db: &Database,
    profiles: &[SupplierCommercialProfileRevision],
    executor: &mut dyn persistence_core::Executor,
) -> Result<HashMap<String, String>> {
    let ids = commercial_party_ids(profiles);
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(db.party().current_legal_names_by_party_ids(&ids, executor).await?)
}
