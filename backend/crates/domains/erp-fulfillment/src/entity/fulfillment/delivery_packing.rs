//! 地址分组、包裹商品数量和部分发货的确定性合同。
use std::collections::{BTreeMap, HashSet};

use erp_core::money::Quantity;
use erp_core::{Error, Result};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::{DeliveryLine, DeliveryTrackingEntries, DeliveryTrackingEntry};

/// 一个地址下的真实发货行及其数量。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackingItem {
    pub delivery_line_id: String,
    pub quantity: Quantity,
}

impl PackingItem {
    /// 安全汇总来源分配数量。
    /// 返回保持六位精度的数量合计。
    /// `quantities` 为同一真实发货行的来源数量。
    /// 数值溢出或超过数量精度时拒绝。
    pub fn total(quantities: impl IntoIterator<Item = Quantity>) -> Result<Quantity> {
        let total = quantities.into_iter().try_fold(Decimal::ZERO, |sum, value| {
            sum.checked_add(value.to_decimal())
                .ok_or(crate::error::messages::fulfillment::ADDRESS_QUANTITY_OUT_OF_RANGE)
        })?;
        Quantity::try_from(total)
    }
}

/// 收件资料仅在授权详情中解密；持久化必须使用加密快照。
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeliveryDestination {
    pub key: String,
    pub recipient: String,
    pub phone: String,
    pub address: String,
    pub items: Vec<PackingItem>,
    #[serde(default)]
    pub pending_address: bool,
}
impl std::fmt::Debug for DeliveryDestination {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeliveryDestination").field("items", &self.items).finish_non_exhaustive()
    }
}

/// 来源版本与收件分配；正式发货后冻结，不由当前销售地址重建历史。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeliveryAddressSnapshot {
    pub source_version: String,
    pub destinations: Vec<DeliveryDestination>,
}

/// 一个包裹只属于一个收货地址，可包含多条商品明细。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeliveryPackage {
    pub id: String,
    pub destination_key: String,
    pub carrier: String,
    pub tracking_no: String,
    pub items: Vec<PackingItem>,
}

/// 地址本次发货数量；允许零，未发部分留在后续任务。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeliveryDispatch {
    pub destination_key: String,
    pub items: Vec<PackingItem>,
}

/// 完整草稿。来源版本必须与服务端当前来源一致。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeliveryPacking {
    pub source_version: String,
    pub dispatch: Vec<DeliveryDispatch>,
    pub packages: Vec<DeliveryPackage>,
}

type Quantities = BTreeMap<(String, String), Decimal>;

/// 单次发货允许的最多收货地址分组数。
pub const MAX_PACKING_ADDRESSES: usize = 200;
/// 单次发货允许的最多包裹数。
pub const MAX_PACKING_PACKAGES: usize = 1000;
/// 单地址或单包裹允许的最多商品明细行数。
pub const MAX_PACKING_ITEMS_PER_GROUP: usize = 500;
/// 单次发货允许的最多「包裹-商品」关联明细总数。
pub const MAX_PACKING_ITEM_LINKS: usize = 5000;

