//! 组合根按固定顺序登记 CLI 管理员命令所需领域索引，索引定义仍由领域唯一拥有。

// 管理员命令装配服务前，按固定顺序调用身份与审计领域的索引入口，幂等登记命名索引。
// 已有数据违反唯一约束或 MongoDB 拒绝建索引时，中止命令。
pub(crate) async fn ensure_indexes(db: &mongodb::Database) -> persistence_core::Result<()> {
    erp_identity::indexes::ensure_accounts_and_roles(db).await?;
    erp_audit::indexes::ensure(db).await?;
    erp_identity::indexes::ensure_authorization(db).await?;
    Ok(())
}
