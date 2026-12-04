//! `supplier_offering` 与不可变商业条款修订。
//!
//! 供给直接连接公司 SKU 与供应商。供应商侧订货编码属于供给身份，不再通过
//! 供应商商品/SKU 主档或映射间接取得。价格、税率、起订量和有效期属于
//! 不可变修订；实时库存与可供状态由 `supplier_offering_availability` 承担。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::revision::RevisionBase;
use erp_core::common::stable::StableBase;
use erp_core::common::time::BusinessDate;
use erp_core::ids::{
    SkuId, SupplierAccountId, SupplierApiConnectionId, SupplierCommercialProfileRevisionId,
    SupplierDeliveryTemplateId, SupplierOfferingId, SupplierOfferingRevisionId,
};
use erp_core::money::{Quantity, Rate, UnitPrice, round_to_cent};
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::entity::source_purchase::SourcePurchaseTerms;
use crate::entity::supplier_offering::{OfferingRevisionImpact, OfferingSourceType, OfferingStatus};

const SUPPLIER_CODE_MAX_LEN: usize = 128;
const TIMEZONE_MAX_LEN: usize = 64;
const CALENDAR_VERSION_MAX_LEN: usize = 64;
const MAX_CAPABILITIES: usize = 50;
const CAPABILITY_MAX_LEN: usize = 64;

/// 供给稳定身份创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierOfferingData {
    /// 公司 SKU。
    pub sku_id: SkuId,
    /// 供应商。
    pub supplier_id: SupplierAccountId,
    /// 供应商侧商品编码；没有 SPU 编码时可为空。
    pub supplier_product_code: Option<String>,
    /// 供应商侧订货 SKU 编码。
    pub supplier_sku_code: String,
    /// 登记来源。
    pub source_type: OfferingSourceType,
    /// API 来源连接；只有 API 来源允许填写。
    pub source_connection_id: Option<SupplierApiConnectionId>,
    /// 供给维护人；禁止用创建人兜底。
    pub maintainer_user_id: String,
    /// 维护人主属内部组织；缺主属组织不得创建。
    pub business_org_unit_id: String,
}

/// 公司 SKU 的供应商供给稳定身份。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct SupplierOffering {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<OfferingStatus>,
    /// 公司 SKU。
    pub sku_id: SkuId,
    /// 供应商。
    pub supplier_id: SupplierAccountId,
    /// 供应商侧商品编码。
    pub supplier_product_code: Option<String>,
    /// 供应商侧订货 SKU 编码。
    pub supplier_sku_code: String,
    /// 登记来源。
    pub source_type: OfferingSourceType,
    /// API 来源连接。
    pub source_connection_id: Option<SupplierApiConnectionId>,
    /// 当前维护人；交接前不得为空。
    #[serde(default)]
    pub maintainer_user_id: String,
    /// 当前业务组织；交接前不得为空。
    #[serde(default)]
    pub business_org_unit_id: String,
    /// 指定的配送模板；为空时跟随供应商默认模板。
    #[serde(default)]
    pub delivery_template_id: Option<SupplierDeliveryTemplateId>,
}

impl PartialEq for SupplierOffering {
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.sku_id == other.sku_id
            && self.supplier_id == other.supplier_id
            && self.supplier_product_code == other.supplier_product_code
            && self.supplier_sku_code == other.supplier_sku_code
            && self.source_type == other.source_type
            && self.source_connection_id == other.source_connection_id
            && self.maintainer_user_id == other.maintainer_user_id
            && self.business_org_unit_id == other.business_org_unit_id
            && self.delivery_template_id == other.delivery_template_id
    }
}

impl Eq for SupplierOffering {}

impl SupplierOffering {
    /// 停供任务可核验的供给及可供版本，历史任务分别使用两类稳定版本键。
    pub fn stopped_versions(
        &self,
        availability: Option<&super::SupplierOfferingAvailability>,
    ) -> Vec<String> {
        let mut versions = Vec::new();
        if self.stable.status == OfferingStatus::Stopped {
            versions.push(format!("offering:{}", self.base.version));
        }
        if let Some(row) = availability
            && row.supplier_offering_id.as_ref() == self.base.id
            && row.availability_status == super::AvailabilityStatus::Stopped
        {
            versions.push(format!("availability:{}", row.base.version));
        }
        versions
    }