impl DeliveryPacking {
    /// 校验地址、明细、数量、包裹归属和确认前的覆盖关系。
    /// 草稿允许尚未登记物流；正式确认要求每项本次数量恰好分配到包裹。
    /// `source` 为服务端收件分配，`lines` 为真实发货行，`posting` 表示正式确认。
    /// 来源过期、跨地址、重复包裹、数量超额或物流未完整时拒绝。
    pub fn validate(
        &self,
        source: &DeliveryAddressSnapshot,
        lines: &[DeliveryLine],
        posting: bool,
    ) -> Result<()> {
        if self.source_version != source.source_version {
            return Err(Error::from(crate::error::messages::fulfillment::SOURCE_CHANGED));
        }
        let pending = source
            .destinations
            .iter()
            .filter(|row| row.pending_address)
            .map(|row| row.key.as_str())
            .collect::<HashSet<_>>();
        let shipping_address_count =
            self.dispatch.iter().filter(|row| !pending.contains(row.destination_key.as_str())).count();
        if shipping_address_count > MAX_PACKING_ADDRESSES {
            return Err(Error::from(crate::error::messages::fulfillment::SHIPMENT_SHIPPING_ADDRESS_INVALID));
        }
        if self.packages.len() > MAX_PACKING_PACKAGES {
            return Err(Error::from(crate::error::messages::fulfillment::SHIPMENT_INVALID));
        }
        if self.packages.iter().map(|row| row.items.len()).sum::<usize>() > MAX_PACKING_ITEM_LINKS {
            return Err(Error::from(crate::error::messages::fulfillment::PRODUCT_LINE_INVALID));
        }

        source.ensure_lines(lines)?;
        let allowed = source.quantities()?;
        let dispatched = dispatch_quantities(&self.dispatch, &allowed, &pending)?;
        if dispatched.len() != allowed.len() {
            return Err(Error::from(crate::error::messages::fulfillment::SHIPMENT_ADDRESS_INVALID));
        }

        if self
            .packages
            .iter()
            .any(|package| !source.destinations.iter().any(|row| row.key == package.destination_key))
        {
            return Err(Error::from(crate::error::messages::fulfillment::SHIPPING_ADDRESS_TASK_INVALID));
        }
        for destination in source.destinations.iter().filter(|row| row.pending_address) {
            if self.packages.iter().any(|row| row.destination_key == destination.key)
                || dispatched
                    .iter()
                    .any(|((key, _), quantity)| key == &destination.key && *quantity > Decimal::ZERO)
            {
                return Err(Error::from(crate::error::messages::fulfillment::ADDRESS_PRODUCT_DISALLOWED));
            }
        }

        let packed = package_quantities(&self.packages, &dispatched, posting)?;
        for (key, quantity) in &dispatched {
            if posting && packed.get(key).copied().unwrap_or_default() != *quantity {
                return Err(Error::from(crate::error::messages::fulfillment::PRODUCT_QUANTITY_REQUIRED));
            }
        }

        let totals = self.line_totals()?;
        if posting && !totals.values().any(|value| *value > Decimal::ZERO) {
            return Err(Error::from(crate::error::messages::fulfillment::SHIPMENT_QUANTITY_REQUIRED));
        }
        for (id, quantity) in totals {
            let line = lines
                .iter()
                .find(|line| line.base.id == id)
                .ok_or(crate::error::messages::fulfillment::LINE_SHIPMENT_OK_OR)?;
            if quantity > line.quantity.to_decimal() {
                return Err(Error::from(crate::error::messages::fulfillment::SHIPMENT_QUANTITY_EXCEEDED));
            }
        }
        Ok(())
    }

    /// 汇总本次各真实发货行数量，不依赖商品名称或列表序号。
    /// 发货行身份到数量的映射。
    /// 数量求和溢出时拒绝。
    pub fn line_totals(&self) -> Result<BTreeMap<String, Decimal>> {
        let mut totals = BTreeMap::new();
        for item in self.dispatch.iter().flat_map(|row| &row.items) {
            let total = totals.entry(item.delivery_line_id.clone()).or_insert(Decimal::ZERO);
            *total = total
                .checked_add(item.quantity.to_decimal())
                .ok_or(crate::error::messages::fulfillment::SHIPMENT_QUANTITY_OUT_OF_RANGE)?;
        }
        Ok(totals)
    }

    /// 为既有物流查询派生兼容的商品物流关系，包裹数量以 packing 为准。
    /// 已登记非空单号的去重物流关系。
    /// `lines` 为已核验的发货行。
    /// 来源明细缺失或物流字段非法时拒绝。
    pub fn tracking(&self, lines: &[DeliveryLine]) -> Result<Vec<DeliveryTrackingEntry>> {
        let mut entries = Vec::new();
        for package in &self.packages {
            if package.tracking_no.trim().is_empty() {
                continue;
            }
            for item in &package.items {
                let line = lines
                    .iter()
                    .find(|line| line.base.id == item.delivery_line_id)
                    .ok_or(crate::error::messages::fulfillment::LINE_NOT_FOUND)?;
                entries.push(DeliveryTrackingEntry {
                    sales_order_line_id: line.sales_order_line_id.clone(),
                    tracking_no: package.tracking_no.trim().into(),
                    carrier: Some(package.carrier.trim().into()),
                });
            }
        }

        Ok(DeliveryTrackingEntries::new(entries)?.into_entries())
    }
}

impl DeliveryAddressSnapshot {
    /// 比较地址分配与来源版本，忽略展示排序。
    /// 地址、商品数量及来源版本相同返回 true。
    /// `other` 为新计算的可信快照。
    pub fn same_arrangement(&self, other: &Self) -> bool {
        fn sorted(mut value: DeliveryAddressSnapshot) -> DeliveryAddressSnapshot {
            value.destinations.sort_by(|left, right| left.key.cmp(&right.key));
            for row in &mut value.destinations {
                row.items.sort_by(|left, right| left.delivery_line_id.cmp(&right.delivery_line_id));
            }
            value
        }

        sorted(self.clone()) == sorted(other.clone())
    }

