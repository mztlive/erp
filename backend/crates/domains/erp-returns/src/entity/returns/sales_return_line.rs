//! `sales_return_line` 销售退货明细（数据模型 §6.11）。

use std::str::FromStr;

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::ids::{SalesOrderLineId, SalesReturnCaseId, SalesReturnLineId, WarehouseId};
use erp_core::money::{Amount, Quantity, UnitPrice};
use erp_core::{Error, Result};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

fn zero_quantity() -> Quantity {
    Quantity::from_str("0").expect("字面量 0 必然合法")
}

/// 退回验收结果（数据模型 §6.11：退回验收；未验收时为空）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityResult {
    /// 验收合格。
    Qualified,
    /// 验收不合格。
    Unqualified,
}

impl QualityResult {
    /// 返回采购收货质检结果的中文名称，供业务界面展示，不作为持久化代码。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Qualified => "合格",
            Self::Unqualified => "不合格",
        }
    }

    /// 返回采购收货质检结果的稳定代码，供持久化与查询匹配使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Qualified => "qualified",
            Self::Unqualified => "unqualified",
        }
    }
}

/// 销售退货/异常明细创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalesReturnLineData {
    /// 退货/拒收处理单。
    pub sales_return_case_id: SalesReturnCaseId,
    /// 原销售明细。
    pub sales_order_line_id: SalesOrderLineId,
    /// 来源履约事实类型（`DELIVERY` / `ELECTRONIC_DELIVERY` / `SERVICE_FULFILLMENT`；可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_fulfillment_fact_type: Option<String>,
    /// 来源履约事实行主键（发货行 / 电子交付 / 服务履约 ID；可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_fulfillment_line_id: Option<String>,
    /// 来源发货单主键（物理发货事实时记录；可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_delivery_id: Option<String>,
    /// 申请异常/退回/补发数量。
    pub requested_quantity: Quantity,
    /// 实际退回数量（仓储验收后填写）。
    pub received_quantity: Option<Quantity>,
    /// 退回验收结果。
    pub quality_result: Option<QualityResult>,
    /// 可重新入库数量。
    pub restockable_quantity: Option<Quantity>,
    /// 退入仓库（退公司仓验收后填写）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warehouse_id: Option<WarehouseId>,
    /// 累计已补发/重做数量。
    #[serde(default = "zero_quantity")]
    pub reshipped_quantity: Quantity,
}

/// 销售退货明细更新数据（验收信息随处理进度补充）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SalesReturnLineUpdate {
    /// 实际退回数量；`None` 表示不修改。
    pub received_quantity: Option<Quantity>,
    /// 退回验收结果；`None` 表示不修改。
    pub quality_result: Option<QualityResult>,
    /// 可重新入库数量；`None` 表示不修改。
    pub restockable_quantity: Option<Quantity>,
}

/// 销售退货/履约异常明细实体（行项，数据模型 §6.11）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct SalesReturnLine {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 退货/拒收处理单。
    pub sales_return_case_id: SalesReturnCaseId,
    /// 原销售明细。
    pub sales_order_line_id: SalesOrderLineId,
    /// 来源履约事实类型（`DELIVERY` / `ELECTRONIC_DELIVERY` / `SERVICE_FULFILLMENT`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_fulfillment_fact_type: Option<String>,
    /// 来源履约事实行主键。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_fulfillment_line_id: Option<String>,
    /// 来源发货单主键。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_delivery_id: Option<String>,
    /// 申请异常/退回/补发数量。
    pub requested_quantity: Quantity,
    /// 实际退回数量。
    pub received_quantity: Option<Quantity>,
    /// 退回验收结果。
    pub quality_result: Option<QualityResult>,
    /// 可重新入库数量。
    pub restockable_quantity: Option<Quantity>,
    /// 退回不合格数量（累计进入隔离区数量；历史文档缺失时由 `received - restockable` 推导）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unqualified_quantity: Option<Quantity>,
    /// 累计仓储验收批次数（用于多包裹分批入仓验收）。
    #[serde(default)]
    pub inspection_count: u32,
    /// 退入仓库。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warehouse_id: Option<WarehouseId>,
    /// 累计已补发/重做数量。
    #[serde(default = "zero_quantity")]
    pub reshipped_quantity: Quantity,
    /// 提交冻结的参考销售含税单价（补发模式或历史文档为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_unit_price_gross: Option<UnitPrice>,
    /// 本行拟红字冲减/退款含税金额（提交冻结，补发模式为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_credit_amount: Option<Amount>,
}

