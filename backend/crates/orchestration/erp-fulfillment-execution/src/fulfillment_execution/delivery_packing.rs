//! 地址包裹保存、部分发货和剩余任务共用原发货事务。
use std::sync::Arc;

use erp_core::ids::DeliveryId;
use erp_fulfillment::entity::fulfillment::{
    Delivery, DeliveryAddressSnapshot, DeliveryData, DeliveryLine, DeliveryPacking,
};
use erp_fulfillment::repository::FulfillmentExt;
use erp_fulfillment::service::document_number::next_delivery_no;
use erp_identity::AuthorizationService;
use erp_party::SensitiveDataCodec;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use super::delivery_addresses::{address_source, external_delivery, freeze_addresses, guard_sources};
use super::task::{FulfillmentTaskObject, ensure_fulfillment_task};
use crate::Result;

pub(super) struct PackingContext {
    pub codec: std::sync::Arc<SensitiveDataCodec>,
    pub key: Vec<u8>,
    pub input: Option<DeliveryPacking>,
    pub legacy_tracking: bool,
}

impl PackingContext {
    // 校验并冻结完整地址包裹草稿；旧请求不得覆盖已升级草稿。
    //
    // 数据库、真实发货和行、本次输入、是否确认及同一事务执行器。已应用草稿的可信地址快照；旧格式无输入时返回空。地址不明、来源变化、数量或包裹不合法时拒绝。
    pub(super) async fn apply(
        &self,
        db: &Database,
        delivery: &mut Delivery,
        lines: &[DeliveryLine],
        posting: bool,
        executor: &mut dyn Executor,
    ) -> Result<Option<DeliveryAddressSnapshot>> {
        if (delivery.packing.is_some() || self.input.is_some()) && self.legacy_tracking {
            return Err(crate::errors::messages::fulfillment_execution::address_conflict());
        }
        let packing = self.input.clone().or_else(|| delivery.packing.clone());
        let Some(mut packing) = packing else {
            if posting && !external_delivery(db, delivery, executor).await? {
                return Err(
                    crate::errors::messages::fulfillment_execution::shipping_address_shipment_invalid(),
                );
            }
            return Ok(None);
        };

        guard_sources(db, delivery, executor).await?;
        let (source, recovered_packing) =
            address_source(db, &self.codec, &self.key, delivery, lines, executor).await?;
        let source = source.ok_or_else(crate::errors::messages::fulfillment_execution::receiving_missing)?;
        if self.input.is_none()
            && let Some(recovered) = recovered_packing
        {
            packing = recovered;
        }
        packing.validate(&source, lines, posting)?;

        delivery.tracking_entries = packing.tracking(lines)?;
        delivery.packing = Some(packing);
        freeze_addresses(&self.codec, delivery, &source)?;
        Ok(Some(source))
    }

    // 在原发货事务中核对来源并拆出本次行，后续库存及来源状态校验由原流程执行，付款不阻止确认。
    //
    // 数据库、任务能力、草稿、真实行及同一执行器。返回本次需要过账的真实行。来源、包裹、数量或剩余任务失败时回滚。
    pub(super) async fn prepare_posting(
        &self,
        db: &Database,
        identity: &Arc<AuthorizationService>,
        delivery: &mut Delivery,
        lines: Vec<DeliveryLine>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<DeliveryLine>> {
        let source = self.apply(db, delivery, &lines, true, executor).await?;
        super::delivery_tracking::ensure_tracking_sources(db, delivery, &lines, executor).await?;
        match source {
            Some(source) => self.partition(db, identity, delivery, &lines, source, executor).await,
            None => {
                guard_sources(db, delivery, executor).await?;
                Ok(lines)
            },
        }
    }

    // 将本次发货拆成逐地址正式行，未发数量在同一事务生成新任务。
    //
    // 数据库、任务能力、发货草稿、真实行、校验后的收件分配及调用方执行器。原发货单保留本次数量；返回其按地址拆开的行。数量不守恒、保存行或创建剩余任务失败时回滚整个事务。
    pub(super) async fn partition(
        &self,
        db: &Database,
        identity: &Arc<AuthorizationService>,
        delivery: &mut Delivery,
        original: &[DeliveryLine],
        source: DeliveryAddressSnapshot,
        executor: &mut dyn Executor,
    ) -> Result<Vec<DeliveryLine>> {
        let packing = delivery
            .packing
            .clone()
            .ok_or_else(crate::errors::messages::fulfillment_execution::shipment_missing)?;
        let mut rest = new_remainder(delivery, next_id(), next_delivery_no(db).await?)?;
        let (shipped, remaining, current_source, rest_source, current_packing) =
            packing.partition(delivery, &rest, original, &source, next_id)?;

        db.fulfillment()
            .replace_delivery_lines_for_packing(
                &DeliveryId::new(delivery.base.id.clone()),
                original,
                &shipped,
                executor,
            )
            .await?;
        delivery.tracking_entries = delivery.packing.insert(current_packing).tracking(&shipped)?;
        freeze_addresses(&self.codec, delivery, &current_source)?;

        if !remaining.is_empty() {
            freeze_addresses(&self.codec, &mut rest, &rest_source)?;
            db.fulfillment().create_delivery_with_lines(&rest, &remaining, executor).await?;
            ensure_fulfillment_task(db, identity, FulfillmentTaskObject::Delivery(&rest), executor).await?;
        }
        Ok(shipped)
    }
}

fn new_remainder(source: &Delivery, id: String, number: String) -> Result<Delivery> {
    let id = DeliveryId::new(id);
    let data = DeliveryData {
        delivery_no: number,
        delivery_type: source.delivery_type,
        sales_order_id: source.sales_order_id.clone(),
        purchase_order_id: source.purchase_order_id.clone(),
        warehouse_id: source.warehouse_id.clone(),
        tracking_entries: Vec::new(),
        address_snapshot_encrypted: None,
        address_snapshot_fingerprint: None,
    };
    Ok(match &source.reship_return_case_id {
        Some(case_id) => Delivery::new_reship(id, data, case_id.clone())?,
        None => Delivery::new(id, data)?,
    })
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{SalesOrderId, SalesReturnCaseId, WarehouseId};
    use erp_fulfillment::entity::fulfillment::DeliveryType;

    use super::*;

    #[test]
    fn remaining_shipment_keeps_reship_identity() {
        let return_case_id = SalesReturnCaseId::new("return-1");
        let original = Delivery::new_reship(
            DeliveryId::new("delivery-1"),
            DeliveryData {
                delivery_no: "DEL-1".into(),
                delivery_type: DeliveryType::WarehouseShip,
                sales_order_id: SalesOrderId::new("sales-1"),
                purchase_order_id: None,
                warehouse_id: Some(WarehouseId::new("warehouse-1")),
                tracking_entries: Vec::new(),
                address_snapshot_encrypted: None,
                address_snapshot_fingerprint: None,
            },
            return_case_id.clone(),
        )
        .unwrap();

        let remainder = new_remainder(&original, "delivery-2".into(), "DEL-2".into()).unwrap();
        assert_eq!(remainder.reship_return_case_id, Some(return_case_id));
    }
}
