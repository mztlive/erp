//! 商品回调领取与逐规格检查点；保存事实后才能推进。
use erp_core::common::time::Instant;
use serde::{Deserialize, Serialize};

use super::{SupplierCallbackReceipt, SupplierRefreshHint};
use crate::Result;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogCallbackProgress {
    pub hint_index: usize,
    pub after_id: Option<String>,
}

impl SupplierCallbackReceipt {
    /// 校验目录消费者可处理的路由与提示，禁止误收订单。
    ///
    /// 全部提示与目录路由一致时成功。混合、未知或损坏的提示拒绝处理。
    pub fn ensure_catalog(&self) -> Result<()> {
        if self.route_kind == "catalog" {
            return self.ensure_generic_catalog();
        }
        let topic = match self.route_kind.as_str() {
            "status" => "availability",
            "product" => "product",
            "cities" => "region",
            "price" => "price",
            _ => return Err(crate::error::messages::supplier_callback::product_catalog_unavailable()),
        };

        if self.refresh_hints.is_empty()
            || self.catalog_progress.hint_index > self.refresh_hints.len()
            || self.refresh_hints.iter().any(|hint| {
                hint.topic != topic
                    || !match self.route_kind.as_str() {
                        "price" => hint.target_kind == "sku" && hint.product_id.is_some(),
                        "product" => hint.target_kind == "product",
                        _ => matches!(hint.target_kind.as_str(), "product" | "brand"),
                    }
            })
        {
            return Err(crate::error::messages::supplier_callback::product_catalog_mismatch());
        }
        Ok(())
    }

    fn ensure_generic_catalog(&self) -> Result<()> {
        if self.refresh_hints.is_empty()
            || self.catalog_progress.hint_index > self.refresh_hints.len()
            || self.refresh_hints.iter().any(|hint| {
                !matches!(hint.topic.as_str(), "product" | "availability" | "price" | "region")
                    || !matches!(hint.target_kind.as_str(), "brand" | "product" | "sku")
                    || (hint.target_kind == "sku" && hint.product_id.is_none())
            })
        {
            return Err(crate::error::messages::supplier_callback::product_catalog_mismatch());
        }
        Ok(())
    }

    /// 后台消费者处理商品回调前尝试领取到期记录，将下一次处理时间推迟五分钟作为可恢复租约。
    /// 已完成或租约未到期返回 `false`；路由或检查点不合法时拒绝。
    pub fn claim_catalog(&mut self, now: Instant) -> Result<bool> {
        self.ensure_catalog()?;
        if self.status != "received" || self.next_attempt_at.is_some_and(|at| at > now) {
            return Ok(false);
        }
        self.next_attempt_at = Some(Instant::from_unix_secs(now.unix_secs().saturating_add(300)));
        Ok(true)
    }

    /// 取得当前尚未完成的目录提示。
    ///
    /// 全部完成返回 None。路由或检查点不一致时拒绝。
    pub fn catalog_hint(&self) -> Result<Option<&SupplierRefreshHint>> {
        self.ensure_catalog()?;
        Ok(self.refresh_hints.get(self.catalog_progress.hint_index))
    }

    /// 每个目录规格已完成应用后推进检查点，记录已应用目录主键；单 SKU 提示同时进入下一条。
    /// 拒绝空主键、游标倒退、提示已完成或调用模式与提示类型不符。
    pub fn advance_catalog(&mut self, id: &str, single: bool) -> Result<()> {
        let hint = self
            .catalog_hint()?
            .ok_or_else(crate::error::messages::supplier_callback::product_handle_conflict)?;
        if id.is_empty()
            || single != (hint.target_kind == "sku")
            || self.catalog_progress.after_id.as_deref().is_some_and(|after| id <= after)
        {
            return Err(crate::error::messages::supplier_callback::product_catalog_duplicate());
        }

        self.catalog_progress.after_id = Some(id.into());
        if single {
            self.finish_catalog_hint()?;
        }
        Ok(())
    }

    /// 只有调用方已确认分组没有剩余规格且至少应用过一项时，才结束当前目录提示并清空游标。
    /// 未建立目录基线或提示已结束时拒绝，不能将空分组记作处理成功。
    pub fn finish_catalog_hint(&mut self) -> Result<()> {
        if self.catalog_hint()?.is_none() || self.catalog_progress.after_id.is_none() {
            return Err(crate::error::messages::supplier_callback::product_catalog_missing());
        }
        self.catalog_progress.hint_index += 1;
        self.catalog_progress.after_id = None;
        Ok(())
    }

    /// 一个有界目录处理批次结束时清理历史处理错误；全部提示完成才写入应用完成时间及 `applied` 状态。
    /// 尚有提示时将下一次处理时间设为当前时刻，供下一批继续；路由或检查点异常时拒绝。
    pub fn settle_catalog(&mut self, now: Instant) -> Result<bool> {
        let complete = self.catalog_hint()?.is_none();
        self.processing_error = None;
        self.next_attempt_at = if complete { None } else { Some(now) };
        if complete {
            self.status = "applied".into();
            self.processed_at = Some(now);
        }
        Ok(complete)
    }
}

#[cfg(test)]
mod tests {
    use erp_core::ids::SupplierApiConnectionId;

    use super::*;