    /// 登记公司 SKU 对应的供应商供给身份并规范供应商编码，新关系为启用。供应商 SKU 为空或过长、非 API 来
    /// 源携带连接，或缺显式维护人和主属组织时拒绝；创建人只作审计。
    pub fn new(
        id: SupplierOfferingId,
        data: SupplierOfferingData,
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let supplier_sku_code = normalize_required_text(
            data.supplier_sku_code,
            crate::error::messages::supplier_offering::SKU_SUPPLIER_REQUIRED,
            SUPPLIER_CODE_MAX_LEN,
            crate::error::messages::supplier_offering::SKU_SUPPLIER_TOO_LONG,
        )?;
        let supplier_product_code =
            normalize_optional_text(data.supplier_product_code, "供应商商品编码", SUPPLIER_CODE_MAX_LEN)?;

        let maintainer_user_id = normalize_required_text(
            data.maintainer_user_id,
            crate::error::messages::supplier_offering::SUPPLIER_OFFERING_MAINTENANCE_REQUIRED,
            128,
            crate::error::messages::supplier_offering::MAINTENANCE_TOO_LONG,
        )?;
        let business_org_unit_id = normalize_required_text(
            data.business_org_unit_id,
            crate::error::messages::supplier_offering::SUPPLIER_OFFERING_MAINTENANCE_PRIMARY_ORGANIZATION_MISSING,
            128,
            crate::error::messages::supplier_offering::ORGANIZATION_TOO_LONG,
        )?;
        ensure_source_connection(data.source_type, data.source_connection_id.is_some())?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(OfferingStatus::Active, created_by),
            sku_id: data.sku_id,
            supplier_id: data.supplier_id,
            supplier_product_code,
            supplier_sku_code,
            source_type: data.source_type,
            source_connection_id: data.source_connection_id,
            maintainer_user_id,
            business_org_unit_id,
            delivery_template_id: None,
        })
    }

    /// 指定配送模板或改回跟随供应商默认模板。
    /// 模板必须属于本供给的供应商，归属由 Service 在事务内读取模板后校验。
    /// 指定有变化时返回 `true`。
    /// `template_id`：目标模板；`None` 表示跟随供应商默认模板。
    pub fn assign_delivery_template(
        &mut self,
        template_id: Option<SupplierDeliveryTemplateId>,
        updated_by: impl Into<String>,
    ) -> bool {
        if self.delivery_template_id == template_id {
            return false;
        }
        self.delivery_template_id = template_id;
        self.stable.touch(updated_by);
        true
    }

    /// 设置供给关系状态并记录更新人；由条款修订等用例在完成资格校验后调用。此处不改实时可供或历史条款，
    /// 也不另行判断迁移资格。
    pub fn update_status(&mut self, status: OfferingStatus, updated_by: impl Into<String>) -> Result<()> {
        self.stable.status = status;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 校验供给可用于指定供应商与供应商连接下单。
    /// API 来源供给必须使用登记时的连接；手工和 Excel 来源不绑定连接，但供应商必须始终一致。
    /// 关系一致时返回 `true`。
    pub fn belongs_to_ordering_source(
        &self,
        supplier_id: &SupplierAccountId,
        connection_id: &SupplierApiConnectionId,
    ) -> bool {
        self.supplier_id == *supplier_id
            && self
                .source_connection_id
                .as_ref()
                .is_none_or(|source_connection_id| source_connection_id == connection_id)
    }

    /// 校验当前修订号并计算下一修订号。
    /// 版本一致时返回下一修订号。
    /// 修订号不一致或已达到 `u32` 上限时返回领域错误。
    pub fn next_revision_no(&self, current_revision_no: u32, expected_revision_no: u32) -> Result<u32> {
        if current_revision_no != expected_revision_no {
            return Err(Error::from(
                crate::error::messages::supplier_offering::CURRENT_REVISION_NO_EXPECTED_REVISION_NO_INVALID,
            ));
        }
        current_revision_no
            .checked_add(1)
            .ok_or_else(|| Error::from(crate::error::messages::supplier_offering::LIMIT_INVALID))
    }

    /// 返回下一次成功持久化后的实体版本。
    /// 返回当前乐观锁版本加一。
    /// 当前版本已达到 `u64` 上限时返回领域错误。
    pub fn next_persisted_version(&self) -> Result<u64> {
        self.base
            .version
            .checked_add(1)
            .ok_or_else(|| Error::from(crate::error::messages::supplier_offering::REVISION_LIMIT_INVALID))
    }

    /// 普通后台可供更新前阻止覆盖 API 观察；手工或导入来源继续更新流程，API 来源只能经同步用例写入。
    pub fn ensure_manual_availability_writable(&self) -> Result<()> {
        if self.source_type == OfferingSourceType::Api {
            return Err(Error::from(
                crate::error::messages::supplier_offering::SUPPLIER_INVENTORY_UNSUPPORTED,
            ));
        }
        Ok(())
    }

    /// 判断供给是否已具备可查询、可交接的维护责任事实。
    /// 维护人与业务组织均非空时返回 `true`。
    /// 空维护人不得用创建人顶替；写命令须在交接前阻断。
    pub fn has_responsibility(&self) -> bool {
        !self.maintainer_user_id.trim().is_empty() && !self.business_org_unit_id.trim().is_empty()
    }

    /// 显式交接供给维护人与可选业务组织。
    /// 业务组织不随接收人部门隐式变化；`None` 表示保留原组织。
    /// 责任确有变化时返回 `true`。
    /// 目标为空或与当前完全一致时拒绝。
    /// 只改维护人与业务组织，不改创建人、SKU 或审批任务。
    /// `target_org_unit_id`：显式目标组织；`None` 保留原组织。
    pub fn handover(
        &mut self,
        target_user_id: String,
        target_org_unit_id: Option<String>,
        updated_by: impl Into<String>,
    ) -> Result<bool> {
        let target = normalize_required_text(
            target_user_id,
            crate::error::messages::supplier_offering::HANDOVER_MAINTENANCE_REQUIRED,
            128,
            crate::error::messages::supplier_offering::HANDOVER_MAINTENANCE_TOO_LONG,
        )?;
        let next_org = match target_org_unit_id {
            Some(org) => normalize_required_text(
                org,
                crate::error::messages::shared::ORGANIZATION_REQUIRED,
                128,
                crate::error::messages::shared::ORGANIZATION_TOO_LONG,
            )?,
            None => self.business_org_unit_id.clone(),
        };
        if next_org.is_empty() {
            return Err(Error::from(
                crate::error::messages::supplier_offering::HANDOVER_MAINTENANCE_PRIMARY_ORGANIZATION_MISSING,
            ));
        }
        if target == self.maintainer_user_id && next_org == self.business_org_unit_id {
            return Err(Error::from(crate::error::messages::supplier_offering::MAINTENANCE_INVALID));
        }

        self.maintainer_user_id = target;
        self.business_org_unit_id = next_org;
        self.stable.touch(updated_by);
        Ok(true)
    }
}