impl SalesReturnLine {
    /// 创建销售退货/异常明细。
    pub fn new(id: SalesReturnLineId, data: SalesReturnLineData) -> Result<Self> {
        if data.requested_quantity.to_decimal().is_sign_negative()
            || data.requested_quantity.to_decimal().is_zero()
        {
            return Err(Error::from(crate::error::messages::returns::QUANTITY_MUST_BE_POSITIVE));
        }
        if data.reshipped_quantity.to_decimal().is_sign_negative()
            || data.reshipped_quantity > data.requested_quantity
        {
            return Err(Error::from(crate::error::messages::returns::RETURNS_QUANTITY_DISALLOWED));
        }
        if data.source_fulfillment_fact_type.is_some() != data.source_fulfillment_line_id.is_some() {
            return Err(Error::from(crate::error::messages::returns::SOURCE_FULFILLMENT_REQUIRED));
        }
        validate_receiving(
            data.received_quantity,
            data.quality_result,
            data.restockable_quantity,
            data.requested_quantity,
        )?;

        let unqualified_quantity = match (data.received_quantity, data.restockable_quantity) {
            (Some(received), Some(restockable)) => {
                let diff = (received.to_decimal() - restockable.to_decimal()).max(Decimal::ZERO);
                Some(Quantity::try_from(diff)?)
            },
            _ => None,
        };
        let inspection_count = u32::from(data.received_quantity.is_some());

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            sales_return_case_id: data.sales_return_case_id,
            sales_order_line_id: data.sales_order_line_id,
            source_fulfillment_fact_type: data.source_fulfillment_fact_type,
            source_fulfillment_line_id: data.source_fulfillment_line_id,
            source_delivery_id: data.source_delivery_id,
            requested_quantity: data.requested_quantity,
            received_quantity: data.received_quantity,
            quality_result: data.quality_result,
            restockable_quantity: data.restockable_quantity,
            unqualified_quantity,
            inspection_count,
            warehouse_id: data.warehouse_id,
            reshipped_quantity: data.reshipped_quantity,
            reference_unit_price_gross: None,
            line_credit_amount: None,
        })
    }

    /// 设置本行提交参考含税单价与拟红字金额。
    pub fn set_pricing(
        &mut self,
        reference_unit_price_gross: Option<UnitPrice>,
        line_credit_amount: Option<Amount>,
    ) {
        self.reference_unit_price_gross = reference_unit_price_gross;
        self.line_credit_amount = line_credit_amount;
    }

    /// 剩余可补发/重做数量。
    pub fn remaining_reship_quantity(&self) -> Quantity {
        let remaining =
            (self.requested_quantity.to_decimal() - self.reshipped_quantity.to_decimal()).max(Decimal::ZERO);
        Quantity::try_from(remaining).unwrap_or_else(|_| zero_quantity())
    }

    /// 累计退回不合格（隔离区）数量；历史文档未单独持久化时由 `received - restockable` 推导。
    pub fn unqualified_quantity(&self) -> Option<Quantity> {
        if let Some(qty) = self.unqualified_quantity {
            return Some(qty);
        }
        match (self.received_quantity, self.restockable_quantity) {
            (Some(received), Some(restockable)) => {
                let diff = (received.to_decimal() - restockable.to_decimal()).max(Decimal::ZERO);
                Some(Quantity::try_from(diff).unwrap_or_else(|_| zero_quantity()))
            },
            _ => None,
        }
    }

    /// 剩余待仓储退回验收数量。
    pub fn remaining_receive_quantity(&self) -> Quantity {
        let received = self.received_quantity.map(|q| q.to_decimal()).unwrap_or(Decimal::ZERO);
        let remaining = (self.requested_quantity.to_decimal() - received).max(Decimal::ZERO);
        Quantity::try_from(remaining).unwrap_or_else(|_| zero_quantity())
    }

    /// 登记一次补发/重做数量，累加后不得超过申请数量。
    pub fn record_reship(&mut self, quantity: Quantity) -> Result<()> {
        if quantity.to_decimal() <= Decimal::ZERO {
            return Err(Error::from(
                crate::error::messages::returns::RECORD_RESHIP_QUANTITY_MUST_BE_POSITIVE,
            ));
        }
        let next =
            self.reshipped_quantity.to_decimal().checked_add(quantity.to_decimal()).ok_or_else(|| {
                Error::from(crate::error::messages::returns::RECORD_RESHIP_QUANTITY_OVERFLOW)
            })?;
        if next > self.requested_quantity.to_decimal() {
            return Err(Error::from(crate::error::messages::returns::RECORD_RESHIP_QUANTITY_DISALLOWED));
        }
        self.reshipped_quantity = Quantity::try_from(next)?;
        Ok(())
    }

    /// 登记一次仓储退货入仓验收结果；支持多包裹分批累计验收，直至累计实退达到申请数量。
    /// 返回 `(本次不合格入隔离区数量, 本次累计验收批次序号)`。
    pub fn record_warehouse_inspection(
        &mut self,
        warehouse_id: WarehouseId,
        received_quantity: Quantity,
        quality_result: QualityResult,
        restockable_quantity: Quantity,
    ) -> Result<(Quantity, u32)> {
        let prev_received = self.received_quantity.map(|q| q.to_decimal()).unwrap_or(Decimal::ZERO);
        let prev_restockable = self.restockable_quantity.map(|q| q.to_decimal()).unwrap_or(Decimal::ZERO);
        let prev_unqualified = self.unqualified_quantity().map(|q| q.to_decimal()).unwrap_or(Decimal::ZERO);

        if self.received_quantity.is_some() && prev_received >= self.requested_quantity.to_decimal() {
            return Err(Error::from(crate::error::messages::returns::RETURN_LINE_ACCEPTANCE_INVALID));
        }
        if received_quantity.to_decimal().is_sign_negative() {
            return Err(Error::from(
                crate::error::messages::returns::RECORD_WAREHOUSE_INSPECTION_QUANTITY_DISALLOWED,
            ));
        }
        if restockable_quantity.to_decimal().is_sign_negative() {
            return Err(Error::from(crate::error::messages::returns::QUANTITY_DISALLOWED));
        }
        if restockable_quantity > received_quantity {
            return Err(Error::from(crate::error::messages::returns::QUANTITY_DISALLOWED_EXCEEDED));
        }
        if quality_result == QualityResult::Unqualified && restockable_quantity.to_decimal() > Decimal::ZERO {
            return Err(Error::from(crate::error::messages::returns::ACCEPTANCE_PRODUCT_INVALID));
        }
        // 后续分批验收允许某行本次实退为 0（用于多行包裹仅部分行到货，或丢件后以 0 完结少收验收），
        // 此时作为无变更空操作，完整保留原仓库与已累计验收事实。
        if self.received_quantity.is_some() && received_quantity.to_decimal().is_zero() {
            return Ok((zero_quantity(), self.inspection_count));
        }
        if let Some(existing_wh) = self.warehouse_id.as_ref()
            && prev_received > Decimal::ZERO
            && existing_wh != &warehouse_id
        {
            return Err(Error::from(crate::error::messages::returns::RETURN_LINE_INVALID));
        }

        let next_received_dec = prev_received
            .checked_add(received_quantity.to_decimal())
            .ok_or_else(|| Error::from(crate::error::messages::returns::RETURNS_QUANTITY_OVERFLOW))?;
        if next_received_dec > self.requested_quantity.to_decimal() {
            return Err(Error::from(
                crate::error::messages::returns::RECORD_WAREHOUSE_INSPECTION_QUANTITY_DISALLOWED_EXCEEDED,
            ));
        }
        let parcel_unqualified_dec =
            (received_quantity.to_decimal() - restockable_quantity.to_decimal()).max(Decimal::ZERO);
        let next_restockable_dec =
            prev_restockable.checked_add(restockable_quantity.to_decimal()).ok_or_else(|| {
                Error::from(crate::error::messages::returns::RECORD_WAREHOUSE_INSPECTION_QUANTITY_OVERFLOW)
            })?;
        let next_unqualified_dec = prev_unqualified
            .checked_add(parcel_unqualified_dec)
            .ok_or_else(|| Error::from(crate::error::messages::returns::QUANTITY_OVERFLOW))?;

        let next_received = Quantity::try_from(next_received_dec)?;
        let next_restockable = Quantity::try_from(next_restockable_dec)?;
        let next_unqualified = Quantity::try_from(next_unqualified_dec)?;
        let parcel_unqualified = Quantity::try_from(parcel_unqualified_dec)?;
        let effective_quality =
            if next_restockable_dec > Decimal::ZERO { QualityResult::Qualified } else { quality_result };

        validate_receiving(
            Some(next_received),
            Some(effective_quality),
            Some(next_restockable),
            self.requested_quantity,
        )?;
        let next_batch_seq = self.inspection_count.saturating_add(1);
        self.warehouse_id = Some(warehouse_id);
        self.received_quantity = Some(next_received);
        self.quality_result = Some(effective_quality);
        self.restockable_quantity = Some(next_restockable);
        self.unqualified_quantity = Some(next_unqualified);
        self.inspection_count = next_batch_seq;
        Ok((parcel_unqualified, next_batch_seq))
    }

    /// 更新退货明细的验收信息。
    /// 复用 `new` 的验收一致性校验；申请数量与原销售明细是固定字段。
    pub fn update(&mut self, update: SalesReturnLineUpdate) -> Result<()> {
        let received = update.received_quantity.or(self.received_quantity);
        let quality = update.quality_result.or(self.quality_result);
        let restockable = update.restockable_quantity.or(self.restockable_quantity);
        validate_receiving(received, quality, restockable, self.requested_quantity)?;

        self.received_quantity = received;
        self.quality_result = quality;
        self.restockable_quantity = restockable;
        Ok(())
    }

    /// 判断验收是否合格。
    pub fn is_qualified(&self) -> bool {
        self.quality_result == Some(QualityResult::Qualified)
    }

    /// 判断本行是否已经完成仓储退货验收。
    pub fn is_warehouse_inspected(&self) -> bool {
        self.received_quantity.is_some()
    }

    /// 判断本行仓储退货验收是否已全额收到退回商品（实退数量 >= 申请数量）。
    pub fn is_warehouse_fully_received(&self) -> bool {
        self.received_quantity.is_some_and(|qty| qty >= self.requested_quantity)
    }

    /// 判断本行是否已经全额完成补发/重做。
    pub fn is_fully_reshipped(&self) -> bool {
        self.reshipped_quantity >= self.requested_quantity
    }
}

