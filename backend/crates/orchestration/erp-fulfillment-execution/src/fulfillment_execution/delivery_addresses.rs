//! 授权发货详情的地址读取与来源快照；敏感资料只加密落库。
use std::collections::BTreeMap;

use application_core::AuditActor;
use erp_core::ids::{DeliveryId, SalesOrderRevisionId};
use erp_core::money::Quantity;
use erp_fulfillment::dto::DeliveryDetailView;
use erp_fulfillment::entity::fulfillment::{
    Delivery, DeliveryAddressSnapshot, DeliveryDestination, DeliveryLine, DeliveryPacking, DeliveryType,
    PackingItem,
};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::AccessTarget;
use erp_party::SensitiveDataCodec;
use erp_permissions::fulfillment;
use erp_procurement::repository::PurchaseOrderExt;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_supply::api_order::for_purchase;
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use super::FulfillmentProcess;
use super::purchase_context::guard_fulfillment_sales_order;
use crate::Result;
use crate::errors::messages::fulfillment_execution as messages;

impl FulfillmentProcess {
    /// 在已有发货详情权限下读取地址和包裹，正式记录只使用冻结快照。
    ///
    /// id为真实发货单身份，actor为已认证账号。表头、真实行、地址分配及包裹；无可信地址时返回空分配。来源缺失、快照损坏或数据库读取失败时拒绝。
    pub async fn delivery_packing_detail(&self, id: &str, actor: &AuditActor) -> Result<DeliveryDetailView> {
        let process = self.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { process.delivery_packing_snapshot(&id, &actor, executor).await })
            })
            .await
    }

    // 发货详情资格、来源资料和解密地址沿用同一个快照执行器。
    async fn delivery_packing_snapshot(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<DeliveryDetailView> {
        self.task_identity
            .require(actor, &fulfillment::DELIVERY_DELIVERY_DETAIL, AccessTarget::Operation, executor)
            .await?;

        let mut view = self.domain().load_delivery_view(id, executor).await?;
        let delivery =
            self.db.deliveries().find_by_id(id, executor).await?.ok_or_else(messages::shipment_not_found)?;
        let lines =
            self.db.fulfillment().delivery_lines_by_delivery_ids(&[DeliveryId::new(id)], executor).await?;

        view.address_snapshot = if delivery.is_editable() {
            let (source, recovered_packing) = address_source(
                &self.db,
                &self.sensitive_data,
                &self.fingerprint_key,
                &delivery,
                &lines,
                executor,
            )
            .await?;
            if let Some(packing) = recovered_packing {
                view.packing = Some(packing);
            }
            source
        } else {
            frozen_addresses(&self.sensitive_data, &delivery)?
        };
        if delivery.is_editable()
            && view.address_snapshot.is_none()
            && !external_delivery(&self.db, &delivery, executor).await?
        {
            view.packing_unavailable_reason = Some("此草稿的数量无法与来源收货地址完整对应，请先核对来源交付安排并重新分配发货任务。原物流记录已保留。".into());
        }
        Ok(view)
    }
}

pub(super) fn frozen_addresses(
    codec: &SensitiveDataCodec,
    delivery: &Delivery,
) -> Result<Option<DeliveryAddressSnapshot>> {
    delivery
        .packing_addresses_encrypted
        .as_ref()
        .map(|cipher| {
            let plain = codec.decrypt(cipher)?;
            serde_json::from_str(&plain).map_err(|_| messages::shipment_address_unreadable())
        })
        .transpose()
}

pub(super) fn freeze_addresses(
    codec: &SensitiveDataCodec,
    delivery: &mut Delivery,
    snapshot: &DeliveryAddressSnapshot,
) -> Result<()> {
    let plain = serde_json::to_string(snapshot).map_err(|_| messages::shipment_address_unavailable())?;
    delivery.packing_addresses_encrypted = Some(codec.encrypt(&plain)?);
    Ok(())
}

pub(super) async fn address_source(
    db: &Database,
    codec: &SensitiveDataCodec,
    key: &[u8],
    delivery: &Delivery,
    lines: &[DeliveryLine],
    executor: &mut dyn Executor,
) -> Result<(Option<DeliveryAddressSnapshot>, Option<DeliveryPacking>)> {
    let (revision, version) = source_context(db, delivery, executor).await?;
    if let Some(frozen) = frozen_addresses(codec, delivery)? {
        if frozen.source_version != version {
            return Err(messages::source_changed());
        }
        let (source, recovered_packing) = recover_appended_warehouse_lines(delivery, lines, frozen);
        return Ok((Some(source), recovered_packing));
    }
    if external_delivery(db, delivery, executor).await? {
        return Ok((None, None));
    }
    if let Some(snapshot) =
        super::address_arrangement::planned_source(db, codec, key, delivery, &version, executor).await?
    {
        return Ok((Some(snapshot), None));
    }
    Ok((collect_destinations(db, key, revision, version, lines, executor).await?, None))
}