/// 供给修订的预填依据。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PrefillSourceRefs {
    /// 税率预填来源。
    pub input_tax_rate: Option<SupplierCommercialProfileRevisionId>,
    /// 生效日期预填值。
    pub valid_from_date: Option<BusinessDate>,
    /// 生效日期预填时区。
    pub valid_from_timezone: Option<String>,
    /// 生效日期预填日历版本。
    pub valid_from_calendar_version: Option<String>,
}

/// 供给商业条款修订创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierOfferingRevisionData {
    /// 所属供给。
    pub supplier_offering_id: SupplierOfferingId,
    /// 修订号。
    pub revision_no: u32,
    /// 一件代发含税价。
    pub dropship_supply_price_gross: UnitPrice,
    /// 一件代发不含税价。
    pub dropship_supply_price_net: UnitPrice,
    /// 集采含税价；未支持集采时为空。
    pub bulk_supply_price_gross: Option<UnitPrice>,
    /// 集采不含税价；与含税价及起订量同时缺失。
    pub bulk_supply_price_net: Option<UnitPrice>,
    /// 进项税率。
    pub input_tax_rate: Rate,
    /// 集采起订量；未支持集采时为空。
    pub bulk_minimum_order_quantity: Option<Quantity>,
    /// 商品级能力。
    pub product_capabilities: Vec<String>,
    /// 生效日期。
    pub valid_from: BusinessDate,
    /// 失效日期。
    pub valid_to: Option<BusinessDate>,
    /// 预填依据。
    pub prefill_source_refs: PrefillSourceRefs,
}

/// 由含税价格构造供给修订数据的输入参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FromGrossPricesParams {
    /// 所属供给。
    pub supplier_offering_id: SupplierOfferingId,
    /// 修订号。
    pub revision_no: u32,
    /// 一件代发含税价。
    pub dropship_supply_price_gross: UnitPrice,
    /// 集采含税价；未支持集采时为空。
    pub bulk_supply_price_gross: Option<UnitPrice>,
    /// 进项税率。
    pub input_tax_rate: Rate,
    /// 集采起订量；未支持集采时为空。
    pub bulk_minimum_order_quantity: Option<Quantity>,
    /// 商品级能力。
    pub product_capabilities: Vec<String>,
    /// 生效日期。
    pub valid_from: BusinessDate,
    /// 失效日期。
    pub valid_to: Option<BusinessDate>,
    /// 预填依据。
    pub prefill_source_refs: PrefillSourceRefs,
}

impl SupplierOfferingRevisionData {
    /// 由含税价格和税率构造完整商业条款数据。
    /// 不含税价格统一按合同规则从含税价格扣除按分舍入的税额，调用方不得重复实现价格换算。
    /// 返回已派生两组不含税价格的商业条款数据。
    /// 不含税价由本方法唯一派生，调用方不得自行换算后覆盖。
    pub fn from_gross_prices(params: FromGrossPricesParams) -> Self {
        Self {
            supplier_offering_id: params.supplier_offering_id,
            revision_no: params.revision_no,
            dropship_supply_price_gross: params.dropship_supply_price_gross,
            dropship_supply_price_net: net_price(params.dropship_supply_price_gross, params.input_tax_rate),
            bulk_supply_price_gross: params.bulk_supply_price_gross,
            bulk_supply_price_net: params
                .bulk_supply_price_gross
                .map(|price| net_price(price, params.input_tax_rate)),
            input_tax_rate: params.input_tax_rate,
            bulk_minimum_order_quantity: params.bulk_minimum_order_quantity,
            product_capabilities: params.product_capabilities,
            valid_from: params.valid_from,
            valid_to: params.valid_to,
            prefill_source_refs: params.prefill_source_refs,
        }
    }
}

