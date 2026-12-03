use std::collections::{BTreeMap, BTreeSet, HashSet};

use application_core::AuditActor;
use erp_catalog::service::catalog::MAX_POOL_EXPORT_SKUS;
use erp_core::common::time::Instant;
use erp_support::FileAssetExt;
use persistence_core::ReadExecutor;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::workbook::{PoolExportMode, parse_pool_export_mode};
use super::{BusinessTransfers, TransferKind};
use crate::Result;
use crate::errors::messages::data_transfer as messages;

pub(super) fn pool_export_query(input: &Value) -> Result<(Value, Option<BTreeSet<&str>>)> {
    let mut query = match &input["query"] {
        Value::Null => json!({}),
        value @ Value::Object(_) => value.clone(),
        _ => return Err(messages::task_query_invalid()),
    };
    if input["selected_ids"].is_null() {
        return Ok((query, None));
    }
    let selection = input["selected_ids"]
        .as_array()
        .filter(|rows| (1..=MAX_POOL_EXPORT_SKUS).contains(&rows.len()))
        .ok_or_else(messages::selection_product_invalid)?;
    let ids = selection
        .iter()
        .map(|id| id.as_str().filter(|id| !id.is_empty() && id.trim() == *id && !id.contains(',')))
        .collect::<Option<BTreeSet<_>>>()
        .filter(|ids| ids.len() == selection.len())
        .ok_or_else(messages::selection_product_invalid)?;

    if !query["sku_ids"].is_null() {
        let existing = query["sku_ids"]
            .as_str()
            .ok_or_else(messages::task_query_invalid)?
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .collect::<HashSet<_>>();
        if !existing.is_empty() && ids.iter().any(|id| !existing.contains(id)) {
            return Err(messages::pool_source_product_conflict());
        }
    }
    query["sku_ids"] = json!(ids.iter().copied().collect::<Vec<_>>().join(","));
    Ok((query, Some(ids)))
}

impl BusinessTransfers {
    pub(super) async fn pool_source(&self, input: &Value, actor: &AuditActor) -> Result<Vec<Value>> {
        let (query, selected) = pool_export_query(input)?;
        let (rows, _) = self
            .collect_export(TransferKind::ProductPoolExcel, &query, actor, MAX_POOL_EXPORT_SKUS as u64)
            .await?;
        if selected.is_some_and(|ids| {
            rows.len() != ids.len()
                || rows.iter().any(|row| !row["sku_id"].as_str().is_some_and(|id| ids.contains(id)))
        }) {
            return Err(messages::pool_source_product_conflict());
        }
        if rows.is_empty() {
            return Err(messages::selection_product_invalid());
        }
        Ok(rows)
    }
    pub(super) async fn pool_authorization(&self, mode: PoolExportMode, rows: &[Value]) -> Result<Value> {
        self.workbook_evidence("pool", &json!({"mode": mode.as_str(), "rows": rows}), rows).await
    }

    pub(super) async fn workbook_authorization(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
    ) -> Result<Value> {
        if kind == TransferKind::ProductPoolExcel {
            let mode = parse_pool_export_mode(input)?;
            let rows = self.pool_source(input, actor).await?;
            return self.pool_authorization(mode, &rows).await;
        }
        let source = self.quote_source(input, actor).await?;
        let products = source["products"]
            .as_array()
            .ok_or_else(crate::errors::messages::data_transfer::product_missing)?;
        self.workbook_evidence("source", &source, products).await
    }
    pub(super) async fn workbook_evidence(&self, key: &str, source: &Value, rows: &[Value]) -> Result<Value> {
        let mut images = BTreeMap::new();
        for id in rows.iter().filter_map(|r| r["main_image_asset_id"].as_str()) {
            if images.contains_key(id) {
                continue;
            }
            let asset = self
                .db
                .file_assets()
                .find_by_id(id, &mut ReadExecutor::default())
                .await?
                .ok_or_else(crate::errors::messages::data_transfer::product_image_not_found)?;
            if asset.destroyed_at.is_some() || asset.expires_at.is_some_and(|at| at <= Instant::now()) {
                return Err(crate::errors::messages::data_transfer::product_image_conflict());
            }
            images.insert(id.to_owned(), json!({"version":asset.base.version,"hash":asset.content_hmac}));
        }

        let signature = json!({key:source,"images":images});
        let hash = hex::encode(Sha256::digest(
            serde_json::to_vec(&signature)
                .map_err(|_| crate::errors::messages::data_transfer::export_generate_failed())?,
        ));
        Ok(json!({"content_hash":hash}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_export_limits_reads_to_the_exact_selection() {
        let input = json!({"query": {"q":"礼盒", "sku_ids":"b,a,c"}, "selected_ids":["b","a"]});
        let (query, ids) = pool_export_query(&input).unwrap();
        assert_eq!(query["q"], "礼盒");
        assert_eq!(query["sku_ids"], "a,b");
        assert_eq!(ids.unwrap(), BTreeSet::from(["a", "b"]));
        assert!(pool_export_query(&json!({"query": {"sku_ids":"b"}, "selected_ids":["a"]})).is_err());
        assert!(pool_export_query(&json!({"selected_ids":["a","a"]})).is_err());
        assert!(pool_export_query(&json!({"selected_ids":["a,b"]})).is_err());
    }

    #[test]
    fn pool_export_rejects_oversized_selection_before_querying() {
        let mut ids: Vec<_> = (0..MAX_POOL_EXPORT_SKUS).map(|i| format!("sku-{i}")).collect();
        assert!(pool_export_query(&json!({"selected_ids":&ids})).is_ok());
        ids.push("too-many".into());
        assert!(pool_export_query(&json!({"selected_ids":ids})).is_err());
    }
}