// 旧仓发草稿曾允许在冻结后追加预占。未分配的新行先留给后续任务，已登记的运单保持原归属。
fn recover_appended_warehouse_lines(
    delivery: &Delivery,
    lines: &[DeliveryLine],
    frozen: DeliveryAddressSnapshot,
) -> (DeliveryAddressSnapshot, Option<DeliveryPacking>) {
    if delivery.delivery_type != DeliveryType::WarehouseShip || delivery.is_reship() {
        return (frozen, None);
    }

    let covered = frozen
        .destinations
        .iter()
        .flat_map(|row| row.items.iter().map(|item| item.delivery_line_id.as_str()))
        .collect::<std::collections::HashSet<_>>();
    let appended = lines
        .iter()
        .filter(|line| !covered.contains(line.base.id.as_str()))
        .map(|line| PackingItem { delivery_line_id: line.base.id.clone(), quantity: line.quantity })
        .collect::<Vec<_>>();
    if appended.is_empty() {
        return (frozen, None);
    }

    let mut next = frozen.clone();
    if let Some(pending) = next.destinations.iter_mut().find(|row| row.pending_address) {
        pending.items.extend(appended);
    } else {
        next.destinations.push(pending_destination(appended));
    }

    let recovered = if let Some(packing) = &delivery.packing {
        let (recovered, removed) = packing.rebase(&frozen, &next);
        if removed != 0 {
            return (frozen, None);
        }
        Some(recovered)
    } else {
        None
    };
    (next, recovered)
}

fn pending_destination(items: Vec<PackingItem>) -> DeliveryDestination {
    DeliveryDestination {
        key: "pending-address".into(),
        recipient: String::new(),
        phone: String::new(),
        address: String::new(),
        pending_address: true,
        items,
    }
}

pub(super) async fn source_context(
    db: &Database,
    delivery: &Delivery,
    executor: &mut dyn Executor,
) -> Result<(String, String)> {
    let sales = db
        .sales_orders()
        .find_by_id(delivery.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(messages::source_sales_order_not_found)?;
    let revision =
        sales.stable.current_revision_id.ok_or_else(messages::sales_order_effective_revision_missing)?;
    let purchase = if let Some(id) = &delivery.purchase_order_id {
        Some(
            db.purchase_orders()
                .find_by_id(id.as_ref(), executor)
                .await?
                .ok_or_else(messages::source_context_source_purchase_order_not_found)?,
        )
    } else {
        None
    };
    let version = format!(
        "{}:{}",
        revision,
        purchase
            .as_ref()
            .and_then(|order| order.stable.current_revision_id.as_deref())
            .unwrap_or("warehouse")
    );
    Ok((revision, version))
}

async fn collect_destinations(
    db: &Database,
    key: &[u8],
    revision: String,
    version: String,
    lines: &[DeliveryLine],
    executor: &mut dyn Executor,
) -> Result<Option<DeliveryAddressSnapshot>> {
    let sales_lines = db
        .sales_order_revision_lines()
        .list_lines_by_revision(&SalesOrderRevisionId::new(revision), executor)
        .await?;
    let goods = db
        .sales_order_goods_service_line_revisions()
        .list_by_revision_line_ids(
            &sales_lines.iter().map(|line| line.base.id.clone().into()).collect::<Vec<_>>(),
            executor,
        )
        .await?;

    let ids = lines
        .iter()
        .filter_map(|line| line.purchase_line_sales_allocation_id.as_ref().map(ToString::to_string))
        .collect::<Vec<_>>();
    let allocations = db.purchase_line_sales_allocations().list_active_by_ids(&ids, executor).await?;
    let purchase_ids =
        allocations.iter().map(|row| row.purchase_order_revision_line_id.to_string()).collect::<Vec<_>>();
    let purchase_lines =
        db.purchase_order_revision_lines().list_active_by_ids(&purchase_ids, executor).await?;

    let mut destinations = BTreeMap::new();
    for line in lines {
        if let Some(allocation_id) = &line.purchase_line_sales_allocation_id {
            let rows = purchase_rows(allocation_id.as_ref(), &allocations, &purchase_lines)?;
            if !append_destinations(&mut destinations, key, line, rows)? {
                return Ok(None);
            }
        } else {
            let source = sales_lines
                .iter()
                .find(|source| source.sales_order_line_id == line.sales_order_line_id)
                .ok_or_else(messages::collect_destinations_product_changed)?;
            let goods = goods
                .iter()
                .find(|goods| goods.revision_line_id.as_ref() == source.base.id)
                .ok_or_else(messages::allocation_id_line_purchase_line_sales_allocation_id_conflict)?;
            let rows = goods
                .delivery_allocations
                .iter()
                .map(|row| (row.recipient.as_str(), row.phone.as_str(), row.full_address(), row.quantity))
                .collect::<Vec<_>>();
            if !append_destinations(&mut destinations, key, line, rows)? {
                return Ok(None);
            }
        }
    }
    Ok(Some(DeliveryAddressSnapshot {
        source_version: version,
        destinations: destinations.into_values().collect(),
    }))
}

// 从真实采购销售分配提取已经审核的地址数量。
fn purchase_rows<'a>(
    allocation_id: &str,
    allocations: &[erp_procurement::entity::purchase_order::PurchaseLineSalesAllocation],
    purchase_lines: &'a [erp_procurement::entity::purchase_order::PurchaseOrderRevisionLine],
) -> Result<Vec<(&'a str, &'a str, String, Quantity)>> {
    let allocation = allocations
        .iter()
        .find(|row| row.base.id == allocation_id)
        .ok_or_else(messages::original_procurement_not_found)?;
    let source = purchase_lines
        .iter()
        .find(|row| row.base.id == allocation.purchase_order_revision_line_id.as_ref())
        .ok_or_else(messages::procurement_product_not_found)?;
    Ok(source
        .delivery_allocations
        .iter()
        .map(|row| (row.recipient.as_str(), row.phone.as_str(), row.full_address(), row.quantity))
        .collect::<Vec<_>>())
}

