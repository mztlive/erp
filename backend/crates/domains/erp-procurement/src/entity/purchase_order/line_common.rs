//! 采购行公共字段与校验（数据模型 §6.6 行字典）。
//!
//! 提交行（`purchase_order_submission_line`）、版本行（`purchase_order_revision_line`）
//! 与变更提交行的商品/数量/单位/成本/进项税/预计交期字段组完全相同，本模块提供
//! 唯一校验实现，三个行实体复用，避免同义分叉。
//!
//! 逐行金额守恒按 §4.2 铁律 1：`gross = net + tax` 精确成立，只能经
//! [`erp_core::money::line_amounts`] 或 [`erp_core::money::round_to_cent`] 舍入。

use erp_core::ids::{ProcurementConfirmationLineId, SkuId};
use erp_core::money::{Amount, Quantity, Rate, UnitPrice, line_amounts, round_to_cent};
use erp_core::validation::normalize_optional_text;
use erp_core::{Error, Result};

use crate::entity::purchase_order::PurchaseExpenseDetail;
use crate::entity::purchase_order::types::PurchaseLineType;

/// 商品名称快照最大长度。
const PRODUCT_NAME_MAX_LEN: usize = 256;
/// 规格快照最大长度。
const SPECIFICATION_MAX_LEN: usize = 512;
/// 单位代码最大长度。
const BASE_UNIT_MAX_LEN: usize = 64;

/// 一行采购明细的共享字段组（提交行/版本行/变更提交行共用，§6.6 行字典）。
pub(super) struct PurchaseLineFields {
    /// 行类型。
    pub line_type: PurchaseLineType,
    /// 商品/服务行对应的采购二次确认分行；物流费用行为空。
    pub procurement_confirmation_line_id: Option<ProcurementConfirmationLineId>,
    /// 商品行引用的 SKU；物流费用行为空。
    pub sku_id: Option<SkuId>,
    /// 商品名称快照；物流费用行为空。
    pub product_name_snapshot: Option<String>,
    /// 可选规格快照；来源销售行无规格时及物流费用行为空。
    pub specification_snapshot: Option<String>,
    /// 基础单位数量；物流费用行为空。
    pub quantity: Option<Quantity>,
    /// 单位代码；物流费用行为空。
    pub base_unit_code: Option<String>,
    /// 含税采购单价；物流费用行为空。
    pub unit_cost_gross: Option<UnitPrice>,
    /// 含税行金额。
    pub gross_amount: Amount,
    /// 不含税行金额。
    pub net_amount: Amount,
    /// 税额。
    pub tax_amount: Amount,
    /// 进项税率。
    pub input_tax_rate: Option<Rate>,
}

impl PurchaseLineFields {
    // 先规范化快照，再按行类型校验字段归属与金额守恒。
    //
    // 校验成功时保留规范化后的快照。行号为零、快照超长、字段归属错误或金额不守恒时返回领域错误。
    //
    // - `line_no`：从 1 开始的行号。
    // - `allow_zero_quantity`：仅变更提交行和版本行允许零数量表示已移除。
    pub(super) fn normalize_and_validate(&mut self, line_no: u32, allow_zero_quantity: bool) -> Result<()> {
        if line_no == 0 {
            return Err(Error::from(crate::error::messages::purchase_order::LINE_NO_START_REQUIRED));
        }

        self.product_name_snapshot =
            normalize_optional_text(self.product_name_snapshot.take(), "商品名称", PRODUCT_NAME_MAX_LEN)?;
        self.specification_snapshot =
            normalize_optional_text(self.specification_snapshot.take(), "商品规格", SPECIFICATION_MAX_LEN)?;
        self.base_unit_code = normalize_optional_text(self.base_unit_code.take(), "单位", BASE_UNIT_MAX_LEN)?;

        match self.line_type {
            PurchaseLineType::ItemService => validate_item_service_line(self, allow_zero_quantity),
            PurchaseLineType::LogisticsFee => validate_logistics_fee_line(self),
        }
    }
}

