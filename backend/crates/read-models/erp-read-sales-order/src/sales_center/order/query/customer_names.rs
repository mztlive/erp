//! 当前页销售单客户名称批量解析。
use erp_read_sales::sales_center::customers::customer_names_batch;
use persistence_core::Executor;

use super::{SalesOrderReadService, SalesOrderView};
use crate::Result;

impl SalesOrderReadService {
    // 组装销售列表客户名称时，批量补齐当前页客户名称，不改变列表成员与顺序。
    //
    // 调用参数：
    // * `items` - 已完成授权分页的销售单视图
    // * `executor` - 原授权事务执行器。
    //
    // 原地填写客户名称；缺失客户或主体资料时名称为空。
    //
    // 客户或主体仓储查询失败时返回错误。
    pub(super) async fn fill_customer_names(
        &self,
        items: &mut [SalesOrderView],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = items.iter().map(|item| item.customer_id.clone()).collect::<Vec<_>>();
        let names = customer_names_batch(&self.db, &ids, executor).await?;
        for item in items {
            item.customer_name = names.get(&item.customer_id).cloned();
        }
        Ok(())
    }
}