    fn receipt(route: &str, topic: &str, kind: &str) -> SupplierCallbackReceipt {
        SupplierCallbackReceipt::received(
            "receipt".into(),
            SupplierApiConnectionId::new("connection"),
            Instant::from_unix_secs(1),
            route.into(),
            "cipher".into(),
            vec![SupplierRefreshHint {
                topic: topic.into(),
                target_kind: kind.into(),
                object_id: "target".into(),
                product_id: Some("product".into()),
                funds_transaction_id: None,
            }],
        )
        .unwrap()
    }

    #[test]
    fn catalog_callbacks_complete_only_after_all_persisted_targets_and_preserve_evidence() {
        for (route, topic, kind) in [
            ("status", "availability", "brand"),
            ("product", "product", "product"),
            ("cities", "region", "product"),
            ("price", "price", "sku"),
        ] {
            let mut value = receipt(route, topic, kind);
            assert!(value.claim_catalog(Instant::from_unix_secs(10)).unwrap());
            assert!(!value.claim_catalog(Instant::from_unix_secs(11)).unwrap());
            assert!(value.finish_catalog_hint().is_err());
            assert!(!value.settle_catalog(Instant::from_unix_secs(12)).unwrap());
            assert_eq!(value.status, "received");

            value.advance_catalog("catalog-1", kind == "sku").unwrap();
            if kind != "sku" {
                value.finish_catalog_hint().unwrap();
            }

            value.processing_error = Some("previous failure".into());
            assert!(value.settle_catalog(Instant::from_unix_secs(20)).unwrap());
            assert_eq!(value.status, "applied");
            assert_eq!(value.body_encrypted, "cipher");
            assert_eq!(value.processing_error, None);
            assert_eq!(value.next_attempt_at, None);
            assert!(!value.claim_catalog(Instant::from_unix_secs(999)).unwrap());
        }
    }

    #[test]
    fn large_brand_resumes_after_restart_and_rejects_duplicate_or_backward_progress() {
        let mut value = receipt("status", "availability", "brand");
        assert!(value.claim_catalog(Instant::from_unix_secs(10)).unwrap());
        for n in 0..120 {
            value.advance_catalog(&format!("catalog-{n:04}"), false).unwrap();
        }

        let wire = serde_json::to_value(&value).unwrap();
        let mut restored: SupplierCallbackReceipt = serde_json::from_value(wire).unwrap();
        assert_eq!(restored.catalog_progress.after_id.as_deref(), Some("catalog-0119"));
        assert!(restored.advance_catalog("catalog-0119", false).is_err());
        assert!(restored.advance_catalog("catalog-0001", false).is_err());

        assert!(!restored.claim_catalog(Instant::from_unix_secs(309)).unwrap());
        assert!(restored.claim_catalog(Instant::from_unix_secs(310)).unwrap());
        restored.advance_catalog("catalog-0120", false).unwrap();
        restored.finish_catalog_hint().unwrap();
        assert!(restored.settle_catalog(Instant::from_unix_secs(311)).unwrap());
    }

    #[test]
    fn old_records_start_at_first_hint_and_order_or_mixed_routes_are_rejected() {
        let mut wire = serde_json::to_value(receipt("price", "price", "sku")).unwrap();
        wire.as_object_mut().unwrap().remove("catalog_progress");
        let restored: SupplierCallbackReceipt = serde_json::from_value(wire).unwrap();
        assert_eq!(restored.catalog_progress, CatalogCallbackProgress::default());

        let order = receipt("order", "order", "merchant_order");
        assert!(order.ensure_catalog().is_err());
        let mut mixed = receipt("status", "availability", "brand");
        mixed.refresh_hints.push(order.refresh_hints[0].clone());
        assert!(mixed.ensure_catalog().is_err());
        let mut wrong = receipt("cities", "region", "product");
        wrong.catalog_progress.hint_index = 2;
        assert!(wrong.catalog_hint().is_err());
    }

    #[test]
    fn generic_catalog_routes_allow_mixed_catalog_topics_but_never_orders() {
        let mut value = receipt("catalog", "product", "sku");
        value.refresh_hints.push(receipt("price", "price", "sku").refresh_hints.remove(0));
        value.claim_catalog(Instant::from_unix_secs(1)).unwrap();
        value.advance_catalog("a", true).unwrap();
        assert!(!value.settle_catalog(Instant::from_unix_secs(2)).unwrap());
        value.advance_catalog("b", true).unwrap();
        assert!(value.settle_catalog(Instant::from_unix_secs(3)).unwrap());

        let mut mixed = receipt("catalog", "product", "sku");
        mixed.refresh_hints.push(receipt("order", "order", "merchant_order").refresh_hints.remove(0));
        assert!(mixed.ensure_catalog().is_err());
    }

    #[test]
    fn price_batch_does_not_finish_after_first_sku() {
        let mut value = receipt("price", "price", "sku");
        value.refresh_hints.push(value.refresh_hints[0].clone());

        value.advance_catalog("sku-1", true).unwrap();
        assert!(!value.settle_catalog(Instant::from_unix_secs(3)).unwrap());
        assert_eq!(value.catalog_progress.hint_index, 1);

        value.advance_catalog("sku-2", true).unwrap();
        assert!(value.settle_catalog(Instant::from_unix_secs(4)).unwrap());
    }
}