// 按行类型校验并规范化费用行内容。
//
// 费用行返回规范化内容（历史费用行可为空），商品行返回 `None`。商品行携带费用内容或费用内容非法时返回错误。
pub(super) fn normalize_expense(
    line_type: PurchaseLineType,
    expense: Option<PurchaseExpenseDetail>,
) -> Result<Option<PurchaseExpenseDetail>> {
    match (line_type, expense) {
        (PurchaseLineType::ItemService, Some(_)) => {
            Err(Error::from(crate::error::messages::purchase_order::PRODUCT_SERVICE_FEE_DISALLOWED))
        },
        (_, Some(detail)) => Ok(Some(detail.normalized()?)),
        (_, None) => Ok(None),
    }
}

// 校验商品/服务成本行。
//
// 必填字段缺失、数量为负或（不允许零时）为零、含税单价或进项税率为负，或金额三元组不守恒时返回错误。
fn validate_item_service_line(fields: &PurchaseLineFields, allow_zero_quantity: bool) -> Result<()> {
    if fields.procurement_confirmation_line_id.is_none() {
        return Err(Error::from(crate::error::messages::purchase_order::PRODUCT_SERVICE_LINE_REQUIRED));
    }
    if fields.sku_id.is_none() {
        return Err(Error::from(crate::error::messages::purchase_order::SKU_PRODUCT_REQUIRED));
    }
    if fields.product_name_snapshot.is_none() {
        return Err(Error::from(crate::error::messages::purchase_order::PRODUCT_SERVICE_LINE_INVALID));
    }
    if fields.base_unit_code.is_none() {
        return Err(Error::from(
            crate::error::messages::purchase_order::VALIDATE_ITEM_SERVICE_LINE_PRODUCT_SERVICE_INVALID,
        ));
    }

    let quantity = fields
        .quantity
        .ok_or(crate::error::messages::purchase_order::VALIDATE_ITEM_SERVICE_LINE_PRODUCT_SERVICE_REQUIRED)?;
    if quantity.to_decimal() < rust_decimal::Decimal::ZERO
        || (!allow_zero_quantity && quantity.to_decimal().is_zero())
    {
        return Err(Error::from(
            crate::error::messages::purchase_order::PRODUCT_SERVICE_QUANTITY_MUST_BE_POSITIVE,
        ));
    }
    let unit_cost = fields
        .unit_cost_gross
        .ok_or(crate::error::messages::purchase_order::PRODUCT_SERVICE_UNIT_PRICE_REQUIRED)?;
    if unit_cost.to_decimal() < rust_decimal::Decimal::ZERO {
        return Err(Error::from(
            crate::error::messages::purchase_order::PRODUCT_SERVICE_UNIT_PRICE_DISALLOWED,
        ));
    }
    let tax_rate = fields
        .input_tax_rate
        .ok_or(crate::error::messages::purchase_order::PRODUCT_SERVICE_TAX_RATE_REQUIRED)?;
    if tax_rate.to_decimal() < rust_decimal::Decimal::ZERO {
        return Err(Error::from(crate::error::messages::purchase_order::TAX_RATE_DISALLOWED));
    }
    if tax_rate.to_decimal() > rust_decimal::Decimal::ONE {
        return Err(Error::validation("input_tax_rate", "进项税率不能大于 1"));
    }

    let expected = line_amounts(unit_cost, quantity, tax_rate);
    if (fields.gross_amount, fields.net_amount, fields.tax_amount) != expected {
        return Err(Error::from(crate::error::messages::purchase_order::LINE_AMOUNT_MISMATCH));
    }
    Ok(())
}

