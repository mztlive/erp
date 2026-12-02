//! 采购集合名与仓储工厂。

/// 采购独立命令回执集合访问器。
mod command_receipt {
    use mongodb::Database;

    use crate::entity::purchase_order::PurchaseReceiptResult;
    use crate::repository::command_receipt::PurchaseCommandReceiptRepository;

    /// 采购领域独立命令回执集合访问器。
    pub trait PurchaseCommandExt {
        /// 全部采购命令共用的不可变回执集合。
        const PURCHASE_COMMAND_RECEIPTS: &'static str = "purchase_command_receipts";
        /// 获取与结果类型绑定的拥有仓储。返回采购回执仓储，所有操作接收原 Executor。
        fn purchase_command_receipts<T: PurchaseReceiptResult>(
            &self,
        ) -> PurchaseCommandReceiptRepository<'_, T>;
    }
    impl PurchaseCommandExt for Database {
        fn purchase_command_receipts<T: PurchaseReceiptResult>(
            &self,
        ) -> PurchaseCommandReceiptRepository<'_, T> {
            PurchaseCommandReceiptRepository::new(self, Self::PURCHASE_COMMAND_RECEIPTS)
        }
    }
}
/// 采购责任规则仓储访问器。
mod procurement_responsibility {
    use mongodb::Database;

    use crate::repository::owned::ProcurementResponsibilityRuleRepository;

    /// 采购责任规则仓储访问入口。
    pub trait ProcurementResponsibilityExt {
        /// 采购责任规则集合名。
        const PROCUREMENT_RESPONSIBILITY_RULES: &'static str = "procurement_responsibility_rules";

        /// 获取采购责任规则 Repository。
        ///
        /// 返回绑定 `procurement_responsibility_rules` 集合的 Repository。
        fn procurement_responsibility_rules(&self) -> ProcurementResponsibilityRuleRepository<'_>;
    }

    impl ProcurementResponsibilityExt for Database {
        // 获取采购责任规则 Repository。
        //
        // 返回绑定 `procurement_responsibility_rules` 集合的 Repository。
        fn procurement_responsibility_rules(&self) -> ProcurementResponsibilityRuleRepository<'_> {
            ProcurementResponsibilityRuleRepository::new(self, Self::PROCUREMENT_RESPONSIBILITY_RULES)
        }
    }
}
/// 域 D15 `purchase_order` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as PurchaseOrderExt>::PURCHASE_ORDERS` 等值。
mod purchase_order {
    use mongodb::Database;

    use super::super::purchase_order::PurchaseOrderDomainRepository;
    use crate::repository::owned::{
        PurchaseChangeOrderRepository, PurchaseChangeSubmissionLineRepository,
        PurchaseChangeSubmissionRepository, PurchaseLineSalesAllocationRepository, PurchaseOrderRepository,
        PurchaseOrderRevisionLineRepository, PurchaseOrderRevisionRepository,
        PurchaseOrderSubmissionLineRepository, PurchaseOrderSubmissionRepository,
    };

    /// 域 D15 仓储访问器。
    pub trait PurchaseOrderExt: Sized {
        /// `purchase_order` 集合名。
        const PURCHASE_ORDERS: &'static str = "purchase_orders";
        /// `purchase_order_submission` 集合名。
        const PURCHASE_ORDER_SUBMISSIONS: &'static str = "purchase_order_submissions";
        /// `purchase_order_submission_line` 集合名。
        const PURCHASE_ORDER_SUBMISSION_LINES: &'static str = "purchase_order_submission_lines";
        /// `purchase_order_revision` 集合名。
        const PURCHASE_ORDER_REVISIONS: &'static str = "purchase_order_revisions";
        /// `purchase_order_revision_line` 集合名。
        const PURCHASE_ORDER_REVISION_LINES: &'static str = "purchase_order_revision_lines";
        /// `purchase_line_sales_allocation` 集合名。
        const PURCHASE_LINE_SALES_ALLOCATIONS: &'static str = "purchase_line_sales_allocations";
        /// `purchase_change_order` 集合名。
        const PURCHASE_CHANGE_ORDERS: &'static str = "purchase_change_orders";
        /// `purchase_change_submission` 集合名。
        const PURCHASE_CHANGE_SUBMISSIONS: &'static str = "purchase_change_submissions";
        /// `purchase_change_submission_line` 集合名。
        const PURCHASE_CHANGE_SUBMISSION_LINES: &'static str = "purchase_change_submission_lines";

        /// 绑定 `purchase_order` 集合仓储，供领域查询或写入步骤复用。返回 `PurchaseOrderRepository<'_>`。
        fn purchase_orders(&self) -> PurchaseOrderRepository<'_>;

        /// 绑定 `purchase_order_submission` 集合仓储，供领域查询或写入步骤复用。
        ///
        /// 返回 `PurchaseOrderSubmissionRepository<'_>`。
        fn purchase_order_submissions(&self) -> PurchaseOrderSubmissionRepository<'_>;

