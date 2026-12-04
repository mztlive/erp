//! SKU 配送覆盖读取：销售录入收货地址时的实时提示（不暴露供应商），以及公司商品池
//! 地区筛选预算所需的事实。两者共用同一有效供给口径与逐地区合并规则。

use application_core::AuditActor;
use erp_core::common::time::BusinessDate;
use erp_core::delivery_coverage::{DeliveryReach, delivery_reach};
use erp_core::delivery_policy::DeliveryPolicy;
use erp_core::ids::SkuId;
use erp_core::region::RegionCode;
use erp_identity::AuthorizationService;
use erp_procurement::entity::purchase_order::CreationBasisFacts;
use erp_read_catalog::delivery_coverage::effective_supply;
use erp_supply::entity::supplier_offering::{SkuDeliveryCoverage, SkuDeliveryCoverageMemo};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use serde::{Deserialize, Serialize};

use super::require_sellable_read;
use crate::purchase_center::repository::load_creation_basis_facts;
use crate::{Error, Result};

const MAX_LINES: usize = 100;
const MAX_REGIONS_PER_LINE: usize = 100;

/// 一条商品的收货地区。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryCoverageLineInput {
    /// 公司 SKU。
    pub sku_id: String,
    /// 收货地区代码。
    #[serde(default)]
    pub region_codes: Vec<String>,
}

/// 配送提示请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryCoverageRequest {
    /// 商品与收货地区。
    pub lines: Vec<DeliveryCoverageLineInput>,
}

/// 配送提示。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeliveryCoverageHint {
    /// 无需提示。
    None,
    /// 所有有效供给的代发与集采都不配送。
    NoSupply,
    /// 代发均不配送，集采只能运费另计。
    BulkFreightExtraOnly,
}

/// 一个商品、地区的提示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeliveryCoverageItemView {
    /// 公司 SKU。
    pub sku_id: String,
    /// 收货地区代码。
    pub region_code: String,
    /// 提示。
    pub hint: DeliveryCoverageHint,
}

/// 配送提示结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeliveryCoverageView {
    /// 逐商品、地区的提示。
    pub items: Vec<DeliveryCoverageItemView>,
}

/// 依据有效供给的配送政策判定一个地区的提示。
///
/// # 参数
/// * `policies` - 该 SKU 全部有效且可供供给的生效政策
/// * `region` - 收货地区
///
/// # 返回
/// 没有有效供给时不提示（由销售资格另行约束）；代发与集采都不配送时提示无可配送供给；
/// 代发都不配送且集采只能运费另计时提示需另付运费。
pub fn coverage_hint(policies: &[&DeliveryPolicy], region: &RegionCode) -> DeliveryCoverageHint {
    if policies.is_empty() {
        return DeliveryCoverageHint::None;
    }
    match delivery_reach(policies, region) {
        DeliveryReach::FreightIncluded => DeliveryCoverageHint::None,
        DeliveryReach::FreightExtra => DeliveryCoverageHint::BulkFreightExtraOnly,
        DeliveryReach::NotDeliverable => DeliveryCoverageHint::NoSupply,
    }
}

/// 销售录入收货地区时，使用可售商品池的固定资格读取当前供给覆盖，按商品和地区生成配送提示。
///
/// # 参数
/// * `authorization` - 组合根共享的统一授权服务。
/// * `req` - 商品与收货地区
///
/// # 返回
/// 返回逐商品、地区的提示，地区去重且保持输入顺序。
///
/// # 错误
/// 行数或地区数超限、地区代码非法或供给事实读取失败时返回错误。
pub async fn sellable_delivery_coverage(
    db: &Database,
    req: DeliveryCoverageRequest,
    authorization: &AuthorizationService,
    actor: &AuditActor,
) -> Result<DeliveryCoverageView> {
    let (db, authorization, actor) = (db.clone(), authorization.clone(), actor.clone());
    db.client()
        .clone()
        .with_transaction(move |executor| {
            Box::pin(async move { delivery_snapshot(&db, req, &authorization, &actor, executor).await })
        })
        .await
}