/// 不可变供给商业条款修订。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct SupplierOfferingRevision {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub revision: RevisionBase,
    /// 所属供给。
    pub supplier_offering_id: SupplierOfferingId,
    /// 由服务器从来源目录冻结的采购约束，不接受人工条款写入。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_purchase_terms: Option<SourcePurchaseTerms>,
    /// 一件代发含税价。
    pub dropship_supply_price_gross: UnitPrice,
    /// 一件代发不含税价。
    pub dropship_supply_price_net: UnitPrice,
    /// 集采含税价；未支持集采时为空。
    pub bulk_supply_price_gross: Option<UnitPrice>,
    /// 集采不含税价；与含税价及起订量同时缺失。
    pub bulk_supply_price_net: Option<UnitPrice>,
    /// 进项税率。
    pub input_tax_rate: Rate,
    /// 集采起订量；未支持集采时为空。
    pub bulk_minimum_order_quantity: Option<Quantity>,
    /// 商品级能力。
    pub product_capabilities: Vec<String>,
    /// 生效日期。
    pub valid_from: BusinessDate,
    /// 失效日期。
    pub valid_to: Option<BusinessDate>,
    /// 预填依据。
    pub prefill_source_refs: PrefillSourceRefs,
}

impl SupplierOfferingRevision {
    /// 登记公司 SKU 对应的供应商供给身份并规范供应商编码，新关系为启用。供应商 SKU 为空或过长、非 API 来
    /// 源携带连接，或缺显式维护人和主属组织时拒绝；创建人只作审计。
    pub fn new(id: SupplierOfferingRevisionId, data: SupplierOfferingRevisionData) -> Result<Self> {
        ensure_revision_no(data.revision_no)?;
        ensure_price_pairs(&data)?;
        ensure_supply_conditions(&data)?;
        let product_capabilities =
            normalize_list(data.product_capabilities, CAPABILITY_MAX_LEN, MAX_CAPABILITIES, "商品能力")?;
        let prefill_source_refs = normalize_prefill_refs(data.prefill_source_refs)?;
        ensure_validity_window(data.valid_from, data.valid_to)?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            revision: RevisionBase::new(data.revision_no),
            supplier_offering_id: data.supplier_offering_id,
            source_purchase_terms: None,
            dropship_supply_price_gross: data.dropship_supply_price_gross,
            dropship_supply_price_net: data.dropship_supply_price_net,
            bulk_supply_price_gross: data.bulk_supply_price_gross,
            bulk_supply_price_net: data.bulk_supply_price_net,
            input_tax_rate: data.input_tax_rate,
            bulk_minimum_order_quantity: data.bulk_minimum_order_quantity,
            product_capabilities,
            valid_from: data.valid_from,
            valid_to: data.valid_to,
            prefill_source_refs,
        })
    }

    /// 保护供应商 API 带入的含税采购价格与集采条件。
    /// 含税采购价格及集采条件不变时成功，允许维护内部补充的税率和有效期。
    /// 代发价、集采价或起订量变化时拒绝。
    pub fn ensure_api_prices_unchanged(&self, prior: &Self) -> Result<()> {
        if self
            .source_purchase_terms
            .as_ref()
            .and_then(|terms| terms.quote_context.as_ref())
            .and_then(|context| context.tax_rate)
            .is_some_and(|rate| rate != self.input_tax_rate)
        {
            return Err(Error::from(
                crate::error::messages::supplier_offering::SUPPLIER_PROCUREMENT_DISALLOWED,
            ));
        }
        if self.dropship_supply_price_gross != prior.dropship_supply_price_gross
            || self.bulk_supply_price_gross != prior.bulk_supply_price_gross
            || self.bulk_minimum_order_quantity != prior.bulk_minimum_order_quantity
            || self.source_purchase_terms != prior.source_purchase_terms
        {
            return Err(Error::from(
                crate::error::messages::supplier_offering::SUPPLIER_PURCHASE_PRICE_DISALLOWED,
            ));
        }
        Ok(())
    }

    /// 比较上一版商业条款并分类销售安全影响。
    /// 关键供给条件优先于成本变化；同一修订同时改变关键条件和成本时返回
    /// [`OfferingRevisionImpact::CriticalSupplyChanged`]。
    /// 返回无影响、成本变化或关键供给变化。
    pub fn impact_from(&self, prior: &Self) -> OfferingRevisionImpact {
        let critical_changed = prior.bulk_minimum_order_quantity != self.bulk_minimum_order_quantity
            || prior.source_purchase_terms.as_ref().map(SourcePurchaseTerms::version_content)
                != self.source_purchase_terms.as_ref().map(SourcePurchaseTerms::version_content)
            || prior.product_capabilities != self.product_capabilities
            || prior.valid_from != self.valid_from
            || prior.valid_to != self.valid_to;
        if critical_changed {
            return OfferingRevisionImpact::CriticalSupplyChanged;
        }

        let cost_changed = prior.dropship_supply_price_gross != self.dropship_supply_price_gross
            || prior.dropship_supply_price_net != self.dropship_supply_price_net
            || prior.bulk_supply_price_gross != self.bulk_supply_price_gross
            || prior.bulk_supply_price_net != self.bulk_supply_price_net
            || prior.input_tax_rate != self.input_tax_rate;
        if cost_changed { OfferingRevisionImpact::CostChanged } else { OfferingRevisionImpact::None }
    }
}

