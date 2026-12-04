//! 退货、退款与冲正的详情和分页读模型。
//!
//! 下游直接依赖本 crate。审批运行时、财务过账和履约执行仍使用 `erp-read-models` 里的三个窄查询，
//! 因此修改销售退货叶子不会重编那条编排链。

pub use erp_read_models::{Error, Result};

pub mod returns_center;
