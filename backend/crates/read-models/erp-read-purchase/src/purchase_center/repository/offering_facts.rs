//! 供给与供应商实体到采购事实的逐字段映射。

use erp_procurement::entity::facts::{
    AvailabilityFact, AvailabilityStatus, CurrentRevisionFact, FactIdentity, OfferingFact,
    OfferingRevisionFact, SupplierCommercialFact, SupplierRoleFact, VersionedFactIdentity,
};
use erp_procurement::entity::purchase_order::OfferingDeliveryFact;
use erp_supplier::{SupplierAccount, SupplierCommercialProfileRevision};
use erp_supply::entity::supplier_offering::{
    AvailabilityStatus as SupplyAvailabilityStatus, ResolvedDelivery, SupplierOffering,
    SupplierOfferingAvailability, SupplierOfferingRevision,
};

/// 处理采购授权映射时，投影已筛选 ACTIVE 供给身份和当前条款指针。
///
/// # 参数
/// * `value` - 提供方已筛选启用状态的供给。
///
/// # 返回
/// 返回真实身份、归属、版本和当前条款指针，不推断采购选源。
///
/// # 错误
/// 无；状态及权限资格由调用方证明。
pub fn offering_fact(value: SupplierOffering) -> OfferingFact {
    OfferingFact {
        base: FactIdentity { id: value.base.id },
        version: value.base.version,
        stable: CurrentRevisionFact { current_revision_id: value.stable.current_revision_id },
        sku_id: value.sku_id,
        supplier_id: value.supplier_id,
    }
}
/// 处理采购授权映射的版本事实时，原条款有效期与价格直接映射，由采购规则在原位置判断。
///
/// # 参数
/// * `value` - 精确供给当前指针关联的条款修订。
///
/// # 返回
/// 返回原始所属供给、版本、有效期和采购价格事实。
///
/// # 错误
/// 无；当前指针及归属由调用方或领域规则核对。
pub fn offering_revision_fact(value: SupplierOfferingRevision) -> OfferingRevisionFact {
    OfferingRevisionFact {
        base: FactIdentity { id: value.base.id },
        version: value.base.version,
        supplier_offering_id: value.supplier_offering_id,
        valid_from: value.valid_from,
        valid_to: value.valid_to,
        bulk_supply_price_gross: value.bulk_supply_price_gross,
        dropship_supply_price_gross: value.dropship_supply_price_gross,
        input_tax_rate: value.input_tax_rate,
        bulk_minimum_order_quantity: value.bulk_minimum_order_quantity,
    }
}
// 处理采购授权映射时，由供给生效配送政策形成采购消费的配送事实。
//
// 调用参数：
// * `resolved` - 供给领域解析出的生效政策
//
// 返回模板名称、版本与政策。
pub(crate) fn offering_delivery_fact(resolved: ResolvedDelivery) -> OfferingDeliveryFact {
    OfferingDeliveryFact {
        template_name: resolved.template_name,
        template_revision_no: resolved.template_revision_no,
        policy: resolved.policy,
    }
}

/// 处理采购授权映射时，可供状态显式映射；所有不可供状态保持采购原拒绝分支。
///
/// # 参数
/// * `value` - 精确供给的当前独立可供事实。
///
/// # 返回
/// 返回原数量及版本，未提供数量保持空值。
///
/// # 错误
/// 无；采购是否可用由采购领域判断。
pub fn availability_fact(value: SupplierOfferingAvailability) -> AvailabilityFact {
    AvailabilityFact {
        base: VersionedFactIdentity { id: value.base.id, version: value.base.version },
        supplier_offering_id: value.supplier_offering_id,
        availability_status: match value.availability_status {
            SupplyAvailabilityStatus::Available => AvailabilityStatus::Available,
            SupplyAvailabilityStatus::Unavailable
            | SupplyAvailabilityStatus::Stopped
            | SupplyAvailabilityStatus::Stale => AvailabilityStatus::Unavailable,
        },
        available_quantity: value.available_quantity,
        source_revision_token: value.source_revision_token,
    }
}
// 处理采购授权映射时，供应商角色只保留当前商务资料指针。
//
// 调用参数：
// * `value` - 供应商账号。
//
// 返回当前商务资料修订指针。
pub(crate) fn supplier_role_fact(value: SupplierAccount) -> SupplierRoleFact {
    SupplierRoleFact { current_commercial_profile_revision_id: value.current_commercial_profile_revision_id }
}
// 处理采购授权映射时，由供应商提供方解释历史付款资料，采购仍负责原 NET-30 回退。
//
// 调用参数：
// * `value` - 供应商商务资料修订。
//
// 返回有效付款条件代码和业务类别。
pub(crate) fn supplier_commercial_fact(value: SupplierCommercialProfileRevision) -> SupplierCommercialFact {
    SupplierCommercialFact {
        payment_term_code: value.effective_payment_term_code(),
        business_category: value.effective_business_category(),
    }
}
