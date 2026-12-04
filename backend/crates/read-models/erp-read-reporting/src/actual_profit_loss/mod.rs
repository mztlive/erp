//! 非卡券实际经营盈亏：正式收入、成本归属和完整性的一致快照查询。
use std::sync::Arc;

use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::internal;
mod access;
mod attribution;
mod calculation;
mod directory;
pub mod dto;
mod export;
mod projection;
mod query;
mod source;

use application_core::{AuditActor, EmptyScopeVersion, ScopeVersion};
use dto::{PeriodBasisConfig, PeriodBasisOption, ProfitLossExport, ProfitLossQuery, ProfitLossView};
use erp_sales::service::sales_order::access::SalesReadContext;
use mongodb::Database;
use persistence_core::Transactional;

use crate::{Error, Result};

/// 入口复核的成本详情动作资格；销售单数据范围仍由读取事务独立解析。
pub struct ProfitLossAccess {
    pub can_drill_cost: bool,
}
/// 混合读取仅通过各拥有领域仓储执行。
#[derive(Clone)]
pub struct ActualProfitLossReadModel {
    db: Database,
    rbac: Arc<AuthorizationService>,
}
impl ActualProfitLossReadModel {
    /// 装配实际盈亏报表时，复用应用数据库与 RBAC，不持有独立连接或缓存旧权限。
    ///
    /// # 参数
    /// `db`、`rbac` 必须来自同一应用组合根。
    ///
    /// # 返回
    /// 返回执行一致快照查询的读模型。
    pub fn new(db: Database, rbac: Arc<AuthorizationService>) -> Self {
        Self { db, rbac }
    }
    /// 处理实际盈亏报表时，提供已实现的口径，由用户显式选择，不伪装已配置财务收入确认规则。
    ///
    /// # 参数
    /// `actor` 为当前已认证账号。
    ///
    /// # 返回
    /// 返回已实现的销售单生效日口径。
    ///
    /// # 错误
    /// 无成本列表资格、账号无效或授权读取失败时拒绝。
    pub async fn period_basis(&self, actor: &AuditActor) -> Result<PeriodBasisConfig> {
        let this = self.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    this.rbac
                        .require(
                            &actor,
                            &internal::PROFIT_LOSS_PERIOD_BASIS,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;
                    Ok(period_basis_config())
                })
            })
            .await
    }
    /// 打开实际盈亏报表时，返回同一授权和筛选下的分页明细，以及基于完整匹配集合的指标、趋势和覆盖率。
    ///
    /// # 参数
    /// `query` 为业务筛选；`actor` 为认证用户；`access` 不能替代事务内的对象授权。
    ///
    /// # 返回
    /// 返回同一筛选下的分页视图；指标、趋势和覆盖率按全量匹配订单计算。
    ///
    /// # 错误
    /// 参数非法、缺少同角色完整权限、范围版本变化或来源读取失败时返回错误。
    pub async fn view(
        &self,
        query: ProfitLossQuery,
        access: ProfitLossAccess,
        actor: &AuditActor,
    ) -> Result<ProfitLossView> {
        self.read(query, access, actor, false).await
    }
    /// 生成实际盈亏报表导出内容时，重新查询当前授权下全部匹配行并同步生成 CSV；不接受客户端水印和金额。
    ///
    /// # 参数
    /// * `query` - 业务筛选；分页参数不截断导出行。
    /// * `access` - 入口成本详情资格，不能替代事务内的对象授权。
    ///
    /// # 返回
    /// 返回当前筛选的全量 CSV，分页参数不截断行集合。
    ///
    /// # 错误
    /// 与 [`Self::view`] 相同；返回前授权重验失败时不得交付文件。
    pub async fn export(
        &self,
        query: ProfitLossQuery,
        access: ProfitLossAccess,
        actor: &AuditActor,
    ) -> Result<ProfitLossExport> {
        Ok(export::export(self.read(query, access, actor, true).await?))
    }
    // 实际盈亏的列表与导出共用同一授权快照生成投影，并在交付前重新检查权限和范围。
    async fn read(
        &self,
        query: ProfitLossQuery,
        access: ProfitLossAccess,
        actor: &AuditActor,
        export: bool,
    ) -> Result<ProfitLossView> {
        let (sources, query, context) = self.snapshot(query, actor).await?;

        let as_of = context.as_of.as_utc();
        let orders = calculation::calculate(&sources, as_of.timestamp(), access.can_drill_cost)?;
        let mut view = projection::project(
            orders,
            &query,
            &as_of.to_rfc3339(),
            export,
            "销售单当前授权范围；贡献按首次生效归属",
        )?;

        self.recheck(&query, actor, &context.scope_version).await?;
        view.scope.permission_version = context.scope_version.clone();
        view.scope_version = context.scope_version.clone();
        Ok(view)
    }

    // 交付实际盈亏报表结果前，在新的读取事务内重验账号、组织、协作及业务责任集合，防止返回旧宽范围文件。
    async fn recheck(&self, query: &ProfitLossQuery, actor: &AuditActor, expected: &str) -> Result<()> {
        let this = self.clone();
        let query = query.clone();
        let actor = actor.clone();
        let current = self
            .db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (context, scope) = this.authorized_scope(&actor, executor).await?;
                    context.ensure_current(executor)?;

                    let orders =
                        source::authorized_orders(&this.db, &query, query.validate()?, scope, executor)
                            .await?;
                    context.validate(executor).await?;
                    Ok::<_, crate::Error>(source::version(&context.scope_version, &orders))
                })
            })
            .await?;

        ensure_version(Some(expected), &current)
    }

    // 处理实际盈亏报表时，授权和销售、成本事实由同一只读事务装载，期间超限整体拒绝。
    async fn snapshot(
        &self,
        query: ProfitLossQuery,
        actor: &AuditActor,
    ) -> Result<(source::Sources, ProfitLossQuery, SalesReadContext)> {
        let bounds = query.validate()?;
        let this = self.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (mut context, scope) = this.authorized_scope(&actor, executor).await?;
                    context.ensure_current(executor)?;

                    let sources = source::Sources::load(&this.db, &query, bounds, scope, executor).await?;

                    context.validate(executor).await?;
                    context.map_read_version(|base| source::version(base, &sources.orders));
                    ensure_version(query.scope_version.as_deref(), &context.scope_version)?;
                    Ok((sources, query, context))
                })
            })
            .await
    }
}

// 处理实际盈亏报表时，已发布的期间口径配置；授权入口通过后才向当前账号返回。
fn period_basis_config() -> PeriodBasisConfig {
    PeriodBasisConfig { configuration_version: query::FORMULA_VERSION.into(), allowed_period_bases: vec![PeriodBasisOption { code: query::PERIOD_BASIS.into(), label: query::BASIS_LABEL.into(), explanation: "按上海自然日的销售单首次生效日期选单，采用当前正式收入与查询时点累计实际成本；后补费用会更新原订单盈亏。".into() }] }
}

// 读取实际盈亏的下一页或生成文件时核对已携带的范围版本，避免拼接授权变化前后的数据。
fn ensure_version(expected: Option<&str>, current: &str) -> Result<()> {
    ScopeVersion::new(expected, EmptyScopeVersion::Provided)
        .verify(current)
        .map_err(|error| Error::data_scope_changed(error.detail()))
}

#[cfg(test)]
mod tests;