// 校验物流费用行。携带商品行字段、缺少进项税率、税率或金额为负，或金额三元组不守恒时返回错误。
fn validate_logistics_fee_line(fields: &PurchaseLineFields) -> Result<()> {
    if fields.procurement_confirmation_line_id.is_some() {
        return Err(Error::from(crate::error::messages::purchase_order::FEE_LINE_DISALLOWED));
    }
    if fields.sku_id.is_some() {
        return Err(Error::from(crate::error::messages::purchase_order::SKU_FEE_DISALLOWED));
    }
    if fields.product_name_snapshot.is_some() {
        return Err(Error::from(crate::error::messages::purchase_order::FEE_LINE_INVALID));
    }
    if fields.quantity.is_some() {
        return Err(Error::from(crate::error::messages::purchase_order::FEE_QUANTITY_REQUIRED));
    }
    if fields.base_unit_code.is_some() {
        return Err(Error::from(crate::error::messages::purchase_order::FEE_UNIT_REQUIRED));
    }
    if fields.unit_cost_gross.is_some() {
        return Err(Error::from(crate::error::messages::purchase_order::FEE_UNIT_PRICE_DISALLOWED));
    }

    let tax_rate =
        fields.input_tax_rate.ok_or(crate::error::messages::purchase_order::FEE_TAX_RATE_REQUIRED)?;
    if tax_rate.to_decimal() < rust_decimal::Decimal::ZERO {
        return Err(Error::from(crate::error::messages::purchase_order::TAX_RATE_DISALLOWED));
    }
    if tax_rate.to_decimal() > rust_decimal::Decimal::ONE {
        return Err(Error::validation("input_tax_rate", "进项税率不能大于 1"));
    }
    if fields.gross_amount.to_decimal() < rust_decimal::Decimal::ZERO
        || fields.net_amount.to_decimal() < rust_decimal::Decimal::ZERO
        || fields.tax_amount.to_decimal() < rust_decimal::Decimal::ZERO
    {
        return Err(Error::from(crate::error::messages::purchase_order::FEE_AMOUNT_DISALLOWED));
    }

    let expected_tax = round_to_cent(fields.gross_amount.to_decimal() * tax_rate.to_decimal());
    let expected_net = fields.gross_amount.to_decimal() - expected_tax;
    if expected_tax != fields.tax_amount.to_decimal() || expected_net != fields.net_amount.to_decimal() {
        return Err(Error::from(crate::error::messages::purchase_order::FEE_AMOUNT_INVALID));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::{ProcurementConfirmationLineId, SkuId};

    use super::*;

    fn dec<T: FromStr>(s: &str) -> T
    where
        T::Err: std::fmt::Debug,
    {
        T::from_str(s).unwrap()
    }

    #[test]
    fn validates_tax_rate_upper_and_lower_bounds() {
        let mut item = PurchaseLineFields {
            line_type: PurchaseLineType::ItemService,
            procurement_confirmation_line_id: Some(ProcurementConfirmationLineId::new("pcl-1")),
            sku_id: Some(SkuId::new("sku-1")),
            product_name_snapshot: Some("商品".to_string()),
            specification_snapshot: None,
            quantity: Some(dec("1")),
            base_unit_code: Some("件".to_string()),
            unit_cost_gross: Some(dec("10.0000")),
            gross_amount: dec("10.00"),
            net_amount: dec("8.85"),
            tax_amount: dec("1.15"),
            input_tax_rate: Some(dec("1.010000")),
        };
        assert!(item.normalize_and_validate(1, false).is_err());

        item.input_tax_rate = Some(dec("-0.010000"));
        assert!(item.normalize_and_validate(1, false).is_err());

        let mut fee = PurchaseLineFields {
            line_type: PurchaseLineType::LogisticsFee,
            procurement_confirmation_line_id: None,
            sku_id: None,
            product_name_snapshot: None,
            specification_snapshot: None,
            quantity: None,
            base_unit_code: None,
            unit_cost_gross: None,
            gross_amount: dec("10.00"),
            net_amount: dec("8.70"),
            tax_amount: dec("1.30"),
            input_tax_rate: Some(dec("1.500000")),
        };
        assert!(fee.normalize_and_validate(1, false).is_err());
    }
}