fn append_destinations(
    destinations: &mut BTreeMap<String, DeliveryDestination>,
    key: &[u8],
    line: &DeliveryLine,
    mut rows: Vec<(&str, &str, String, Quantity)>,
) -> Result<bool> {
    if rows.len() == 1 && line.quantity <= rows[0].3 {
        rows[0].3 = line.quantity;
    }
    let total = PackingItem::total(rows.iter().map(|row| row.3))?;
    // 历史部分草稿没有地址消费凭据时不猜测剩余属于哪个地址。
    if rows.is_empty() {
        destinations
            .entry("pending-address".into())
            .or_insert_with(|| pending_destination(Vec::new()))
            .items
            .push(PackingItem { delivery_line_id: line.base.id.clone(), quantity: line.quantity });
        return Ok(true);
    }
    if total != line.quantity {
        return Ok(false);
    }

    for (recipient, phone, address, quantity) in rows {
        let identity = serde_json::to_string(&(recipient, phone, &address))
            .map_err(|_| messages::append_destinations_failed())?;
        let id = Delivery::address_snapshot_fingerprint(&identity, key);
        let destination = destinations.entry(id.clone()).or_insert_with(|| DeliveryDestination {
            pending_address: false,
            key: id,
            recipient: recipient.into(),
            phone: phone.into(),
            address,
            items: Vec::new(),
        });
        if let Some(item) = destination.items.iter_mut().find(|item| item.delivery_line_id == line.base.id) {
            item.quantity = PackingItem::total([item.quantity, quantity])?;
        } else {
            destination.items.push(PackingItem { delivery_line_id: line.base.id.clone(), quantity });
        }
    }
    Ok(true)
}

// API 子单使用供应商冻结地址和独立观察流程，不接受整张采购的地址推断。
pub(super) async fn external_delivery(
    db: &Database,
    delivery: &Delivery,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let Some(id) = &delivery.purchase_order_id else { return Ok(false) };
    let executions = for_purchase(db, id.as_ref(), None, executor).await?;
    Ok(executions.iter().any(|execution| format!("{}-delivery", execution.base.id) == delivery.base.id))
}