        /// 绑定 `purchase_order_submission_line` 集合仓储，供领域查询或写入步骤复用。
        ///
        /// 返回 `PurchaseOrderSubmissionLineRepository<'_>`。
        fn purchase_order_submission_lines(&self) -> PurchaseOrderSubmissionLineRepository<'_>;

        /// 绑定 `purchase_order_revision` 集合仓储，供领域查询或写入步骤复用。
        ///
        /// 返回 `PurchaseOrderRevisionRepository<'_>`。
        fn purchase_order_revisions(&self) -> PurchaseOrderRevisionRepository<'_>;

        /// 绑定 `purchase_order_revision_line` 集合仓储，供领域查询或写入步骤复用。
        ///
        /// 返回 `PurchaseOrderRevisionLineRepository<'_>`。
        fn purchase_order_revision_lines(&self) -> PurchaseOrderRevisionLineRepository<'_>;

        /// 绑定 `purchase_line_sales_allocation` 集合仓储，供领域查询或写入步骤复用。
        ///
        /// 返回 `PurchaseLineSalesAllocationRepository<'_>`。
        fn purchase_line_sales_allocations(&self) -> PurchaseLineSalesAllocationRepository<'_>;

        /// 绑定 `purchase_change_order` 集合仓储，供领域查询或写入步骤复用。返回
        /// `PurchaseChangeOrderRepository<'_>`。
        fn purchase_change_orders(&self) -> PurchaseChangeOrderRepository<'_>;

        /// 绑定 `purchase_change_submission` 集合仓储，供领域查询或写入步骤复用。
        ///
        /// 返回 `PurchaseChangeSubmissionRepository<'_>`。
        fn purchase_change_submissions(&self) -> PurchaseChangeSubmissionRepository<'_>;

        /// 绑定 `purchase_change_submission_line` 集合仓储，供领域查询或写入步骤复用。
        ///
        /// 返回 `PurchaseChangeSubmissionLineRepository<'_>`。
        fn purchase_change_submission_lines(&self) -> PurchaseChangeSubmissionLineRepository<'_>;

        /// 绑定本域跨集合用例的仓储；读写和事务边界仍由调用方传入的执行器决定。返回 `PurchaseOrderDomainRepository` 实例。
        fn purchase_order(&self) -> PurchaseOrderDomainRepository<'_>;
    }

    impl PurchaseOrderExt for Database {
        fn purchase_orders(&self) -> PurchaseOrderRepository<'_> {
            PurchaseOrderRepository::new(self, Self::PURCHASE_ORDERS)
        }

        fn purchase_order_submissions(&self) -> PurchaseOrderSubmissionRepository<'_> {
            PurchaseOrderSubmissionRepository::new(self, Self::PURCHASE_ORDER_SUBMISSIONS)
        }

        fn purchase_order_submission_lines(&self) -> PurchaseOrderSubmissionLineRepository<'_> {
            PurchaseOrderSubmissionLineRepository::new(self, Self::PURCHASE_ORDER_SUBMISSION_LINES)
        }

        fn purchase_order_revisions(&self) -> PurchaseOrderRevisionRepository<'_> {
            PurchaseOrderRevisionRepository::new(self, Self::PURCHASE_ORDER_REVISIONS)
        }

        fn purchase_order_revision_lines(&self) -> PurchaseOrderRevisionLineRepository<'_> {
            PurchaseOrderRevisionLineRepository::new(self, Self::PURCHASE_ORDER_REVISION_LINES)
        }

        fn purchase_line_sales_allocations(&self) -> PurchaseLineSalesAllocationRepository<'_> {
            PurchaseLineSalesAllocationRepository::new(self, Self::PURCHASE_LINE_SALES_ALLOCATIONS)
        }

        fn purchase_change_orders(&self) -> PurchaseChangeOrderRepository<'_> {
            PurchaseChangeOrderRepository::new(self, Self::PURCHASE_CHANGE_ORDERS)
        }

        fn purchase_change_submissions(&self) -> PurchaseChangeSubmissionRepository<'_> {
            PurchaseChangeSubmissionRepository::new(self, Self::PURCHASE_CHANGE_SUBMISSIONS)
        }

        fn purchase_change_submission_lines(&self) -> PurchaseChangeSubmissionLineRepository<'_> {
            PurchaseChangeSubmissionLineRepository::new(self, Self::PURCHASE_CHANGE_SUBMISSION_LINES)
        }

        fn purchase_order(&self) -> PurchaseOrderDomainRepository<'_> {
            PurchaseOrderDomainRepository::new(self)
        }
    }
}

pub use command_receipt::PurchaseCommandExt;
pub use procurement_responsibility::ProcurementResponsibilityExt;
pub use purchase_order::PurchaseOrderExt;
