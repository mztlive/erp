//! 创建选品册。

use erp_core::ids::{CustomerAccountId, SalesSelectionBookletId, SalesSelectionIdempotencyId, SkuId};
use persistence_core::Executor;

use super::{IdempotencyStoreInput, SalesSelectionService};
use crate::dto::sales_selection::{
    CreateSalesSelectionBookletRequest, PrepareSalesSelectionRequest, SalesSelectionBookletView,
    SelectionBookletCreator,
};
use crate::entity::sales_selection::{
    IdempotencyOperation, PoolSource, SalesSelectionBooklet, SalesSelectionBookletData,
    SalesSelectionIdempotency, SalesSelectionIdempotencyData, SelectionRequestFingerprint, TierRule,
    normalize_idempotency_key,
};
use crate::ports::sales_selection::{SelectionCustomerFact, SelectionCustomerPort};
use crate::repository::SalesSelectionExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

impl SalesSelectionService {
    /// 创建选品册并在同一事务内排队首次准备。
    ///
    /// 创建成功后册进入准备中；准备失败恢复仍回草稿。独立准备接口只用于重生成与重新准备。
    /// 调用方须先在同一执行器核验创建候选；本步骤只复用已授权的创建人和责任事实。
    /// 返回已排队的准备中详情。
    /// 缺客户、形态、提交方式、幂等冲突、客户停用或无法排队准备时拒绝。
    ///
    /// 输入约定：
    /// - `req`：创建请求
    /// - `creator`：已认证创建人及其有效主属组织
    /// - `password_hash`：事务外生成的慢哈希
    /// - `fingerprint`：组合层对完整原请求生成的带密钥指纹
    /// - `customer_port`：客户事实
    /// - `executor`：执行器；多集合写入须在事务中
    pub async fn create(
        &self,
        req: CreateSalesSelectionBookletRequest,
        creator: &SelectionBookletCreator,
        password_hash: String,
        fingerprint: SelectionRequestFingerprint,
        customer_port: &dyn SelectionCustomerPort,
        executor: &mut dyn Executor,
    ) -> Result<SalesSelectionBookletView> {
        let actor_id = creator.user_id.as_str();
        let key = normalize_idempotency_key(&req.idempotency_key)?;
        let hash = fingerprint.as_str();
        if let Some(replay) =
            self.replay_idempotency(IdempotencyOperation::Create, actor_id, &key, hash, executor).await?
        {
            return Ok(replay);
        }

        let customer = customer_port.customer_fact(&req.customer_id).await?;
        if !customer.active {
            return Err(crate::error::messages::sales_selection::customer_create_disallowed());
        }

        let booklet_id = SalesSelectionBookletId::new(id_generator::next_id());
        let booklet = create_booklet(booklet_id.clone(), req, customer, creator, password_hash)?;
        self.db.sales_selection_booklets().create(&booklet, executor).await?;

        let view = self
            .enqueue_prepare(
                PrepareSalesSelectionRequest::first_prepare(
                    booklet.base.id.clone(),
                    booklet.base.version,
                    key.clone(),
                ),
                actor_id,
                executor,
            )
            .await?;

        self.store_idempotency(
            IdempotencyStoreInput {
                operation: IdempotencyOperation::Create,
                scope_id: actor_id,
                key: &key,
                hash,
                result: &view,
                token_version: None,
                booklet_id: Some(booklet_id),
            },
            executor,
        )
        .await?;
        Ok(view)
    }

