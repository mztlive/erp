//! 组合根只装配业务事实；权限检查及查询编译统一交给身份域。
use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use erp_fulfillment_execution::supply_execution::SupplierFulfillmentIdentity;
use erp_fulfillment_execution::workflow::FulfillmentWorkflowServices;
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_supply::FulfillmentOrderAccess;
use erp_supply::ports::FulfillmentExceptionHandlerPort;
use erp_supply::service::supplier_fulfillment::{SupplierFulfillmentService, W26_BUSINESS_OBJECT_TYPE};
use erp_workflow::repository::work_item::exception_handlers;
use mongodb::Database;
use persistence_core::Executor;

use super::approval_runtime;
use super::workflow::work_item_service;

/// 当前开放 W26 异常处理人 adapter。
#[derive(Clone)]
pub struct MongoFulfillmentExceptionHandlers {
    db: Database,
}

impl MongoFulfillmentExceptionHandlers {
    /// 绑定工作项集合，构造时不查询。
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 包装为履约域可注入的异常处理人 Port。
    /// 返回共享的异常处理人 Port。
    pub fn shared(db: Database) -> Arc<dyn FulfillmentExceptionHandlerPort> {
        Arc::new(Self::new(db))
    }
}

#[async_trait]
impl FulfillmentExceptionHandlerPort for MongoFulfillmentExceptionHandlers {
    async fn open_handler_user_ids(
        &self,
        order_ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_supply::Result<HashMap<String, String>> {
        Ok(exception_handlers::owners(&self.db, W26_BUSINESS_OBJECT_TYPE, order_ids, executor).await?)
    }

    async fn order_ids_for_handlers(
        &self,
        handler_user_ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_supply::Result<Vec<String>> {
        Ok(exception_handlers::object_ids(&self.db, W26_BUSINESS_OBJECT_TYPE, handler_user_ids, executor)
            .await?)
    }
}

/// 构造绑定身份数据库的履约订单访问器。
/// 返回已注入本 adapter 的履约订单访问器。
pub fn fulfillment_order_access(
    db: Database,
    authorization: Arc<AuthorizationService>,
) -> FulfillmentOrderAccess {
    FulfillmentOrderAccess::new(db, authorization)
}

/// 构造已接入身份域公共解析器与 W26 处理人 Port 的履约服务。
/// 返回已注入范围与异常处理人 adapter 的履约服务。
pub fn scoped_fulfillment_service(
    db: Database,
    authorization: Arc<AuthorizationService>,
) -> SupplierFulfillmentService {
    SupplierFulfillmentService::new(db.clone()).with_scope(
        FulfillmentOrderAccess::new(db.clone(), authorization),
        MongoFulfillmentExceptionHandlers::shared(db),
    )
}

/// 绑定供应履约的共享授权、工作项和审批能力。
/// 使用同一授权实例的履约业务依赖。
pub fn supplier_fulfillment_identity(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> SupplierFulfillmentIdentity {
    SupplierFulfillmentIdentity {
        rbac: authorization.clone(),
        workflow: Arc::new(FulfillmentWorkflowServices::new(
            work_item_service(db.clone(), rbac.clone(), authorization.clone()),
            approval_runtime(db.clone(), rbac, authorization.clone()),
        )),
        data_scope: FulfillmentOrderAccess::new(db, authorization),
    }
}