// 校验验收信息一致性。
// 规则（数据模型 §6.11）：实际退回数量不得超过申请数量；可重新入库数量不得超过实际退回数量，且必须验收合格；验收不合格不得重新入库。
// 一致返回 `Ok(())`。
// `received` 为实际退回数量；`quality` 为验收结果。
// `restockable` 为可重新入库数量；`requested` 为申请退回数量。
// 验收信息不完整或数量关系矛盾时返回错误。
fn validate_receiving(
    received: Option<Quantity>,
    quality: Option<QualityResult>,
    restockable: Option<Quantity>,
    requested: Quantity,
) -> Result<()> {
    if let Some(received) = received {
        if received.to_decimal().is_sign_negative() {
            return Err(Error::from(
                crate::error::messages::returns::RECORD_WAREHOUSE_INSPECTION_QUANTITY_DISALLOWED,
            ));
        }
        if received > requested {
            return Err(Error::from(
                crate::error::messages::returns::RECORD_WAREHOUSE_INSPECTION_QUANTITY_DISALLOWED_EXCEEDED,
            ));
        }
    }

    if let (Some(restockable), Some(received)) = (restockable, received) {
        if restockable.to_decimal().is_sign_negative() {
            return Err(Error::from(crate::error::messages::returns::QUANTITY_DISALLOWED));
        }
        if restockable > received {
            return Err(Error::from(crate::error::messages::returns::QUANTITY_DISALLOWED_EXCEEDED));
        }
        if restockable.to_decimal() > Decimal::ZERO && quality != Some(QualityResult::Qualified) {
            return Err(Error::from(crate::error::messages::returns::ACCEPTANCE_PRODUCT_INVALID));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn qty(value: &str) -> Quantity {
        Quantity::from_str(value).unwrap()
    }

    fn data() -> SalesReturnLineData {
        SalesReturnLineData {
            sales_return_case_id: SalesReturnCaseId::new("src-1"),
            sales_order_line_id: SalesOrderLineId::new("so-1-l1"),
            source_fulfillment_fact_type: None,
            source_fulfillment_line_id: None,
            source_delivery_id: None,
            requested_quantity: qty("10.000000"),
            received_quantity: None,
            quality_result: None,
            restockable_quantity: None,
            warehouse_id: None,
            reshipped_quantity: zero_quantity(),
        }
    }

    #[test]
    fn new_accepts_pending_acceptance_line() {
        let line = SalesReturnLine::new(SalesReturnLineId::new("srl-1"), data()).unwrap();
        assert_eq!(line.requested_quantity, qty("10.000000"));
        assert!(line.received_quantity.is_none());
        assert!(!line.is_qualified());
    }

    #[test]
    fn new_rejects_non_positive_request_and_inconsistent_acceptance() {
        let non_positive = SalesReturnLineData { requested_quantity: qty("0.000000"), ..data() };
        assert!(SalesReturnLine::new(SalesReturnLineId::new("srl-2"), non_positive).is_err());

        let over_received = SalesReturnLineData { received_quantity: Some(qty("11.000000")), ..data() };
        assert!(SalesReturnLine::new(SalesReturnLineId::new("srl-3"), over_received).is_err());

        let restockable_without_quality = SalesReturnLineData {
            received_quantity: Some(qty("8.000000")),
            quality_result: None,
            restockable_quantity: Some(qty("8.000000")),
            ..data()
        };
        assert!(SalesReturnLine::new(SalesReturnLineId::new("srl-4"), restockable_without_quality).is_err());

        let restockable_over_received = SalesReturnLineData {
            received_quantity: Some(qty("5.000000")),
            quality_result: Some(QualityResult::Qualified),
            restockable_quantity: Some(qty("6.000000")),
            ..data()
        };
        assert!(SalesReturnLine::new(SalesReturnLineId::new("srl-5"), restockable_over_received).is_err());

        let rejected_restock = SalesReturnLineData {
            received_quantity: Some(qty("5.000000")),
            quality_result: Some(QualityResult::Unqualified),
            restockable_quantity: Some(qty("5.000000")),
            ..data()
        };
        assert!(SalesReturnLine::new(SalesReturnLineId::new("srl-6"), rejected_restock).is_err());
    }

    #[test]
    fn new_preserves_received_quantity_boundaries_and_errors() {
        for received in ["0.000000", "10.000000"] {
            let input = SalesReturnLineData { received_quantity: Some(qty(received)), ..data() };
            let line = SalesReturnLine::new(SalesReturnLineId::new("srl-1"), input).unwrap();
            assert_eq!(line.received_quantity, Some(qty(received)));
            assert_eq!(line.requested_quantity, qty("10.000000"));
            assert_eq!(line.quality_result, None);
            assert_eq!(line.restockable_quantity, None);
        }

        for (received, expected) in
            [("-0.000001", "实际退回数量不得为负"), ("10.000001", "实际退回数量不得超过申请数量")]
        {
            let input = SalesReturnLineData { received_quantity: Some(qty(received)), ..data() };
            assert!(matches!(
                SalesReturnLine::new(SalesReturnLineId::new("srl-2"), input),
                Err(Error::LogicError(message)) if message == expected
            ));
        }
    }

    #[test]
    fn partial_and_empty_updates_preserve_omitted_acceptance_fields() {
        let mut line = SalesReturnLine::new(SalesReturnLineId::new("srl-1"), data()).unwrap();
        line.base = BaseModel::fake();
        let before = line.clone();
        line.update(SalesReturnLineUpdate::default()).unwrap();
        assert_eq!(line, before);

        line.update(SalesReturnLineUpdate {
            quality_result: Some(QualityResult::Unqualified),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(line.received_quantity, None);
        assert_eq!(line.quality_result, Some(QualityResult::Unqualified));
        assert_eq!(line.restockable_quantity, None);

        line.update(SalesReturnLineUpdate {
            received_quantity: Some(qty("10.000000")),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(line.received_quantity, Some(qty("10.000000")));
        assert_eq!(line.quality_result, Some(QualityResult::Unqualified));
        assert_eq!(line.restockable_quantity, None);

        line.update(SalesReturnLineUpdate {
            quality_result: Some(QualityResult::Qualified),
            restockable_quantity: Some(qty("8.000000")),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(line.received_quantity, Some(qty("10.000000")));
        assert_eq!(line.quality_result, Some(QualityResult::Qualified));
        assert_eq!(line.restockable_quantity, Some(qty("8.000000")));

        line.update(SalesReturnLineUpdate {
            restockable_quantity: Some(qty("10.000000")),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(line.received_quantity, Some(qty("10.000000")));
        assert_eq!(line.quality_result, Some(QualityResult::Qualified));
        assert_eq!(line.restockable_quantity, Some(qty("10.000000")));
        assert_eq!(line.requested_quantity, before.requested_quantity);
        assert_eq!(line.sales_order_line_id, before.sales_order_line_id);
        assert_eq!(line.sales_return_case_id, before.sales_return_case_id);

        let before = line.clone();
        line.update(SalesReturnLineUpdate::default()).unwrap();
        assert_eq!(line, before);
    }

    #[test]
    fn invalid_acceptance_updates_keep_first_error_and_leave_line_unchanged() {
        let input = SalesReturnLineData {
            received_quantity: Some(qty("8.000000")),
            quality_result: Some(QualityResult::Qualified),
            restockable_quantity: Some(qty("5.000000")),
            ..data()
        };
        let mut line = SalesReturnLine::new(SalesReturnLineId::new("srl-1"), input).unwrap();
        line.base = BaseModel::fake();
        let before = line.clone();

        for (received, restockable, expected) in [
            (Some(qty("-0.000001")), Some(qty("9.000000")), "实际退回数量不得为负"),
            (Some(qty("10.000001")), Some(qty("11.000000")), "实际退回数量不得超过申请数量"),
            (None, Some(qty("8.000001")), "可重新入库数量不得超过实际退回数量"),
            (None, None, "仅验收合格的商品可以重新入库"),
        ] {
            assert!(matches!(
                line.update(SalesReturnLineUpdate {
                    received_quantity: received,
                    quality_result: Some(QualityResult::Unqualified),
                    restockable_quantity: restockable,
                }),
                Err(Error::LogicError(message)) if message == expected
            ));
            assert_eq!(line, before);
        }
    }

    #[test]
    fn update_applies_acceptance_progress() {
        let mut line = SalesReturnLine::new(SalesReturnLineId::new("srl-1"), data()).unwrap();

        line.update(SalesReturnLineUpdate {
            received_quantity: Some(qty("8.000000")),
            quality_result: Some(QualityResult::Qualified),
            restockable_quantity: Some(qty("8.000000")),
        })
        .unwrap();
        assert_eq!(line.received_quantity, Some(qty("8.000000")));
        assert!(line.is_qualified());
        assert_eq!(line.requested_quantity, qty("10.000000"), "关键字段不改");

        assert!(
            line.update(SalesReturnLineUpdate {
                received_quantity: Some(qty("12.000000")),
                ..Default::default()
            })
            .is_err()
        );
    }

    // 验证多包裹分批仓储退货验收：累加实退/合格/不合格数量，允许混合质检，满额后禁止超额或重复验收。
    #[test]
    fn multi_parcel_warehouse_inspection_accumulates_quantities_and_blocks_overflow() {
        let mut line = SalesReturnLine::new(SalesReturnLineId::new("srl-mp"), data()).unwrap();
        let wh = WarehouseId::new("wh-1");

        // 第 1 包裹：收到 4 件，其中 3 件合格入库、1 件不合格入隔离区
        let (unq1, seq1) = line
            .record_warehouse_inspection(wh.clone(), qty("4"), QualityResult::Qualified, qty("3"))
            .unwrap();
        assert_eq!(unq1, qty("1"));
        assert_eq!(seq1, 1);
        assert_eq!(line.received_quantity, Some(qty("4")));
        assert_eq!(line.restockable_quantity, Some(qty("3")));
        assert_eq!(line.unqualified_quantity(), Some(qty("1")));
        assert_eq!(line.remaining_receive_quantity(), qty("6"));
        assert!(!line.is_warehouse_fully_received());

        // 切换其他仓库二次验收被拒绝
        assert!(
            line.record_warehouse_inspection(
                WarehouseId::new("wh-other"),
                qty("2"),
                QualityResult::Unqualified,
                qty("0"),
            )
            .is_err()
        );

        // 第 2 包裹：收到 6 件，全部不合格（累计 10 件：3 合格 + 7 不合格）
        let (unq2, seq2) = line
            .record_warehouse_inspection(wh.clone(), qty("6"), QualityResult::Unqualified, qty("0"))
            .unwrap();
        assert_eq!(unq2, qty("6"));
        assert_eq!(seq2, 2);
        assert_eq!(line.received_quantity, Some(qty("10")));
        assert_eq!(line.restockable_quantity, Some(qty("3")));
        assert_eq!(line.unqualified_quantity(), Some(qty("7")));
        assert_eq!(line.remaining_receive_quantity(), qty("0"));
        assert!(line.is_warehouse_fully_received());

        // 足额后禁止再次验收
        assert!(line.record_warehouse_inspection(wh, qty("1"), QualityResult::Qualified, qty("1")).is_err());
    }

    // 回归验证（P2-5）：后续分批验收提交实退 0 时作为无变更空操作，保留原仓库与累计计数，且严格约束可入库数为 0。
    #[test]
    fn subsequent_zero_warehouse_inspection_is_noop_and_preserves_prior_facts() {
        let mut line = SalesReturnLine::new(SalesReturnLineId::new("srl-lost"), data()).unwrap();
        let wh1 = WarehouseId::new("wh-1");
        let wh2 = WarehouseId::new("wh-2");

        // 第 1 包裹收到 6/10（5 合格 + 1 不合格）
        let (unq1, seq1) = line
            .record_warehouse_inspection(wh1.clone(), qty("6"), QualityResult::Qualified, qty("5"))
            .unwrap();
        assert_eq!((unq1, seq1), (qty("1"), 1));
        let snapshot = line.clone();

        // 丢件完结或他行分批时本行实退 0：必须拒绝 restockable > 0
        assert!(
            line.record_warehouse_inspection(wh1.clone(), qty("0"), QualityResult::Qualified, qty("1"))
                .is_err()
        );
        assert_eq!(line, snapshot);

        // 实退 0、可入库 0：作为空操作返回 (0, 原批次号)，不改写原仓库或累计数量
        let (unq_noop, seq_noop) =
            line.record_warehouse_inspection(wh2, qty("0"), QualityResult::Unqualified, qty("0")).unwrap();
        assert_eq!((unq_noop, seq_noop), (qty("0"), 1));
        assert_eq!(line, snapshot);

        // 多行退货第 1 包裹 L2 实退 0，第 2 包裹 L2 仍为 0 亦保持空操作；后续实到 4 件正常累加。
        let mut l2 = SalesReturnLine::new(SalesReturnLineId::new("srl-l2"), data()).unwrap();
        let (l2_unq1, l2_seq1) = l2
            .record_warehouse_inspection(wh1.clone(), qty("0"), QualityResult::Qualified, qty("0"))
            .unwrap();
        assert_eq!((l2_unq1, l2_seq1), (qty("0"), 1));
        let l2_after_p1 = l2.clone();
        let (l2_unq2, l2_seq2) = l2
            .record_warehouse_inspection(wh1.clone(), qty("0"), QualityResult::Qualified, qty("0"))
            .unwrap();
        assert_eq!((l2_unq2, l2_seq2), (qty("0"), 1));
        assert_eq!(l2, l2_after_p1);

        let (l2_unq3, l2_seq3) =
            l2.record_warehouse_inspection(wh1, qty("4"), QualityResult::Qualified, qty("4")).unwrap();
        assert_eq!((l2_unq3, l2_seq3), (qty("0"), 2));
        assert_eq!(l2.received_quantity, Some(qty("4")));
        assert_eq!(l2.restockable_quantity, Some(qty("4")));
    }
}
