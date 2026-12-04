//! 销售草稿续编补齐与审批一致的锁定版本价格。

use erp_catalog::repository::catalog::sku_reference_prices;
use erp_sales::dto::sales_order::WorkingCopyView;
use erp_sales::service::sales_order::prices::{apply_reference_prices, sku_revision_ids};
use persistence_core::Executor;

use super::SalesOrderReadService;
use crate::Result;

impl SalesOrderReadService {
    // 组装销售草稿锁定参考价时，为已授权草稿补齐锁定版本价格，不覆盖单据金额。
    //
    // 调用参数：
    // `view` 为已读取的工作副本。
    //
    // 原地补齐参考价和原采购供给价。
    //
    // 批量读取失败时返回错误。
    pub(super) async fn enrich_working_copy_prices(
        &self,
        view: &mut WorkingCopyView,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let prices = sku_reference_prices(&self.db, &sku_revision_ids(&view.lines), executor).await?;
        apply_reference_prices(&mut view.lines, &prices)?;
        Ok(())
    }
}