    fn ensure_lines(&self, lines: &[DeliveryLine]) -> Result<()> {
        let mut totals = BTreeMap::new();
        let mut keys = HashSet::new();
        for destination in &self.destinations {
            if destination.key.is_empty() || !keys.insert(&destination.key) {
                return Err(Error::from(crate::error::messages::fulfillment::SHIPPING_ADDRESS_MISSING));
            }
            for item in &destination.items {
                let total = totals.entry(item.delivery_line_id.as_str()).or_insert(Decimal::ZERO);
                *total = total
                    .checked_add(item.quantity.to_decimal())
                    .ok_or(crate::error::messages::fulfillment::ADDRESS_QUANTITY_OUT_OF_RANGE)?;
            }
        }

        if totals.len() != lines.len()
            || lines.iter().any(|line| totals.get(line.base.id.as_str()) != Some(&line.quantity.to_decimal()))
        {
            return Err(Error::from(crate::error::messages::fulfillment::SHIPPING_ADDRESS_TASK_REQUIRED));
        }
        Ok(())
    }

    fn quantities(&self) -> Result<Quantities> {
        let mut values = BTreeMap::new();
        for destination in &self.destinations {
            for item in &destination.items {
                let key = (destination.key.clone(), item.delivery_line_id.clone());
                let total = values.entry(key).or_insert(Decimal::ZERO);
                *total = total
                    .checked_add(item.quantity.to_decimal())
                    .ok_or(crate::error::messages::fulfillment::ADDRESS_QUANTITY_OUT_OF_RANGE)?;
            }
        }
        Ok(values)
    }
}

fn dispatch_quantities(
    dispatch: &[DeliveryDispatch],
    allowed: &Quantities,
    pending: &HashSet<&str>,
) -> Result<Quantities> {
    let mut values = BTreeMap::new();
    let mut addresses = HashSet::new();
    for row in dispatch {
        if !addresses.insert(&row.destination_key)
            || (!pending.contains(row.destination_key.as_str())
                && row.items.len() > MAX_PACKING_ITEMS_PER_GROUP)
        {
            return Err(Error::from(crate::error::messages::fulfillment::SHIPPING_ADDRESS_ADDRESS_DUPLICATE));
        }
        for item in &row.items {
            let key = (row.destination_key.clone(), item.delivery_line_id.clone());
            let limit = allowed.get(&key).ok_or(crate::error::messages::fulfillment::SHIPMENT_LINE_OK_OR)?;
            let quantity = item.quantity.to_decimal();
            if quantity < Decimal::ZERO || quantity > *limit || values.insert(key, quantity).is_some() {
                return Err(Error::from(crate::error::messages::fulfillment::ADDRESS_SHIPMENT_DUPLICATE));
            }
        }
    }
    Ok(values)
}

fn package_quantities(
    packages: &[DeliveryPackage],
    dispatched: &Quantities,
    posting: bool,
) -> Result<Quantities> {
    let mut totals = BTreeMap::new();
    let mut ids = HashSet::new();
    let mut tracking = HashSet::new();
    for package in packages {
        if package.id.trim().is_empty() || package.id.len() > 128 || !ids.insert(&package.id) {
            return Err(Error::from(crate::error::messages::fulfillment::PACKAGE_ID_TRIM_INVALID));
        }

        let carrier = package.carrier.trim();
        let number = package.tracking_no.trim();
        if carrier.chars().count() > 64
            || number.chars().count() > 128
            || package.items.len() > MAX_PACKING_ITEMS_PER_GROUP
        {
            return Err(Error::from(crate::error::messages::fulfillment::PRODUCT_LINE_EXCEEDED));
        }
        if posting && (carrier.is_empty() || number.is_empty() || package.items.is_empty()) {
            return Err(Error::from(crate::error::messages::fulfillment::ORDER_NO_PRODUCT_INVALID));
        }
        if !number.is_empty() && !tracking.insert((carrier, number)) {
            return Err(Error::from(crate::error::messages::fulfillment::ADDRESS_DISALLOWED));
        }

        add_package_items(package, dispatched, &mut totals)?;
    }
    Ok(totals)
}

