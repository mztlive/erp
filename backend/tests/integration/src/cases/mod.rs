//! 已接入的模块级 API 集成测试注册汇总。

pub mod access_control;

use std::sync::LazyLock;

use crate::spec::RegisteredCase;

pub static ALL_REGISTERED: LazyLock<Vec<RegisteredCase>> = LazyLock::new(|| {
    let mut cases = Vec::new();
    cases.extend(access_control::cases());
    cases
});