// 查询配送提示时，沿商品池相同的固定功能资格读取供给、按请求投影地区，并在交付前确认原快照仍有效。
async fn delivery_snapshot(
    db: &Database,
    req: DeliveryCoverageRequest,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<DeliveryCoverageView> {
    let boundary = require_sellable_read(authorization, actor, executor).await?;
    if req.lines.len() > MAX_LINES
        || req.lines.iter().any(|line| line.region_codes.len() > MAX_REGIONS_PER_LINE)
    {
        return Err(Error::delivery_coverage_query_limit());
    }

    let sku_ids = req.lines.iter().map(|line| SkuId::new(line.sku_id.trim())).collect::<Vec<_>>();
    let facts = load_creation_basis_facts(db, &sku_ids, executor).await?;
    let view = delivery_view(&req, &facts)?;

    if !boundary.is_current(executor) {
        return Err(Error::delivery_coverage_query_expired());
    }
    Ok(view)
}

// 生成 SKU 配送覆盖视图时，仅投影当前快照的供给事实，地区去重且保留请求顺序。
fn delivery_view(req: &DeliveryCoverageRequest, facts: &CreationBasisFacts) -> Result<DeliveryCoverageView> {
    let supplies = effective_supply(facts, BusinessDate::today());
    let mut items = Vec::new();
    for line in &req.lines {
        let sku_id = line.sku_id.trim();
        let line_policies = supplies.get(sku_id).map(|supply| supply.policies.as_slice()).unwrap_or_default();
        let mut seen = Vec::new();
        for code in &line.region_codes {
            let region = RegionCode::parse(code).map_err(|error| {
                tracing::debug!(%error, "配送地区校验失败");
                Error::delivery_area_not_found()
            })?;
            if seen.contains(&region) {
                continue;
            }
            items.push(DeliveryCoverageItemView {
                sku_id: sku_id.to_string(),
                region_code: region.to_string(),
                hint: coverage_hint(&line_policies.iter().collect::<Vec<_>>(), &region),
            });
            seen.push(region);
        }
    }
    Ok(DeliveryCoverageView { items })
}

/// 使用原执行器计算并返回待保存的 SKU 配送覆盖记录。
pub async fn delivery_coverage_refresh_records(
    db: &Database,
    sku_ids: &[String],
    today: BusinessDate,
    computed_at: i64,
    memo: &mut SkuDeliveryCoverageMemo,
    executor: &mut dyn Executor,
) -> Result<Vec<SkuDeliveryCoverage>> {
    Ok(erp_read_catalog::delivery_coverage::delivery_coverage_refresh_records(
        db,
        sku_ids,
        today,
        computed_at,
        memo,
        executor,
    )
    .await?)
}

#[cfg(test)]
mod tests {
    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_core::delivery_policy::{DeliveryPolicy, DeliveryRegionRule, DeliveryRuleSet, DeliveryTerm};
    use erp_core::region::RegionCode;
    use erp_identity::testing::unavailable_authorization;
    use erp_procurement::entity::purchase_order::CreationBasisFacts;
    use persistence_core::ReadExecutor;
    use persistence_core::testing::SnapshotExecutor;

    use super::{
        DeliveryCoverageHint, DeliveryCoverageLineInput, DeliveryCoverageRequest, coverage_hint,
        delivery_snapshot, delivery_view,
    };
    use crate::Error;

    #[tokio::test]
    async fn delivery_snapshot_rejects_non_snapshot_and_authorization_failure_before_supply_reads() {
        let client =
            mongodb::Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1").await.unwrap();
        let db = client.database("delivery_snapshot_contract");
        let actor = AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin);
        let authorization = unavailable_authorization();
        let req = DeliveryCoverageRequest { lines: Vec::new() };

        let result =
            delivery_snapshot(&db, req.clone(), &authorization, &actor, &mut ReadExecutor::default()).await;
        assert!(
            matches!(result, Err(Error::ValidationError(reason)) if reason == "暂时无法查询可售商品，请从商品列表重新查询")
        );

        let result =
            delivery_snapshot(&db, req, &authorization, &actor, &mut SnapshotExecutor::default()).await;
        assert!(matches!(result, Err(Error::Internal(reason)) if reason == "测试授权设施不可用"));
    }

    #[test]
    fn delivery_projection_deduplicates_regions_in_request_order_and_rejects_invalid_regions() {
        let req = DeliveryCoverageRequest {
            lines: vec![DeliveryCoverageLineInput {
                sku_id: " sku ".into(),
                region_codes: vec!["440305".into(), "440305".into(), "650102".into()],
            }],
        };
        let facts = CreationBasisFacts::default();
        let view = delivery_view(&req, &facts).unwrap();
        assert_eq!(
            view.items
                .iter()
                .map(|item| (item.sku_id.as_str(), item.region_code.as_str(), item.hint))
                .collect::<Vec<_>>(),
            vec![
                ("sku", "440305", DeliveryCoverageHint::None),
                ("sku", "650102", DeliveryCoverageHint::None)
            ]
        );

        let invalid = DeliveryCoverageRequest {
            lines: vec![DeliveryCoverageLineInput {
                sku_id: "sku".into(),
                region_codes: vec!["invalid".into()],
            }],
        };
        assert!(matches!(delivery_view(&invalid, &facts), Err(Error::ValidationError(_))));
    }

    fn code(value: &str) -> RegionCode {
        RegionCode::parse(value).unwrap()
    }

    fn policy(dropship_xinjiang: DeliveryTerm, bulk_default: DeliveryTerm) -> DeliveryPolicy {
        DeliveryPolicy::new(
            DeliveryRuleSet {
                default_term: DeliveryTerm::FreightIncluded,
                rules: vec![DeliveryRegionRule { region_code: code("650000"), term: dropship_xinjiang }],
            },
            DeliveryRuleSet::uniform(bulk_default),
        )
        .unwrap()
    }

    #[test]
    fn no_supply_when_every_offering_refuses_both_modes() {
        let refuse = policy(DeliveryTerm::NotDeliverable, DeliveryTerm::NotDeliverable);
        assert_eq!(coverage_hint(&[&refuse], &code("650102")), DeliveryCoverageHint::NoSupply);
        assert_eq!(coverage_hint(&[&refuse], &code("440305")), DeliveryCoverageHint::None);
    }

    #[test]
    fn freight_extra_only_when_dropship_refuses_and_bulk_charges() {
        let charge = policy(DeliveryTerm::NotDeliverable, DeliveryTerm::FreightExtra);
        assert_eq!(coverage_hint(&[&charge], &code("650102")), DeliveryCoverageHint::BulkFreightExtraOnly);
        let free = policy(DeliveryTerm::NotDeliverable, DeliveryTerm::FreightIncluded);
        assert_eq!(coverage_hint(&[&charge, &free], &code("650102")), DeliveryCoverageHint::None);
    }

    #[test]
    fn any_dropship_or_missing_supply_needs_no_hint() {
        let refuse = policy(DeliveryTerm::NotDeliverable, DeliveryTerm::NotDeliverable);
        let open = policy(DeliveryTerm::FreightIncluded, DeliveryTerm::NotDeliverable);
        assert_eq!(coverage_hint(&[&refuse, &open], &code("650102")), DeliveryCoverageHint::None);
        assert_eq!(coverage_hint(&[], &code("650102")), DeliveryCoverageHint::None);
    }
}
