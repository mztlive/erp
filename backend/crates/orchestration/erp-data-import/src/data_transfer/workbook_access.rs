use std::collections::BTreeMap;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_support::FileAssetExt;
use persistence_core::ReadExecutor;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::workbook::{PoolExportMode, parse_pool_export_mode};
use super::{BusinessTransfers, TransferKind};
use crate::Result;

impl BusinessTransfers {
    pub(super) async fn pool_source(&self, input: &Value, actor: &AuditActor) -> Result<Vec<Value>> {
        let mut rows = self.collect(TransferKind::ProductPoolExcel, &input["query"], actor).await?;
        if let Some(ids) = input["selected_ids"].as_array() {
            rows.retain(|row| ids.contains(&row["sku_id"]));
            if rows.len() != ids.len() {
                return Err(crate::errors::messages::data_transfer::pool_source_product_conflict());
            }
        }
        if rows.is_empty() || rows.len() > 2000 {
            return Err(crate::errors::messages::data_transfer::selection_product_invalid());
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