    // 读取同键幂等结果。
    // 结果：同键同请求返回 `Ok(Some(原结果))`；无同键记录时返回 `Ok(None)`。
    // 同键不同请求拒绝。
    //
    // 输入约定：
    // - `operation`：操作
    // - `scope_id`：作用域
    // - `key`：幂等键
    // - `hash`：请求哈希
    pub(super) async fn replay_idempotency<T: serde::de::DeserializeOwned>(
        &self,
        operation: IdempotencyOperation,
        scope_id: &str,
        key: &str,
        hash: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<T>> {
        let found = self
            .db
            .sales_selection_idempotency()
            .find_by_key(operation.as_str(), scope_id, key, executor)
            .await?;
        let Some(record) = found else {
            return Ok(None);
        };
        record.ensure_same_request(hash).map_err(|error| Error::selection_conflict(error.to_string()))?;

        if operation.replays_live_booklet()
            && let Some(id) = &record.booklet_id
        {
            let book = self.load_booklet(id.as_ref(), executor).await?;
            let view = self.detail_view(&book, None, executor).await?;
            return serde_json::from_value(
                serde_json::to_value(view).map_err(|e| Error::Internal(e.to_string()))?,
            )
            .map(Some)
            .map_err(|e| Error::Internal(e.to_string()));
        }

        let value = serde_json::from_str(&record.result_json).map_err(|error| {
            Error::Internal(crate::error::formatting::sales_selection!(result_read_unreadable, error = error))
        })?;
        Ok(Some(value))
    }

    // 写入幂等记录。
    // 结果：成功写入。
    // 序列化或写入失败。
    //
    // 输入约定：
    // - `input`：幂等写入上下文
    pub(super) async fn store_idempotency<T: serde::Serialize>(
        &self,
        input: IdempotencyStoreInput<'_, T>,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let record = Self::idempotency_record(input)?;
        self.db.sales_selection_idempotency().create(&record, executor).await?;
        Ok(())
    }

    // 构造幂等记录（纯函数，事务内复用，不借用服务）。
    // 返回待写入记录。
    // 序列化失败。
    //
    // 输入约定：
    // - `input`：幂等写入上下文
    pub(super) fn idempotency_record<T: serde::Serialize>(
        input: IdempotencyStoreInput<'_, T>,
    ) -> Result<SalesSelectionIdempotency> {
        let result_json = serde_json::to_string(input.result).map_err(|error| {
            Error::Internal(crate::error::formatting::sales_selection!(
                result_save_unavailable,
                error = error
            ))
        })?;
        Ok(SalesSelectionIdempotency::new(
            SalesSelectionIdempotencyId::new(id_generator::next_id()),
            SalesSelectionIdempotencyData {
                operation: input.operation,
                scope_id: input.scope_id.to_string(),
                key: input.key.to_string(),
                request_hash: input.hash.to_string(),
                result_json,
                token_version: input.token_version,
                booklet_id: input.booklet_id,
            },
        ))
    }

    // 读取选品册，不存在则失败。
    // 返回选品册。
    // 失败条件：不存在。
    //
    // 输入约定：
    // - `id`：册身份
    pub(super) async fn load_booklet(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<crate::entity::sales_selection::SalesSelectionBooklet> {
        self.db
            .sales_selection_booklets()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::error::messages::sales_selection::selection_booklet_not_found)
    }
}

fn create_booklet(
    id: SalesSelectionBookletId,
    req: CreateSalesSelectionBookletRequest,
    customer: SelectionCustomerFact,
    creator: &SelectionBookletCreator,
    password_hash: String,
) -> Result<SalesSelectionBooklet> {
    let pool_source = PoolSource::new(
        req.pool_source_kind,
        req.pool_filter,
        req.sku_ids.map(|ids| ids.into_iter().map(SkuId::new).collect()),
    )
    .map_err(|error| Error::ValidationError(error.to_string()))?;

    let tiers = req
        .tiers
        .into_iter()
        .enumerate()
        .map(|(index, tier)| TierRule {
            tier_id: format!("tier-{index}"),
            name: tier.name,
            target_amount: tier.target_amount,
            tolerance: tier.tolerance,
            expected_count: tier.expected_count,
            sku_count: tier.sku_count,
        })
        .collect();

    SalesSelectionBooklet::new(
        id,
        SalesSelectionBookletData {
            customer_id: CustomerAccountId::new(customer.id),
            customer_no: customer.customer_no,
            customer_name: customer.display_name,
            sales_owner_user_id: creator.user_id.clone(),
            business_org_unit_id: creator.business_org_unit_id.clone(),
            form: req.form,
            submit_mode: req.submit_mode,
            access_password_hash: Some(password_hash),
            pool_source,
            tiers,
            created_by: creator.user_id.clone(),
        },
    )
    .map_err(|error| Error::ValidationError(error.to_string()))
}

#[cfg(test)]
mod tests {
    use serde::Serialize;
    use serde_json::{Value, json};

    use super::*;
    use crate::dto::sales_selection::SalesSelectionPasswordRequest;
    use crate::entity::sales_selection::{LinkTokenCrypto, SelectionForm, SubmitMode, request_hash};

    fn creation_request() -> Value {
        json!({
            "idempotency_key": "create-current-actor",
            "customer_id": "customer",
            "selection_form": "SINGLE_SKU",
            "submit_mode": "BY_QUANTITY",
            "access_password": "selection-password",
            "source_kind": "FILTER",
            "filter": {}
        })
    }

    fn booklet_from_request(
        request: Value,
        creator: &SelectionBookletCreator,
    ) -> Result<SalesSelectionBooklet> {
        create_booklet(
            SalesSelectionBookletId::new("book"),
            serde_json::from_value(request).unwrap(),
            SelectionCustomerFact {
                id: "customer".into(),
                customer_no: "C001".into(),
                display_name: "测试客户".into(),
                active: true,
            },
            creator,
            "password-hash".into(),
        )
    }

