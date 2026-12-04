//! 资金根授权在数据库水合及分页前统一执行。
use erp_finance::repository::authorization::FundsRoot;
use mongodb::bson::Document;
use persistence_core::Executor;

use super::super::{FundsAccess, FundsAuthorization};
use crate::Result;

impl FundsAccess {
    // 确定财务来源范围的适用条件时，在水合单个资金根前执行同一凭证的完整根过滤。
    //
    // 调用参数：
    // authorization 为当前根凭证，id 为真实根身份，executor 为原读取阶段。
    //
    // 根存在且固定来源及完整性要求满足时成功。
    //
    // 失败边界：
    // 根缺失或无权均返回 NotFound，数据库与凭证错误原样传播。
    pub(in crate::finance::funds_scope) async fn require_visible_root(
        &self,
        authorization: &FundsAuthorization,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let access = authorization.root_access()?;
        if !FundsRoot::visible(&self.db, id, access, executor).await? {
            return Err(crate::errors::funds_document_not_visible());
        }
        Ok(())
    }
}

impl FundsAuthorization {
    // 组装财务来源范围的聚合管道时，保留根身份且在分页前应用完整授权与真实来源完整性。
    //
    // 只读根关联过滤；不展开根记录或交付额外字段。
    //
    // 失败边界：
    // 无凭证时产生拒绝全部的过滤。
    pub(in crate::finance::funds_scope) fn guard_stages(&self) -> Vec<Document> {
        FundsRoot::guard_stages(self.access.as_deref())
    }
}
