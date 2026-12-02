//! 链接生命周期命令：版本竞争与幂等结果共同提交。
use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::ids::SalesSelectionBookletId;
use erp_permissions::sales_selection;
use persistence_core::{Executor, Transactional};

use super::{IdempotencyStoreInput, SalesSelectionService};
use crate::dto::sales_selection::{SalesSelectionBookletView, SalesSelectionCommandRequest};
use crate::entity::sales_selection::{
    IdempotencyOperation, LinkTokenCrypto, normalize_idempotency_key, request_hash,
};
use crate::repository::SalesSelectionExt;
use crate::{Error, Result};

impl SalesSelectionService {
    // 更换、关闭、撤销和作废的共同原子入口。
    // 返回提交后的选品册详情；同键同请求返回已保存的结果。
    // 异载荷重试、旧版本、非法状态、更换链接缺少密钥或任一步写入失败时整次拒绝。
    //
    // 输入约定：
    // - `id`：选品册身份。
    // - `req`：含期望版本和幂等键的命令。
    // - `actor`：操作人，同时作为幂等作用域。
    // - `operation`：链接命令种类；只接受更换、关闭、撤销和作废。
    // - `crypto`：更换链接时签发令牌的密钥；其他命令可为 `None`。
    pub(super) async fn lifecycle_command(
        &self,
        id: &str,
        req: SalesSelectionCommandRequest,
        actor: &AuditActor,
        operation: IdempotencyOperation,
        crypto: Option<LinkTokenCrypto>,
    ) -> Result<SalesSelectionBookletView> {
        let service = self.clone();
        let (id, actor) = (id.to_string(), actor.clone());
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(
                    async move { service.lifecycle_in(&id, req, &actor, operation, crypto, executor).await },
                )
            })
            .await
    }

    // 管理端换链接、关闭或作废时先检查原命令，再竞争册版本；新的链接密文与幂等记录同事务落库。
    async fn lifecycle_in(
        &self,
        id: &str,
        req: SalesSelectionCommandRequest,
        actor: &AuditActor,
        operation: IdempotencyOperation,
        crypto: Option<LinkTokenCrypto>,
        tx: &mut dyn Executor,
    ) -> Result<SalesSelectionBookletView> {
        let permission = match operation {
            IdempotencyOperation::RotateLink => &sales_selection::BOOKLET_ROTATE_LINK,
            IdempotencyOperation::Close => &sales_selection::BOOKLET_CLOSE,
            IdempotencyOperation::RevokeAccess => &sales_selection::BOOKLET_REVOKE,
            IdempotencyOperation::Void => &sales_selection::BOOKLET_VOID,
            _ => return Err(crate::error::messages::sales_selection::selection_command_invalid()),
        };
        self.authorize_booklet(actor, id, permission, tx).await?;

        let actor_id = actor.id();
        let key = normalize_idempotency_key(&req.idempotency_key)?;
        let hash =
            request_hash(&serde_json::to_string(&(id, &req)).map_err(|e| Error::Internal(e.to_string()))?);
        if let Some(view) = self.replay_idempotency(operation, actor_id, &key, &hash, tx).await? {
            return Ok(view);
        }

        let mut book = self.load_booklet(id, tx).await?;
        book.ensure_version(req.expected_version)
            .map_err(|error| Error::selection_conflict(error.to_string()))?;
        match operation {
            IdempotencyOperation::RotateLink => {
                book.ensure_public_write(book.link_token_hash.as_deref().unwrap_or(""), Instant::now())?;
                let (_, hash, cipher) = crypto
                    .ok_or_else(crate::error::messages::sales_selection::lifecycle_in_failed)?
                    .issue()
                    .map_err(|e| Error::Internal(e.to_string()))?;
                book.rotate_link(hash, cipher, actor_id)?;
            },
            IdempotencyOperation::Close => book.close(Instant::now(), actor_id)?,
            IdempotencyOperation::RevokeAccess => book.revoke_access(actor_id)?,
            IdempotencyOperation::Void => book.void(Instant::now(), actor_id)?,
            _ => return Err(crate::error::messages::sales_selection::command_invalid()),
        }
        self.db.sales_selection_booklets().update(&mut book, tx).await?;

        let view = self.detail_view(&book, None, tx).await?;
        self.store_idempotency(
            IdempotencyStoreInput {
                operation,
                scope_id: actor_id,
                key: &key,
                hash: &hash,
                result: &view,
                token_version: Some(book.link_token_version),
                booklet_id: Some(SalesSelectionBookletId::new(id)),
            },
            tx,
        )
        .await?;
        Ok(view)
    }
}
