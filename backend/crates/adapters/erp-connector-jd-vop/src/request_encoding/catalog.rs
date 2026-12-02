//! 商品和地址网关参数；保留商品池请求对象，其余方法使用已实测的顶层字段。
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use super::*;

// 商品或地址查询发出前，按受信渠道把类型化请求编码为业务 JSON：商品池列表用请求对象，其余方法用顶层字段。
// 非法标识、数量或不属于这组的请求在签名前拒绝。
pub(super) fn read(
    request: &JdVopReadRequest,
    context: &JdVopRequestContext,
) -> ConnectorResult<Box<RawValue>> {
    use JdVopReadRequest as R;
    match request {
        R::Pools => nested("getSkuPoolInfoGoodsReq", json!({}), context),
        R::PoolPage { pool_id, offset, page_size } => {
            if page_size.get() > 100 {
                return Err(crate::errors::protocol::product_pool_pagination_exceeded());
            }
            flat(
                json!({"bizPoolId":pool_id,"offset":identifier_or_zero(offset)?,"pageSize":page_size.get()}),
                context,
            )
        },
        R::Detail { sku_id, query_ext_set } => {
            if query_ext_set.iter().any(|value| *value > u32::try_from(i32::MAX).expect("int正上限可表示"))
            {
                return Err(crate::errors::protocol::product_scope_out_of_range());
            }
            flat(json!({"skuId":identifier(sku_id)?,"queryExtSet":query_ext_set}), context)
        },
        R::Price { sku_id, quantity } => {
            identifier(sku_id)?;
            flat(json!({"sku":sku_id,"num":price_quantity(quantity)?}), context)
        },
        R::Images { sku_id } => flat(json!({"skuId":[identifier(sku_id)?]}), context),
        R::Categories { category_ids } => flat(json!({"categoryId":ids(category_ids,100)?}), context),
        _ => address(request, context),
    }
}

fn price_quantity(raw: &str) -> ConnectorResult<String> {
    let quantity: Decimal = raw.parse().map_err(|_| crate::errors::protocol::quote_quantity_invalid())?;
    if quantity <= Decimal::ZERO || !quantity.fract().is_zero() {
        return Err(crate::errors::protocol::quote_quantity_invalid());
    }
    quantity
        .to_u32()
        .filter(|value| *value <= u32::try_from(i32::MAX).expect("int正上限可表示"))
        .map(|value| value.to_string())
        .ok_or_else(crate::errors::protocol::quote_quantity_out_of_range)
}

fn address(request: &JdVopReadRequest, context: &JdVopRequestContext) -> ConnectorResult<Box<RawValue>> {
    match request {
        JdVopReadRequest::Areas { level, parent_code } => {
            if !(1..=4).contains(level) || (*level != 1 && parent_code.is_none()) {
                return Err(crate::errors::protocol::number_invalid());
            }
            let mut fields = json!({"areaLevel":level});
            if let Some(parent) = parent_code {
                fields["jdAreaId"] = json!(identifier_or_zero(parent)?);
            }
            flat(fields, context)
        },
        JdVopReadRequest::VerifyAddress { province, city, county, town } => {
            flat(area(&[province.clone(), city.clone(), county.clone(), town.clone()])?, context)
        },
        _ => Err(crate::errors::protocol::product_address_mismatch()),
    }
}