// 按合同规则由含税价派生不含税价。
//
// # Panics
// 合法含税价与税率必须得到合法不含税价；构造失败说明金额标度不变量已破坏。
fn net_price(gross: UnitPrice, rate: Rate) -> UnitPrice {
    UnitPrice::try_from(gross.to_decimal() - round_to_cent(gross.to_decimal() * rate.to_decimal()))
        .expect("合法含税价与税率必须生成合法不含税价")
}

fn ensure_source_connection(source_type: OfferingSourceType, has_connection: bool) -> Result<()> {
    if source_type != OfferingSourceType::Api && has_connection {
        return Err(Error::from(
            crate::error::messages::supplier_offering::ENSURE_SOURCE_CONNECTION_REQUIRES_ELIGIBLE_STATE,
        ));
    }
    if source_type == OfferingSourceType::Api && !has_connection {
        return Err(Error::from(crate::error::messages::supplier_offering::SUPPLIER_CONNECTION_REQUIRED));
    }
    Ok(())
}

fn ensure_revision_no(revision_no: u32) -> Result<()> {
    if revision_no == 0 {
        return Err(Error::from(crate::error::messages::supplier_offering::START_REQUIRED));
    }
    Ok(())
}

fn ensure_price_pairs(data: &SupplierOfferingRevisionData) -> Result<()> {
    ensure_price_pair(
        data.dropship_supply_price_gross,
        data.dropship_supply_price_net,
        data.input_tax_rate,
        "一件代发",
    )?;
    match (data.bulk_supply_price_gross, data.bulk_supply_price_net, data.bulk_minimum_order_quantity) {
        (Some(gross), Some(net), Some(_)) => ensure_price_pair(gross, net, data.input_tax_rate, "集采"),
        (None, None, None) => Ok(()),
        _ => Err(Error::from(crate::error::messages::supplier_offering::ENSURE_PRICE_PAIRS_INVALID)),
    }
}

fn ensure_price_pair(gross: UnitPrice, net: UnitPrice, rate: Rate, label: &str) -> Result<()> {
    if gross.to_decimal().is_sign_negative() || net.to_decimal().is_sign_negative() {
        return Err(Error::from(crate::error::formatting::supplier_offering!(
            gross_to_decimal_is_sign_negative_invalid,
            label = label
        )));
    }
    let expected_net = gross.to_decimal() - round_to_cent(gross.to_decimal() * rate.to_decimal());
    if expected_net != net.to_decimal() {
        return Err(Error::from(crate::error::formatting::supplier_offering!(
            expected_net_net_to_decimal_invalid,
            label = label
        )));
    }
    Ok(())
}

fn ensure_supply_conditions(data: &SupplierOfferingRevisionData) -> Result<()> {
    if data
        .bulk_minimum_order_quantity
        .is_some_and(|minimum| minimum.to_decimal() <= rust_decimal::Decimal::ZERO)
    {
        return Err(Error::from(
            crate::error::messages::supplier_offering::DATA_BULK_MINIMUM_ORDER_QUANTITY_IS_SOME_AND_INVALID,
        ));
    }
    Ok(())
}

fn ensure_validity_window(valid_from: BusinessDate, valid_to: Option<BusinessDate>) -> Result<()> {
    if valid_to.is_some_and(|value| value <= valid_from) {
        return Err(Error::from(crate::error::messages::supplier_offering::END_START_REQUIRED));
    }
    Ok(())
}

fn normalize_list(
    values: Vec<String>,
    item_max_len: usize,
    max_count: usize,
    label: &str,
) -> Result<Vec<String>> {
    if values.len() > max_count {
        return Err(Error::from(crate::error::formatting::supplier_offering!(
            values_len_max_count_invalid,
            label = label,
            max_count = max_count
        )));
    }

    let mut normalized = Vec::with_capacity(values.len());
    for value in values {
        if let Some(value) = normalize_optional_text(Some(value), label, item_max_len)?
            && !normalized.contains(&value)
        {
            normalized.push(value);
        }
    }
    Ok(normalized)
}