    #[test]
    fn create_binds_authenticated_creator_without_client_ownership() {
        let creator = SelectionBookletCreator {
            user_id: "current-operator".into(),
            business_org_unit_id: "current-org".into(),
        };
        let request = creation_request();
        let book = booklet_from_request(request.clone(), &creator).unwrap();
        assert_eq!(book.sales_owner_user_id, creator.user_id);
        assert_eq!(book.created_by, creator.user_id);
        assert_eq!(book.business_org_unit_id, creator.business_org_unit_id);

        let mut forged = request.clone();
        forged["sales_owner_user_id"] = json!("another-person");
        forged["business_org_unit_id"] = json!("another-org");
        let book = booklet_from_request(forged.clone(), &creator).unwrap();
        assert_eq!(book.sales_owner_user_id, creator.user_id);
        assert_eq!(book.created_by, creator.user_id);
        assert_eq!(book.business_org_unit_id, creator.business_org_unit_id);

        let crypto = LinkTokenCrypto::from_secret(b"test-secret");
        let clean: CreateSalesSelectionBookletRequest = serde_json::from_value(request).unwrap();
        let forged: CreateSalesSelectionBookletRequest = serde_json::from_value(forged).unwrap();
        assert_eq!(
            crypto.request_fingerprint(IdempotencyOperation::Create, &clean).unwrap().as_str(),
            crypto.request_fingerprint(IdempotencyOperation::Create, &forged).unwrap().as_str()
        );
    }

    #[test]
    fn create_rejects_missing_server_ownership() {
        for (user, org, message) in [("", "org", "创建人不能为空"), ("operator", "", "业务组织不能为空")]
        {
            let creator = SelectionBookletCreator { user_id: user.into(), business_org_unit_id: org.into() };
            let error = booklet_from_request(creation_request(), &creator).unwrap_err();
            assert!(error.to_string().contains(message), "{error}");
        }
    }

    fn assert_sensitive_record<T: Serialize>(
        operation: IdempotencyOperation,
        original: &T,
        changed_password: &T,
        password: &str,
    ) {
        let crypto = LinkTokenCrypto::from_secret(b"application-secret-outside-database");
        let first = crypto.request_fingerprint(operation, original).unwrap();
        let same = crypto.request_fingerprint(operation, original).unwrap();
        let changed = crypto.request_fingerprint(operation, changed_password).unwrap();
        let record = SalesSelectionService::idempotency_record(IdempotencyStoreInput {
            operation,
            scope_id: "sales-actor",
            key: "same-key",
            hash: first.as_str(),
            result: &json!({"id": "book", "access_password_set": true}),
            token_version: None,
            booklet_id: Some(SalesSelectionBookletId::new("book")),
        })
        .unwrap();
        assert_eq!(record.idempotency_key, "same-key");
        assert!(record.ensure_same_request(same.as_str()).is_ok());
        assert!(record.ensure_same_request(changed.as_str()).is_err());

        let stored = serde_json::to_string(&record).unwrap();
        let unkeyed_request = request_hash(&serde_json::to_string(original).unwrap());
        assert!(!stored.contains(password));
        assert!(!stored.contains(&request_hash(password)));
        assert!(!stored.contains(&unkeyed_request));
        assert_eq!(record.request_hash, first.as_str());
    }

    #[test]
    fn create_password_uses_keyed_idempotency_record() {
        let req = CreateSalesSelectionBookletRequest {
            idempotency_key: "same-key".into(),
            customer_id: "customer".into(),
            form: SelectionForm::SingleSku,
            submit_mode: SubmitMode::ByQuantity,
            access_password: "original-create-password".into(),
            pool_source_kind: crate::entity::sales_selection::PoolSourceKind::Filter,
            pool_filter: None,
            sku_ids: None,
            tiers: Vec::new(),
        };
        let changed = CreateSalesSelectionBookletRequest {
            access_password: "changed-create-password".into(),
            ..req.clone()
        };
        assert_sensitive_record(IdempotencyOperation::Create, &req, &changed, &req.access_password);
    }

    #[test]
    fn password_maintenance_keeps_full_request_identity_without_fast_password_verifier() {
        let req = SalesSelectionPasswordRequest {
            expected_version: 3,
            idempotency_key: "same-key".into(),
            access_password: "original-maintenance-password".into(),
        };
        let changed = SalesSelectionPasswordRequest {
            access_password: "changed-maintenance-password".into(),
            ..req.clone()
        };
        assert_sensitive_record(
            IdempotencyOperation::SetAccessPassword,
            &("book", &req),
            &("book", &changed),
            &req.access_password,
        );
        let crypto = LinkTokenCrypto::from_secret(b"application-secret-outside-database");
        assert_ne!(
            crypto
                .request_fingerprint(IdempotencyOperation::SetAccessPassword, &("book", &req))
                .unwrap()
                .as_str(),
            crypto
                .request_fingerprint(IdempotencyOperation::SetAccessPassword, &("other-book", &req))
                .unwrap()
                .as_str()
        );
    }

    #[test]
    fn create_request_defaults_submit_mode_and_rejects_removed_modes() {
        let mut without_mode = creation_request();
        without_mode.as_object_mut().unwrap().remove("submit_mode");
        let parsed: CreateSalesSelectionBookletRequest = serde_json::from_value(without_mode).unwrap();
        assert_eq!(parsed.submit_mode, SubmitMode::ByQuantity);

        for removed in ["MALL_REDEEM", "PICKUP_VOUCHER"] {
            let mut request = creation_request();
            request["submit_mode"] = json!(removed);
            assert!(serde_json::from_value::<CreateSalesSelectionBookletRequest>(request).is_err());
        }
    }
}
