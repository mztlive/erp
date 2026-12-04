//! 询价来源独立集合；销售主表无来源的历史数据保持原行为。
use mongodb::Database;
use persistence_core::Repository;

use crate::entity::sales_order::inquiry_source::SalesOrderInquirySource;

/// 销售询价来源集合名称。
pub const SALES_INQUIRY_SOURCES: &str = "sales_order_inquiry_sources";

/// 读取本域询价来源仓储，ID 为销售单稳定身份。
/// 返回沿用调用方执行器的仓储。
///
/// 输入约定：`db` 为本域数据库。
pub fn inquiry_sources(db: &Database) -> Repository<'_, SalesOrderInquirySource> {
    Repository::new(db, SALES_INQUIRY_SOURCES)
}

// 组装销售历史价格对比时，按已授权销售单读取其保存的询价来源。
//
// 调用参数：
// `db`、已授权销售单 `ids` 与调用方的 `executor`。
//
// 返回这些销售单的已保存来源，空输入不发查询。
//
// 数据库读取或反序列化失败时返回错误。
pub(crate) async fn inquiry_sources_by_orders(
    db: &Database,
    ids: &[String],
    executor: &mut dyn persistence_core::Executor,
) -> persistence_core::Result<Vec<SalesOrderInquirySource>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    inquiry_sources(db).find_many(mongodb::bson::doc! { "id": { "$in": ids } }, executor).await
}