fn normalize_prefill_refs(refs: PrefillSourceRefs) -> Result<PrefillSourceRefs> {
    let timezone = normalize_optional_text(refs.valid_from_timezone, "预填时区", TIMEZONE_MAX_LEN)?;
    let calendar_version =
        normalize_optional_text(refs.valid_from_calendar_version, "预填日历版本", CALENDAR_VERSION_MAX_LEN)?;
    if (timezone.is_some() || calendar_version.is_some()) && refs.valid_from_date.is_none() {
        return Err(Error::from(crate::error::messages::supplier_offering::REVISION_DATE_REQUIRED));
    }
    Ok(PrefillSourceRefs {
        input_tax_rate: refs.input_tax_rate,
        valid_from_date: refs.valid_from_date,
        valid_from_timezone: timezone,
        valid_from_calendar_version: calendar_version,
    })
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::BusinessDate;
    use erp_core::ids::{
        SkuId, SupplierAccountId, SupplierApiConnectionId, SupplierOfferingId, SupplierOfferingRevisionId,
    };
    use erp_core::money::{Quantity, Rate, UnitPrice};

    use super::{
        FromGrossPricesParams, PrefillSourceRefs, SupplierOffering, SupplierOfferingData,
        SupplierOfferingRevision, SupplierOfferingRevisionData, net_price,
    };
    use crate::entity::supplier_offering::{OfferingRevisionImpact, OfferingSourceType};

    fn offering_data() -> SupplierOfferingData {
        SupplierOfferingData {
            sku_id: SkuId::new("sku-1"),
            supplier_id: SupplierAccountId::new("supplier-1"),
            supplier_product_code: Some(" SPU-1 ".to_string()),
            supplier_sku_code: " SKU-1 ".to_string(),
            source_type: OfferingSourceType::Manual,
            source_connection_id: None,
            maintainer_user_id: "user-1".to_string(),
            business_org_unit_id: "org-1".to_string(),
        }
    }

    fn revision_data() -> SupplierOfferingRevisionData {
        SupplierOfferingRevisionData {
            supplier_offering_id: SupplierOfferingId::new("offering-1"),
            revision_no: 1,
            dropship_supply_price_gross: UnitPrice::from_str("11.30").unwrap(),
            dropship_supply_price_net: UnitPrice::from_str("9.83").unwrap(),
            bulk_supply_price_gross: Some(UnitPrice::from_str("9.04").unwrap()),
            bulk_supply_price_net: Some(UnitPrice::from_str("7.86").unwrap()),
            input_tax_rate: Rate::from_str("0.13").unwrap(),
            bulk_minimum_order_quantity: Some(Quantity::from_str("10").unwrap()),
            product_capabilities: vec![" REFUND ".to_string(), "REFUND".to_string()],
            valid_from: BusinessDate::from_str("2026-08-08").unwrap(),
            valid_to: None,
            prefill_source_refs: PrefillSourceRefs::default(),
        }
    }

    #[test]
    fn dropship_only_terms_keep_bulk_unknown_and_reject_partial_pairs() {
        let mut data = revision_data();
        data.bulk_supply_price_gross = None;
        data.bulk_supply_price_net = None;
        data.bulk_minimum_order_quantity = None;
        let revision =
            SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("r"), data.clone()).unwrap();
        assert_eq!(revision.dropship_supply_price_gross, "11.30".parse().unwrap());
        assert!(revision.bulk_supply_price_gross.is_none());

        let stored = serde_json::to_value(&revision).unwrap();
        let restored: SupplierOfferingRevision = serde_json::from_value(stored).unwrap();
        assert_eq!(restored, revision);

        data.bulk_minimum_order_quantity = Some("1".parse().unwrap());
        assert!(SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("bad"), data).is_err());
    }

    #[test]
    fn api_purchase_prices_and_bulk_terms_reject_manual_changes() {
        let revision =
            SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("r"), revision_data()).unwrap();
        let stored = serde_json::to_value(&revision).unwrap();
        assert_eq!(stored["bulk_supply_price_gross"], "9.04");
        let restored: SupplierOfferingRevision = serde_json::from_value(stored).unwrap();
        assert_eq!(restored.bulk_supply_price_gross, Some("9.04".parse().unwrap()));
        assert!(restored.ensure_api_prices_unchanged(&revision).is_ok());

        let mut data = revision_data();
        data.dropship_supply_price_gross = "22.60".parse().unwrap();
        data.dropship_supply_price_net = net_price(data.dropship_supply_price_gross, data.input_tax_rate);
        let edited = SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("edited"), data).unwrap();
        assert!(edited.ensure_api_prices_unchanged(&revision).is_err());

        let mut changed = restored;
        changed.bulk_minimum_order_quantity = Some("999".parse().unwrap());
        assert!(changed.ensure_api_prices_unchanged(&revision).is_err());

        changed.bulk_minimum_order_quantity = revision.bulk_minimum_order_quantity;
        changed.bulk_supply_price_gross = None;
        assert!(changed.ensure_api_prices_unchanged(&revision).is_err());
    }

    #[test]
    fn api_availability_is_source_owned_but_manual_sources_remain_editable() {
        let mut data = offering_data();
        let manual = SupplierOffering::new(SupplierOfferingId::new("m"), data.clone(), "actor").unwrap();
        assert!(manual.ensure_manual_availability_writable().is_ok());
        data.source_type = OfferingSourceType::Api;
        data.source_connection_id = Some("connection".to_string().into());
        let api = SupplierOffering::new(SupplierOfferingId::new("a"), data, "actor").unwrap();
        assert!(api.ensure_manual_availability_writable().is_err());
    }

    #[test]
    fn offering_owns_supplier_ordering_identity() {
        let offering =
            SupplierOffering::new(SupplierOfferingId::new("offering-1"), offering_data(), "admin-1").unwrap();
        assert_eq!(offering.supplier_sku_code, "SKU-1");
        assert_eq!(offering.supplier_product_code.as_deref(), Some("SPU-1"));
        assert_eq!(offering.maintainer_user_id, "user-1");
        assert_eq!(offering.business_org_unit_id, "org-1");
        assert!(offering.has_responsibility());
        assert_eq!(offering.stable.created_by, "admin-1");

        let invalid = SupplierOfferingData {
            source_type: OfferingSourceType::Api,
            source_connection_id: None,
            ..offering_data()
        };
        assert!(SupplierOffering::new(SupplierOfferingId::new("offering-2"), invalid, "admin").is_err());

        let valid_api = SupplierOfferingData {
            source_type: OfferingSourceType::Api,
            source_connection_id: Some(SupplierApiConnectionId::new("connection-1")),
            ..offering_data()
        };
        let offering =
            SupplierOffering::new(SupplierOfferingId::new("offering-3"), valid_api, "admin").unwrap();
        assert!(offering.belongs_to_ordering_source(
            &SupplierAccountId::new("supplier-1"),
            &SupplierApiConnectionId::new("connection-1")
        ));
        assert!(!offering.belongs_to_ordering_source(
            &SupplierAccountId::new("supplier-2"),
            &SupplierApiConnectionId::new("connection-1")
        ));
        assert_eq!(offering.next_revision_no(1, 1).unwrap(), 2);
        assert!(offering.next_revision_no(2, 1).is_err());
        assert_eq!(offering.next_persisted_version().unwrap(), offering.base.version + 1);
    }

    #[test]
    fn stopped_versions_require_matching_offering_and_distinguish_both_sources() {
        use crate::entity::supplier_offering::{
            AvailabilityStatus, OfferingStatus, SupplierOfferingAvailability,
        };
        let mut offering =
            SupplierOffering::new(SupplierOfferingId::new("offering-1"), offering_data(), "admin").unwrap();
        offering.base.version = 2;
        assert!(offering.stopped_versions(None).is_empty());
        let mut availability: SupplierOfferingAvailability = serde_json::from_value(serde_json::json!({
            "id": "availability", "created_at": 1, "updated_at": 1, "deleted_at": 0, "version": 4,
            "supplier_offering_id":"offering-1", "availability_status":"STOPPED", "received_at":1, "updated_by":"admin"
        })).unwrap();
        assert_eq!(offering.stopped_versions(Some(&availability)), ["availability:4"]);
        offering.stable.status = OfferingStatus::Stopped;
        assert_eq!(offering.stopped_versions(Some(&availability)), ["offering:2", "availability:4"]);
        availability.supplier_offering_id = SupplierOfferingId::new("unrelated");
        assert_eq!(offering.stopped_versions(Some(&availability)), ["offering:2"]);
        availability.supplier_offering_id = SupplierOfferingId::new("offering-1");
        availability.availability_status = AvailabilityStatus::Unavailable;
        assert_eq!(offering.stopped_versions(Some(&availability)), ["offering:2"]);
    }
    #[test]
    fn new_rejects_missing_maintainer_and_org() {
        let missing_owner = SupplierOfferingData { maintainer_user_id: "  ".to_string(), ..offering_data() };
        assert!(
            SupplierOffering::new(SupplierOfferingId::new("offering-1"), missing_owner, "admin-1").is_err()
        );
        let missing_org = SupplierOfferingData { business_org_unit_id: String::new(), ..offering_data() };
        assert!(
            SupplierOffering::new(SupplierOfferingId::new("offering-1"), missing_org, "admin-1").is_err()
        );
    }

    #[test]
    fn handover_repairs_empty_responsibility_without_created_by() {
        let mut offering: SupplierOffering = serde_json::from_value(serde_json::json!({
            "id": "offering-legacy",
            "created_at": 1,
            "updated_at": 1,
            "deleted_at": 0,
            "version": 1,
            "status": "ACTIVE",
            "current_revision_id": null,
            "created_by": "admin-1",
            "updated_by": "admin-1",
            "sku_id": "sku-1",
            "supplier_id": "supplier-1",
            "supplier_sku_code": "SKU-1",
            "source_type": "MANUAL",
            "maintainer_user_id": "",
            "business_org_unit_id": ""
        }))
        .unwrap();
        assert!(!offering.has_responsibility());
        assert_eq!(offering.stable.created_by, "admin-1");

        assert!(offering.handover("user-2".into(), None, "admin-2").is_err());
        assert!(offering.handover("user-2".into(), Some("org-2".into()), "admin-2").unwrap());
        assert_eq!(offering.maintainer_user_id, "user-2");
        assert_eq!(offering.business_org_unit_id, "org-2");
        assert_ne!(offering.stable.created_by, offering.maintainer_user_id);

        assert!(offering.handover("user-2".into(), Some("org-2".into()), "admin-3").is_err());
    }

    #[test]
    fn revision_contains_terms_but_not_availability() {
        let revision =
            SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("revision-1"), revision_data())
                .unwrap();
        assert_eq!(revision.revision.revision_no, 1);
        assert_eq!(revision.product_capabilities, vec!["REFUND"]);

        let zero_moq = SupplierOfferingRevisionData {
            bulk_minimum_order_quantity: Some(Quantity::from_str("0").unwrap()),
            ..revision_data()
        };
        assert!(
            SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("revision-2"), zero_moq).is_err()
        );
    }

    #[test]
    fn gross_price_factory_and_revision_impact_are_domain_rules() {
        let data = SupplierOfferingRevisionData::from_gross_prices(FromGrossPricesParams {
            supplier_offering_id: SupplierOfferingId::new("offering-1"),
            revision_no: 1,
            dropship_supply_price_gross: UnitPrice::from_str("11.30").unwrap(),
            bulk_supply_price_gross: Some(UnitPrice::from_str("9.04").unwrap()),
            input_tax_rate: Rate::from_str("0.13").unwrap(),
            bulk_minimum_order_quantity: Some(Quantity::from_str("10").unwrap()),
            product_capabilities: vec!["REFUND".to_string()],
            valid_from: BusinessDate::from_str("2026-08-08").unwrap(),
            valid_to: None,
            prefill_source_refs: PrefillSourceRefs::default(),
        });
        assert_eq!(data.dropship_supply_price_net.to_string(), "9.83");
        let prior =
            SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("revision-1"), data.clone())
                .unwrap();

        let cost = SupplierOfferingRevision::new(
            SupplierOfferingRevisionId::new("revision-2"),
            SupplierOfferingRevisionData::from_gross_prices(FromGrossPricesParams {
                supplier_offering_id: SupplierOfferingId::new("offering-1"),
                revision_no: 2,
                dropship_supply_price_gross: UnitPrice::from_str("12.00").unwrap(),
                bulk_supply_price_gross: data.bulk_supply_price_gross,
                input_tax_rate: data.input_tax_rate,
                bulk_minimum_order_quantity: data.bulk_minimum_order_quantity,
                product_capabilities: data.product_capabilities.clone(),
                valid_from: data.valid_from,
                valid_to: data.valid_to,
                prefill_source_refs: PrefillSourceRefs::default(),
            }),
        )
        .unwrap();
        assert_eq!(cost.impact_from(&prior), OfferingRevisionImpact::CostChanged);

        let mut critical_data = data;
        critical_data.revision_no = 2;
        critical_data.bulk_minimum_order_quantity = Some(Quantity::from_str("20").unwrap());
        let critical =
            SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("revision-3"), critical_data)
                .unwrap();
        assert_eq!(critical.impact_from(&prior), OfferingRevisionImpact::CriticalSupplyChanged);
    }

    #[test]
    fn revision_reads_documents_with_retired_terms() {
        let revision =
            SupplierOfferingRevision::new(SupplierOfferingRevisionId::new("revision-1"), revision_data())
                .unwrap();
        let mut document = serde_json::to_value(&revision).unwrap();
        let fields = document.as_object_mut().unwrap();
        fields.insert("supply_region".into(), serde_json::json!(["全国"]));
        fields.insert("dropship_express".into(), serde_json::json!("顺丰"));
        fields.insert("freight_amount".into(), serde_json::json!("1.00"));
        fields.insert("service_fee_amount".into(), serde_json::json!("0.50"));
        let restored: SupplierOfferingRevision = serde_json::from_value(document).unwrap();
        assert_eq!(restored, revision);
        let written = serde_json::to_value(&restored).unwrap();
        assert!(written.get("supply_region").is_none());
        assert!(written.get("freight_amount").is_none());
    }
}
