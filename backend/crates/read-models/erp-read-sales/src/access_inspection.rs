//! 跨域只读检查：检查人须能读取目标单据，目标账号不产生会话或业务写入。
use std::sync::Arc;

use application_core::AuditActor;
use erp_identity::dto::inspection::{AccessInspectionRequest, AccessInspectionView};
use erp_identity::service::access_control::inspection::AccessInspectionService;
use erp_identity::{AuthorizationService, Error as IdentityError};
use erp_permissions::{Permission as AccessPermission, sales_order as sales_order_permissions};
use erp_sales::service::sales_order::access::SalesAccess;
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use crate::{Error, Result};

/// 编排真实身份解析和已接线业务对象判定。
#[derive(Clone)]
pub struct AccessInspectionReadService {
    db: Database,
    authorization: Arc<AuthorizationService>,
}

impl AccessInspectionReadService {
    /// 装配跨域访问检查器时复用应用的数据库和共享授权服务；构造本身不读取单据。
    ///
    /// # 参数
    /// * `authorization` - 应用注入的统一授权服务。
    ///
    /// # 返回
    /// 只读检查器。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self { db, authorization }
    }

    /// 管理员检查目标账号能否执行指定操作时，在同一次读取事务内核对权限配置和可选的单据条件；结果只说明资格，不交付单据内容。
    ///
    /// # 参数
    /// * `operator` - 发起检查者。
    /// * `request` - 人员、业务、操作及可选单据。
    ///
    /// # 返回
    /// 分层检查结果，不返回业务单据内容。
    ///
    /// # 错误
    /// 管理越权、检查人不可读单据及存储故障返回错误。
    pub async fn inspect(
        &self,
        operator: AuditActor,
        request: AccessInspectionRequest,
    ) -> Result<AccessInspectionView> {
        let this = self.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let inspected = AccessInspectionService::new(this.db.clone(), this.authorization.clone())
                        .inspect(&operator, &request, executor)
                        .await?;
                    let mut view = inspected.view;

                    if let Some(target) = inspected.actor {
                        if let Some(id) = &request.object_id {
                            this.sales_object(&operator, &target, &request.action, id, &mut view, executor)
                                .await?;
                        } else {
                            view.push(
                                "业务条件",
                                "review",
                                "本次仅检查配置；单据责任、历史参与、状态及命令内容仍须在实际操作时重验。",
                            );
                        }
                    }
                    Ok(view)
                })
            })
            .await
    }

    // 检查销售单的具体操作资格时，先确认检查人可以查看该单，再按销售对象资格和实体编辑状态评估目标账号。
    async fn sales_object(
        &self,
        operator: &AuditActor,
        target: &AuditActor,
        action: &str,
        id: &str,
        view: &mut AccessInspectionView,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let service = SalesAccess::new(self.db.clone(), self.authorization.clone());
        service.require_object(operator, &sales_order_permissions::DETAIL, id, executor).await?;

        let permission =
            AccessPermission::parse(format!("sales_order:{action}")).map_err(IdentityError::from)?;
        match service.require_object(target, &permission, id, executor).await {
            Ok(order) => {
                view.push("具体单据范围", "passed", "该人员满足此销售单的操作权限与数据范围条件。");
                if action == "update" {
                    if order.allows_first_submission_working_copy() {
                        view.push(
                            "单据状态",
                            "passed",
                            "当前单据允许编辑草稿。保存时仍需校验关联合同、客户、商品及提交内容。",
                        );
                        view.push("保存内容", "review", "本检查不提交修改内容，不能代替完整保存校验。");
                    } else {
                        view.push(
                            "单据状态",
                            "blocked",
                            "当前销售单不是可编辑草稿或已经结案，不能保存工作副本。",
                        );
                    }
                }
            },
            Err(Error::NotFound(_) | Error::Forbidden(_)) => {
                view.push(
                    "具体单据范围",
                    "blocked",
                    "该人员不能执行此操作。请核对人员范围、该操作的数据范围、当前负责人和有效历史参与资格。",
                );
            },
            Err(error) => return Err(error),
        }
        Ok(())
    }
}
