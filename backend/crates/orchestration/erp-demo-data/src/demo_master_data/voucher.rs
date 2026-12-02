//! 卡券通过正式原子创建入口生成商品、唯一 SKU 和卡券扩展修订。
use application_core::AuditActor;
use erp_catalog::{CreateProductRequest, CreateVoucherCategoryRequest, ProductKind, VoucherSkuInput};
use erp_workflow::ports::WorkflowAuthorizationPort;
use validator::Validate;

use super::{DemoMasterDataProcess, spec};
use crate::Result;

impl<A: WorkflowAuthorizationPort> DemoMasterDataProcess<A> {
    // 按普通商品或卡券类型选择正式创建入口，读取实际商品 ID 供演示清单登记，保留对应领域的校验与岗位限制。
    pub(super) async fn create_demo_product(
        &self,
        request: CreateProductRequest,
        actor: &AuditActor,
    ) -> Result<String> {
        if request.product_kind != ProductKind::Voucher {
            return Ok(self.ports.catalog.product_create(request, actor).await?.id);
        }
        let owner = self
            .role_actor(&spec::foundation_spec().product_maintainer_account)
            .await?
            .ok_or_else(crate::errors::messages::demo_master_data::maintenance_unavailable)?;
        let view = self.ports.catalog.voucher_category_create(voucher_request(&request)?, &owner).await?;
        view.product_id.ok_or_else(crate::errors::messages::demo_master_data::create_product_failed)
    }
}

// 把卡券种子转换为正式原子创建请求；编号、描述或多 SKU 输入不能按正式合同保留时拒绝，不静默丢弃模板字段。
pub(super) fn voucher_request(request: &CreateProductRequest) -> Result<CreateVoucherCategoryRequest> {
    let [sku] = request.skus.as_slice() else {
        return Err(crate::errors::messages::demo_master_data::sku_required());
    };
    if request.product_no.as_deref() != Some(sku.sku_no.as_str()) || !sku.spec_entries.is_empty() {
        return Err(crate::errors::messages::demo_master_data::sku_product_required());
    }

    let result = CreateVoucherCategoryRequest {
        voucher_no: sku.sku_no.clone(),
        name: request.name.clone(),
        description: request.description.clone().unwrap_or_default(),
        specification: request.specification.clone(),
        category_id: Some(request.category_id.clone()),
        new_category: None,
        brand_id: Some(request.brand_id.clone()),
        sku: Some(VoucherSkuInput {
            base_unit_id: sku.base_unit_id.clone(),
            barcode: sku.barcode.clone(),
            weight_kg: sku.weight_kg,
            volume_m3: sku.volume_m3,
            sales_visible_price_gross: sku.sales_visible_price_gross,
            bulk_price_gross: sku.bulk_price_gross,
            bulk_min_quantity: sku.bulk_min_quantity,
            market_price: sku.market_price,
        }),
        status: request.status,
        effective_from: Some(request.effective_from),
        effective_to: request.effective_to,
    };
    result.validate().map_err(|_| {
        crate::errors::messages::demo_master_data::voucher_request_configuration_validation_invalid()
    })?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use erp_core::money::{Amount, Quantity};

    use super::*;
    use crate::demo_master_data::plan;
    use crate::demo_master_data::seed::SeedRequest;

    #[test]
    fn voucher_uses_atomic_request_and_rejects_inconsistent_sku() {
        let steps = plan::demo_steps().unwrap();
        let SeedRequest::Product(product) = &steps.last().unwrap().request else { panic!("卡券种子") };
        let request = voucher_request(product).unwrap();
        assert_eq!(request.voucher_no, product.skus[0].sku_no);
        assert_eq!(request.sku.unwrap().sales_visible_price_gross, product.skus[0].sales_visible_price_gross);

        let mut invalid = product.clone();
        invalid.skus[0].sku_no = "another".into();
        assert!(voucher_request(&invalid).is_err());
        invalid.skus.clear();
        assert!(voucher_request(&invalid).is_err());
    }

    // 验证卡券原子创建保留公司三价和集采门槛，不把面额或供给成本用作公司参考价。
    #[test]
    fn voucher_preserves_company_prices_and_bulk_minimum() {
        let steps = plan::demo_steps().unwrap();
        let SeedRequest::Product(product) = &steps.last().unwrap().request else { panic!("卡券种子") };
        let mut product = product.clone();
        product.skus[0].bulk_price_gross = Some("90.00".parse::<Amount>().unwrap());
        product.skus[0].bulk_min_quantity = Some("100".parse::<Quantity>().unwrap());
        let sku = voucher_request(&product).unwrap().sku.unwrap();
        assert_eq!(sku.sales_visible_price_gross, product.skus[0].sales_visible_price_gross);
        assert_eq!(sku.bulk_price_gross, product.skus[0].bulk_price_gross);
        assert_eq!(sku.bulk_min_quantity, product.skus[0].bulk_min_quantity);
        assert_eq!(sku.market_price, product.skus[0].market_price);
    }
}
