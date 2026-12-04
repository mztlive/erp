//! 在调用方快照内批量读取销售当前供给目标和采购引用的历史销售行。
use std::collections::{HashMap, HashSet};

use erp_core::ids::{SalesOrderLineId, SalesOrderRevisionId, SalesOrderRevisionLineId, SkuId};
use mongodb::Database;
use persistence_core::{Executor, Result};

use crate::entity::sales_order::{
    LineType, SalesOrderGoodsServiceLineRevision, SalesOrderRevision, SalesOrderRevisionLine,
};
use crate::repository::SalesOrderExt;
use crate::repository::prelude::*;

pub struct SourcingRevision {
    pub revision: SalesOrderRevision,
    pub lines: Vec<SalesOrderRevisionLine>,
    pub goods: Vec<SalesOrderGoodsServiceLineRevision>,
}

impl SourcingRevision {
    pub fn sku_ids(&self) -> Vec<SkuId> {
        self.goods.iter().map(|row| row.sku_id.clone()).collect()
    }

    pub fn goods_line_ids(&self) -> Vec<SalesOrderLineId> {
        self.lines
            .iter()
            .filter(|row| row.line_type == LineType::GoodsService)
            .map(|row| row.sales_order_line_id.clone())
            .collect()
    }
}

/// 沿销售当前版本读取全部公共行和对应的商品子行。
pub async fn sourcing_revision(
    db: &Database,
    id: &SalesOrderRevisionId,
    executor: &mut dyn Executor,
) -> Result<Option<SourcingRevision>> {
    let Some(revision) = db.sales_order_revisions().find_by_id(id.as_ref(), executor).await? else {
        return Ok(None);
    };
    let lines = db
        .sales_order_revision_lines()
        .list_lines_by_revision(&SalesOrderRevisionId::new(&revision.base.id), executor)
        .await?;
    let ids = lines
        .iter()
        .filter(|line| line.line_type == LineType::GoodsService)
        .map(|line| SalesOrderRevisionLineId::new(&line.base.id))
        .collect::<Vec<_>>();
    let goods =
        db.sales_order_goods_service_line_revisions().list_by_revision_line_ids(&ids, executor).await?;
    Ok(Some(SourcingRevision { revision, lines, goods }))
}

/// 批量按版本关联非删除的销售商品行和子行，排除当前修订。
pub async fn historical_goods(
    db: &Database,
    current_revision_id: &str,
    revision_ids: impl IntoIterator<Item = String>,
    executor: &mut dyn Executor,
) -> Result<Vec<(SalesOrderRevisionLine, SalesOrderGoodsServiceLineRevision)>> {
    let revisions = revision_ids
        .into_iter()
        .filter(|id| id != current_revision_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .map(SalesOrderRevisionId::new)
        .collect::<Vec<_>>();
    if revisions.is_empty() {
        return Ok(Vec::new());
    }

    let lines = db
        .sales_order_revision_lines()
        .list_lines_by_revisions(&revisions, executor)
        .await?
        .into_iter()
        .filter(|line| line.base.deleted_at == 0 && line.line_type == LineType::GoodsService)
        .collect::<Vec<_>>();
    let line_ids = lines.iter().map(|line| SalesOrderRevisionLineId::new(&line.base.id)).collect::<Vec<_>>();
    let mut goods = db
        .sales_order_goods_service_line_revisions()
        .list_by_revision_line_ids(&line_ids, executor)
        .await?
        .into_iter()
        .filter(|goods| goods.base.deleted_at == 0)
        .map(|goods| (goods.revision_line_id.to_string(), goods))
        .collect::<HashMap<_, _>>();

    Ok(lines
        .into_iter()
        .filter_map(|line| {
            let details = goods.remove(&line.base.id)?;
            Some((line, details))
        })
        .collect())
}