// 在确认事务内写入来源版本锁，使改地址、改单与发货确认不能依据同一旧版本分别提交。
pub(super) async fn guard_sources(
    db: &Database,
    delivery: &Delivery,
    executor: &mut dyn Executor,
) -> Result<()> {
    guard_fulfillment_sales_order(db, &delivery.sales_order_id, executor).await?;
    if let Some(id) = &delivery.purchase_order_id {
        let mut purchase = db
            .purchase_orders()
            .find_by_id(id.as_ref(), executor)
            .await?
            .ok_or_else(messages::source_context_source_purchase_order_not_found)?;
        db.purchase_orders().update(&mut purchase, executor).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use erp_fulfillment::entity::fulfillment::{
        DeliveryData, DeliveryDispatch, DeliveryLineData, DeliveryPackage,
    };

    use super::*;
    fn line() -> DeliveryLine {
        DeliveryLine::new(
            "line".to_string().into(),
            DeliveryLineData {
                delivery_id: "delivery".to_string().into(),
                line_no: 1,
                sales_order_line_id: "sales-line".to_string().into(),
                quantity: "3".parse().unwrap(),
                stock_reservation_id: None,
                purchase_line_sales_allocation_id: Some("allocation".to_string().into()),
            },
            DeliveryType::SupplierDirect,
        )
        .unwrap()
    }
    #[test]
    fn identical_recipient_and_address_are_merged_before_partition() {
        let mut result = BTreeMap::new();
        assert!(
            append_destinations(
                &mut result,
                b"test-key",
                &line(),
                vec![
                    ("甲", "13800000000", "地址".into(), "1".parse().unwrap()),
                    ("甲", "13800000000", "地址".into(), "2".parse().unwrap()),
                ]
            )
            .unwrap()
        );

        assert_eq!(result.len(), 1);
        let address = result.values().next().unwrap();
        assert_eq!(address.items.len(), 1);
        assert_eq!(address.items[0].quantity, line().quantity);
    }
    #[test]
    fn partial_task_with_multiple_source_addresses_is_never_guessed() {
        let mut result = BTreeMap::new();
        assert!(
            !append_destinations(
                &mut result,
                b"test-key",
                &line(),
                vec![
                    ("甲", "13800000000", "地址甲".into(), "2".parse().unwrap()),
                    ("乙", "13900000000", "地址乙".into(), "2".parse().unwrap()),
                ]
            )
            .unwrap()
        );
        assert!(result.is_empty());
    }
    #[test]
    fn one_destination_can_safely_represent_a_partial_task() {
        let mut result = BTreeMap::new();
        assert!(
            append_destinations(
                &mut result,
                b"test-key",
                &line(),
                vec![("甲", "13800000000", "地址".into(), "5".parse().unwrap()),]
            )
            .unwrap()
        );
        assert_eq!(result.values().next().unwrap().items[0].quantity, line().quantity);
    }

    #[test]
    fn legacy_appended_receipt_keeps_existing_label_and_is_left_for_the_next_shipment() {
        let mut delivery = Delivery::new(
            DeliveryId::new("delivery"),
            DeliveryData {
                delivery_no: "D-1".into(),
                delivery_type: DeliveryType::WarehouseShip,
                sales_order_id: "sales".to_owned().into(),
                purchase_order_id: None,
                warehouse_id: Some("warehouse".to_owned().into()),
                tracking_entries: vec![],
                address_snapshot_encrypted: None,
                address_snapshot_fingerprint: None,
            },
        )
        .unwrap();
        let line = |index: u32| {
            DeliveryLine::new(
                format!("line-{index}").into(),
                DeliveryLineData {
                    delivery_id: "delivery".to_owned().into(),
                    line_no: index,
                    sales_order_line_id: "sales-line".to_owned().into(),
                    quantity: "2".parse().unwrap(),
                    stock_reservation_id: Some(format!("reservation-{index}").into()),
                    purchase_line_sales_allocation_id: None,
                },
                DeliveryType::WarehouseShip,
            )
            .unwrap()
        };
        let lines = [line(1), line(2)];
        let mut destinations = BTreeMap::new();
        append_destinations(
            &mut destinations,
            b"test-key",
            &lines[0],
            vec![("收件人", "13800000000", "测试地址".into(), "4".parse().unwrap())],
        )
        .unwrap();
        let frozen = DeliveryAddressSnapshot {
            source_version: "sales-revision:warehouse".into(),
            destinations: destinations.into_values().collect(),
        };
        let destination = &frozen.destinations[0];
        let package = DeliveryPackage {
            id: "package-1".into(),
            destination_key: destination.key.clone(),
            carrier: "顺丰".into(),
            tracking_no: "TRACK-1".into(),
            items: destination.items.clone(),
        };
        delivery.packing = Some(DeliveryPacking {
            source_version: frozen.source_version.clone(),
            dispatch: vec![DeliveryDispatch {
                destination_key: destination.key.clone(),
                items: destination.items.clone(),
            }],
            packages: vec![package.clone()],
        });

        let (address_source, packing) = recover_appended_warehouse_lines(&delivery, &lines, frozen);
        let packing = packing.unwrap();
        assert_eq!(packing.packages, vec![package]);
        packing.validate(&address_source, &lines, true).unwrap();
        assert_eq!(address_source.destinations[1].items[0].quantity, lines[1].quantity);
        assert!(address_source.destinations[1].pending_address);
        assert_eq!(packing.dispatch[1].items[0].quantity, "0".parse().unwrap());
    }
}
