//! 责任队列列表与单条详情查询。

/// Cross-domain workbench query service.
///
/// 查询入口使用固定 Future 类型，授权实现和内部查询状态机不进入调用方的类型。
#[derive(Clone)]
pub struct WorkbenchReadService {
    /// MongoDB handle used for work-item and brief reads.
    pub db: mongodb::Database,
}

impl WorkbenchReadService {
    /// 初始化工作台读模型，供责任队列使用。
    ///
    /// # 返回
    /// 返回绑定当前授权源的工作台读模型。
    pub fn new(db: mongodb::Database) -> Self {
        Self { db }
    }
}
