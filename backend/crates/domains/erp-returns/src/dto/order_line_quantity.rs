use erp_core::money::Quantity;
use rust_decimal::Decimal;
use serde::Serialize;

use crate::Result;
use crate::error::messages as errors;

/// 订单当前生效行的独立退货数量与净有效数量。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OrderLineReturnQuantityView {
    /// 销售稳定行或采购当前版本行的身份。
    pub line_id: String,
    /// 当前订单版本之外，由已确认退货扣减的数量。
    pub returned_quantity: Quantity,
    /// 当前版本数量扣除已确认退货，最低为零。
    pub net_effective_quantity: Quantity,
}

impl OrderLineReturnQuantityView {
    pub fn new(line_id: &str, ordered: Quantity, returned: Option<Quantity>) -> Result<Self> {
        let returned_quantity = returned.unwrap_or(Quantity::try_from(Decimal::ZERO)?);
        let net = ordered
            .to_decimal()
            .checked_sub(returned_quantity.to_decimal())
            .ok_or_else(errors::net_effective_quantity_overflow)?;
        Ok(Self {
            line_id: line_id.to_owned(),
            returned_quantity,
            net_effective_quantity: Quantity::try_from(net.max(Decimal::ZERO))?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_quantities_keep_exact_decimals_and_clamp_net_at_zero() {
        let ordered = "1.000003".parse().unwrap();
        let no_returns = OrderLineReturnQuantityView::new("unreturned", ordered, None).unwrap();
        assert_eq!(no_returns.returned_quantity, "0".parse().unwrap());
        assert_eq!(no_returns.net_effective_quantity, ordered);

        let partially_returned =
            OrderLineReturnQuantityView::new("partial", ordered, Some("0.000002".parse().unwrap())).unwrap();
        assert_eq!(
            serde_json::to_value(partially_returned).unwrap(),
            serde_json::json!({
                "line_id": "partial",
                "returned_quantity": "0.000002",
                "net_effective_quantity": "1.000001",
            })
        );

        let returned = "2.1".parse().unwrap();
        let entire_line = OrderLineReturnQuantityView::new("returned", ordered, Some(returned)).unwrap();
        assert_eq!(entire_line.returned_quantity, returned);
        assert_eq!(entire_line.net_effective_quantity, "0".parse().unwrap());
    }
}
