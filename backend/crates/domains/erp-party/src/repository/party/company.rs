//! 公司专用查询始终限定我方公司角色。
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, PageResult, Repository, Result, mongo_ops};

use crate::dto::company::CompanyListParams;
use crate::entity::party::company::identity_name;
use crate::{Party, PartyExt};

// 构建分页前公司筛选条件，列表和总数共用。
fn company_filter(params: &CompanyListParams) -> Document {
    let mut filter = doc! { "deleted_at": 0_i64, "company_profile": { "$type": "object" } };
    if let Some(status) = params.status {
        filter.insert("status", status.as_str());
    }
    if let Some(keyword) = params.keyword.as_deref().filter(|s| !s.trim().is_empty()) {
        let keyword = regex::escape(&identity_name(keyword));
        filter.insert("company_profile.names", doc! { "$regex": keyword, "$options": "i" });
    }
    filter
}

/// 公司专用查询扩展，始终限定我方公司角色。
#[allow(async_fn_in_trait)]
pub trait PartyRepositoryCompanyExt {
    /// 查询公司列表，稳定排序且有界分页。
    ///
    /// 页码缺省为 1，并限制在 `1..=1_000_000`；每页缺省 30，并限制在 `1..=100`。
    /// 结果按 `party_no`、`id` 升序，且只包含未软删除、带 `company_profile` 对象的主体。
    ///
    /// # 参数
    /// * `params` - 关键词、状态与分页条件。
    ///
    /// 返回当前页主体与满足筛选条件的总数。
    ///
    /// 查询或计数失败时返回仓储错误。
    async fn companies(
        &self,
        params: &CompanyListParams,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<Party>>;

    /// 精确解析启用公司的全称、简称或别名；不使用模糊结果猜测身份。
    ///
    /// 名称经 `identity_name` 规范化后与 `company_profile.names` 相等，且 `status` 为 `active`。
    ///
    /// # 参数
    /// * `name` - 公司全称、简称或别名。
    ///
    /// 命中启用公司时返回该主体；无匹配或已停用时返回 `None`。
    ///
    /// 查询失败时返回仓储错误。
    async fn company_by_name(&self, name: &str, executor: &mut dyn Executor) -> Result<Option<Party>>;
}

impl PartyRepositoryCompanyExt for Repository<'_, Party> {
    async fn companies(
        &self,
        params: &CompanyListParams,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<Party>> {
        let page = params.page.unwrap_or(1).clamp(1, 1_000_000);
        let size = params.page_size.unwrap_or(30).clamp(1, 100);
        let options = FindOptions::builder()
            .sort(doc! { "party_no": 1, "id": 1 })
            .skip((page - 1) * u64::from(size))
            .limit(i64::from(size))
            .build();
        let items =
            mongo_ops::find_many(&self.collection(), company_filter(params), options, executor).await?;
        let total = mongo_ops::count_documents(&self.collection(), company_filter(params), executor).await?;
        Ok(PageResult { items, total: total as i64 })
    }

    async fn company_by_name(&self, name: &str, executor: &mut dyn Executor) -> Result<Option<Party>> {
        self.find_one(doc! { "company_profile.names": identity_name(name), "status": "active" }, executor)
            .await
    }
}

/// 核对预存款付款主体仍是有效的我方公司，返回本次授权使用的业务版本。
pub async fn deposit_payer_version(
    db: &mongodb::Database,
    id: &str,
    executor: &mut dyn Executor,
) -> erp_identity::Result<u64> {
    let party = db
        .parties()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::error::messages::company::deposit_payer_missing)?;
    if !party.is_active() || party.company_profile.is_none() {
        return Err(crate::error::messages::company::deposit_payer_inactive());
    }
    Ok(party.base.version)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn company_filter_never_includes_other_party_roles() {
        let filter =
            company_filter(&CompanyListParams { keyword: Some("公司(甲)".into()), ..Default::default() });
        assert!(filter.contains_key("company_profile"));
        assert_eq!(
            filter.get_document("company_profile.names").unwrap().get_str("$regex").unwrap(),
            "公司\\(甲\\)"
        );
    }
}