fn add_package_items(
    package: &DeliveryPackage,
    dispatched: &Quantities,
    totals: &mut Quantities,
) -> Result<()> {
    let mut seen = HashSet::new();
    for item in &package.items {
        let key = (package.destination_key.clone(), item.delivery_line_id.clone());
        let limit = dispatched
            .get(&key)
            .ok_or(crate::error::messages::fulfillment::PRODUCT_SHIPPING_ADDRESS_OK_OR)?;
        if !seen.insert(&item.delivery_line_id) || item.quantity.to_decimal() <= Decimal::ZERO {
            return Err(Error::from(crate::error::messages::fulfillment::PRODUCT_QUANTITY_DUPLICATE));
        }
        let total = totals.entry(key).or_insert(Decimal::ZERO);
        *total = total
            .checked_add(item.quantity.to_decimal())
            .ok_or(crate::error::messages::fulfillment::QUANTITY_SCOPE_OUT_OF_RANGE)?;
        if *total > *limit {
            return Err(Error::from(crate::error::messages::fulfillment::QUANTITY_ADDRESS_EXCEEDED));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use erp_core::ids::{DeliveryId, DeliveryLineId, PurchaseLineSalesAllocationId, SalesOrderLineId};

    use super::*;
    use crate::entity::fulfillment::{DeliveryLineData, DeliveryType};

    fn item(id: &str, qty: &str) -> PackingItem {
        PackingItem { delivery_line_id: id.into(), quantity: qty.parse().unwrap() }
    }
    pub(in crate::entity::fulfillment) fn fixture()
    -> (DeliveryAddressSnapshot, Vec<DeliveryLine>, DeliveryPacking) {
        let source = DeliveryAddressSnapshot {
            source_version: "sales:purchase".into(),
            destinations: vec![
                DeliveryDestination {
                    pending_address: false,
                    key: "a".into(),
                    recipient: "甲".into(),
                    phone: "13800000001".into(),
                    address: "地址甲".into(),
                    items: vec![item("l1", "2"), item("l2", "1")],
                },
                DeliveryDestination {
                    pending_address: false,
                    key: "b".into(),
                    recipient: "乙".into(),
                    phone: "13800000002".into(),
                    address: "地址乙".into(),
                    items: vec![item("l1", "3"), item("l2", "2")],
                },
            ],
        };

        let lines = [("l1", "5"), ("l2", "3")]
            .into_iter()
            .map(|(id, quantity)| {
                DeliveryLine::new(
                    DeliveryLineId::new(id),
                    DeliveryLineData {
                        delivery_id: DeliveryId::new("delivery"),
                        line_no: if id == "l1" { 1 } else { 2 },
                        sales_order_line_id: SalesOrderLineId::new(id),
                        quantity: quantity.parse().unwrap(),
                        stock_reservation_id: None,
                        purchase_line_sales_allocation_id: Some(PurchaseLineSalesAllocationId::new(id)),
                    },
                    DeliveryType::SupplierDirect,
                )
                .unwrap()
            })
            .collect();

        let packing = DeliveryPacking {
            source_version: source.source_version.clone(),
            dispatch: source
                .destinations
                .iter()
                .map(|row| DeliveryDispatch { destination_key: row.key.clone(), items: row.items.clone() })
                .collect(),
            packages: source
                .destinations
                .iter()
                .map(|row| DeliveryPackage {
                    id: row.key.clone(),
                    destination_key: row.key.clone(),
                    carrier: "顺丰".into(),
                    tracking_no: format!("SF{}", row.key),
                    items: row.items.clone(),
                })
                .collect(),
        };

        (source, lines, packing)
    }
    #[test]
    fn multi_address_multi_product_and_split_packages_conserve_quantity() {
        let (source, lines, mut packing) = fixture();
        packing.validate(&source, &lines, true).unwrap();

        packing.packages[1].items[0].quantity = "1".parse().unwrap();
        packing.packages.push(DeliveryPackage {
            id: "third".into(),
            destination_key: "b".into(),
            carrier: "中通".into(),
            tracking_no: "ZT3".into(),
            items: vec![item("l1", "2")],
        });
        packing.validate(&source, &lines, true).unwrap();
        assert_eq!(packing.line_totals().unwrap()["l1"], Decimal::from(5));
        assert_eq!(packing.tracking(&lines).unwrap().len(), 5);
    }
    #[test]
    fn draft_can_be_incomplete_but_confirmation_requires_exact_coverage() {
        let (source, lines, mut packing) = fixture();
        packing.packages.clear();
        packing.validate(&source, &lines, false).unwrap();
        assert!(packing.validate(&source, &lines, true).is_err());

        packing.dispatch[1].items.iter_mut().for_each(|row| row.quantity = "0".parse().unwrap());
        packing.packages.push(DeliveryPackage {
            id: "first".into(),
            destination_key: "a".into(),
            carrier: "顺丰".into(),
            tracking_no: "SF1".into(),
            items: source.destinations[0].items.clone(),
        });
        packing.validate(&source, &lines, true).unwrap();
        assert_eq!(packing.line_totals().unwrap()["l1"], Decimal::from(2));
    }
    #[test]
    fn rejects_cross_address_duplicates_stale_source_and_overallocation() {
        let (source, lines, packing) = fixture();

        let mut invalid = packing.clone();
        invalid.packages[0].destination_key = "missing".into();
        assert!(invalid.validate(&source, &lines, false).is_err());

        let mut invalid = packing.clone();
        invalid.packages[1].tracking_no = invalid.packages[0].tracking_no.clone();
        assert!(invalid.validate(&source, &lines, true).is_err());

        let mut invalid = packing.clone();
        invalid.packages[1].id = invalid.packages[0].id.clone();
        assert!(invalid.validate(&source, &lines, false).is_err());

        let mut invalid = packing.clone();
        invalid.source_version = "outdated".into();
        assert!(invalid.validate(&source, &lines, false).is_err());

        for value in ["-1", "6"] {
            let mut invalid = packing.clone();
            invalid.dispatch[0].items[0].quantity = value.parse().unwrap();
            assert!(invalid.validate(&source, &lines, false).is_err());
        }

        let mut invalid = packing.clone();
        invalid.packages[0].items.push(item("l1", "1"));
        assert!(invalid.validate(&source, &lines, false).is_err());
    }
    #[test]
    fn snapshots_never_log_recipient_phone_or_address() {
        let (source, _, _) = fixture();
        let debug = format!("{source:?}");
        for secret in ["13800000001", "地址甲", "recipient"] {
            assert!(!debug.contains(secret));
        }
    }

    #[test]
    fn supports_over_one_hundred_items_with_mixed_split_and_merge() {
        let items: Vec<PackingItem> = (1..=150).map(|idx| item(&format!("line-{idx}"), "4")).collect();
        let lines: Vec<DeliveryLine> = (1..=150)
            .map(|idx| {
                DeliveryLine::new(
                    DeliveryLineId::new(format!("line-{idx}")),
                    DeliveryLineData {
                        delivery_id: DeliveryId::new("delivery-bulk"),
                        line_no: idx as u32,
                        sales_order_line_id: SalesOrderLineId::new(format!("so-{idx}")),
                        quantity: "4".parse().unwrap(),
                        stock_reservation_id: None,
                        purchase_line_sales_allocation_id: Some(PurchaseLineSalesAllocationId::new(format!(
                            "alloc-{idx}"
                        ))),
                    },
                    DeliveryType::SupplierDirect,
                )
                .unwrap()
            })
            .collect();
        let source = DeliveryAddressSnapshot {
            source_version: "v-bulk".into(),
            destinations: vec![DeliveryDestination {
                key: "dest-1".into(),
                recipient: "收件人".into(),
                phone: "13800138000".into(),
                address: "上海市浦东新区".into(),
                items: items.clone(),
                pending_address: false,
            }],
        };

        // 第1个商品拆成2个包裹，第2..150个商品合并进1个包裹（总关联明细 151 > 100）。
        let mut merged_items = vec![item("line-1", "1")];
        merged_items.extend(items[1..].iter().cloned());
        let packing = DeliveryPacking {
            source_version: "v-bulk".into(),
            dispatch: vec![DeliveryDispatch { destination_key: "dest-1".into(), items }],
            packages: vec![
                DeliveryPackage {
                    id: "pkg-split".into(),
                    destination_key: "dest-1".into(),
                    carrier: "顺丰速运".into(),
                    tracking_no: "SF-BULK-1".into(),
                    items: vec![item("line-1", "3")],
                },
                DeliveryPackage {
                    id: "pkg-merged".into(),
                    destination_key: "dest-1".into(),
                    carrier: "顺丰速运".into(),
                    tracking_no: "SF-BULK-2".into(),
                    items: merged_items,
                },
            ],
        };

        packing.validate(&source, &lines, true).unwrap();
        assert_eq!(packing.tracking(&lines).unwrap().len(), 151);

        let mut too_many_packages = packing.clone();
        too_many_packages.packages = (0..=MAX_PACKING_PACKAGES)
            .map(|idx| DeliveryPackage {
                id: format!("pkg-{idx}"),
                destination_key: "dest-1".into(),
                carrier: "顺丰速运".into(),
                tracking_no: format!("SF-{idx}"),
                items: vec![item("line-1", "1")],
            })
            .collect();
        assert!(too_many_packages.validate(&source, &lines, false).is_err());
    }

    #[test]
    fn supports_one_hundred_addresses_with_five_items_each() {
        let mut lines = Vec::with_capacity(500);
        let mut destinations = Vec::with_capacity(100);
        let mut dispatch = Vec::with_capacity(100);
        let mut merged_packages = Vec::with_capacity(100);
        let mut split_packages = Vec::with_capacity(550);

        for addr_idx in 1..=100usize {
            let dest_key = format!("dest-{addr_idx}");
            let mut dest_items = Vec::with_capacity(5);
            for item_idx in 1..=5usize {
                let line_no = (addr_idx - 1) * 5 + item_idx;
                let line_id = format!("line-{line_no}");
                lines.push(
                    DeliveryLine::new(
                        DeliveryLineId::new(line_id.clone()),
                        DeliveryLineData {
                            delivery_id: DeliveryId::new("delivery-100x5"),
                            line_no: line_no as u32,
                            sales_order_line_id: SalesOrderLineId::new(format!("so-{line_no}")),
                            quantity: "2".parse().unwrap(),
                            stock_reservation_id: None,
                            purchase_line_sales_allocation_id: Some(PurchaseLineSalesAllocationId::new(
                                format!("alloc-{line_no}"),
                            )),
                        },
                        DeliveryType::SupplierDirect,
                    )
                    .unwrap(),
                );
                dest_items.push(item(&line_id, "2"));

                if addr_idx <= 50 && item_idx == 1 {
                    for part in 1..=2 {
                        split_packages.push(DeliveryPackage {
                            id: format!("pkg-split-{line_no}-{part}"),
                            destination_key: dest_key.clone(),
                            carrier: "顺丰速运".into(),
                            tracking_no: format!("SF-SPLIT-{line_no}-{part}"),
                            items: vec![item(&line_id, "1")],
                        });
                    }
                } else {
                    split_packages.push(DeliveryPackage {
                        id: format!("pkg-split-{line_no}"),
                        destination_key: dest_key.clone(),
                        carrier: "顺丰速运".into(),
                        tracking_no: format!("SF-SPLIT-{line_no}"),
                        items: vec![item(&line_id, "2")],
                    });
                }
            }

            destinations.push(DeliveryDestination {
                key: dest_key.clone(),
                recipient: format!("收件人{addr_idx}"),
                phone: format!("1380013{addr_idx:04}"),
                address: format!("测试地址{addr_idx}"),
                items: dest_items.clone(),
                pending_address: false,
            });
            dispatch.push(DeliveryDispatch { destination_key: dest_key.clone(), items: dest_items.clone() });
            merged_packages.push(DeliveryPackage {
                id: format!("pkg-merged-{addr_idx}"),
                destination_key: dest_key,
                carrier: "顺丰速运".into(),
                tracking_no: format!("SF-MERGED-{addr_idx}"),
                items: dest_items,
            });
        }

        let source = DeliveryAddressSnapshot { source_version: "v-100x5".into(), destinations };
        let merged_packing = DeliveryPacking {
            source_version: "v-100x5".into(),
            dispatch: dispatch.clone(),
            packages: merged_packages,
        };
        assert_eq!(merged_packing.packages.len(), 100);
        merged_packing.validate(&source, &lines, true).unwrap();
        assert_eq!(merged_packing.tracking(&lines).unwrap().len(), 500);

        let split_packing =
            DeliveryPacking { source_version: "v-100x5".into(), dispatch, packages: split_packages };
        assert_eq!(split_packing.packages.len(), 550);
        split_packing.validate(&source, &lines, true).unwrap();
        assert_eq!(split_packing.tracking(&lines).unwrap().len(), 550);

        let mut too_many_packages = merged_packing;
        too_many_packages.packages = (0..=MAX_PACKING_PACKAGES)
            .map(|idx| DeliveryPackage {
                id: format!("pkg-over-{idx}"),
                destination_key: "dest-1".into(),
                carrier: "顺丰速运".into(),
                tracking_no: format!("SF-OVER-{idx}"),
                items: vec![item("line-1", "1")],
            })
            .collect();
        assert!(too_many_packages.validate(&source, &lines, false).is_err());
    }
}
