//! 销售集合名与拥有仓储工厂的唯一合同。

/// 销售领域独立命令回执集合。
mod command_receipt {
    use mongodb::Database;
    use persistence_core::Repository;

    use crate::entity::command_receipt::SalesCommandReceipt;
    use crate::entity::sales_review::SalesChangeSubmissionReceipt;

    /// 销售命令回执集合访问合同。
    pub trait SalesCommandExt {
        const SALES_COMMAND_RECEIPTS: &'static str = "sales_command_receipts";
        /// 从当前数据库取得返回本域不可变回执仓储，供相关用例复用调用方执行器。
        fn sales_command_receipts(&self) -> Repository<'_, SalesCommandReceipt>;
        /// 按独立命令前缀读取销售变更提交回执，复用既有稳定ID唯一索引。
        /// 返回只按精确命令ID读写的强类型仓储。
        fn sales_change_submission_receipts(&self) -> Repository<'_, SalesChangeSubmissionReceipt>;
    }
    impl SalesCommandExt for Database {
        fn sales_change_submission_receipts(&self) -> Repository<'_, SalesChangeSubmissionReceipt> {
            Repository::new(self, Self::SALES_COMMAND_RECEIPTS)
        }

        fn sales_command_receipts(&self) -> Repository<'_, SalesCommandReceipt> {
            Repository::new(self, Self::SALES_COMMAND_RECEIPTS)
        }
    }
}
/// 域 D13 `sales_order` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as SalesOrderExt>::SALES_ORDERS` 等值。
mod sales_order {
    use mongodb::Database;

    use super::super::sales_order::{
        SalesOrderDomainRepository, SalesOrderFilter, SubmissionFilter, WorkingCopyFilter,
    };
    use crate::repository::owned::{
        SalesOrderGoodsServiceLineRevisionRepository, SalesOrderLineRepository, SalesOrderRepository,
        SalesOrderRevisionLineRepository, SalesOrderRevisionRepository, SalesOrderSubmissionLineRepository,
        SalesOrderSubmissionRepository, SalesOrderVoucherLineRevisionRepository,
        SalesOrderWorkingCopyLineRepository, SalesOrderWorkingCopyRepository,
    };

    /// 域 D13 仓储访问器。
    pub trait SalesOrderExt {
        /// `sales_order` 集合名。
        const SALES_ORDERS: &'static str = "sales_orders";
        /// `sales_order_line` 集合名。
        const SALES_ORDER_LINES: &'static str = "sales_order_lines";
        /// `sales_order_working_copy` 集合名。
        const SALES_ORDER_WORKING_COPIES: &'static str = "sales_order_working_copies";
        /// `sales_order_working_copy_line` 集合名。
        const SALES_ORDER_WORKING_COPY_LINES: &'static str = "sales_order_working_copy_lines";
        /// `sales_order_submission` 集合名。
        const SALES_ORDER_SUBMISSIONS: &'static str = "sales_order_submissions";
        /// `sales_order_submission_line` 集合名。
        const SALES_ORDER_SUBMISSION_LINES: &'static str = "sales_order_submission_lines";
        /// `sales_order_revision` 集合名。
        const SALES_ORDER_REVISIONS: &'static str = "sales_order_revisions";
        /// `sales_order_revision_line` 集合名。
        const SALES_ORDER_REVISION_LINES: &'static str = "sales_order_revision_lines";
        /// `sales_order_goods_service_line_revision` 集合名。
        const SALES_ORDER_GOODS_SERVICE_LINE_REVISIONS: &'static str =
            "sales_order_goods_service_line_revisions";
        /// `sales_order_voucher_line_revision` 集合名。
        const SALES_ORDER_VOUCHER_LINE_REVISIONS: &'static str = "sales_order_voucher_line_revisions";

        /// 销售单列表筛选条件类型（定义见 `repository::sales_order`）。
        type SalesOrderFilter;

        /// 工作副本列表筛选条件类型（定义见 `repository::sales_order`）。
        type WorkingCopyFilter;

        /// 提交历史列表筛选条件类型（定义见 `repository::sales_order`）。
        type SubmissionFilter;

        /// 从当前数据库取得 `sales_order` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_orders(&self) -> SalesOrderRepository<'_>;

        /// 从当前数据库取得 `sales_order_line` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_lines(&self) -> SalesOrderLineRepository<'_>;

        /// 从当前数据库取得 `sales_order_working_copy` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_working_copies(&self) -> SalesOrderWorkingCopyRepository<'_>;

        /// 从当前数据库取得 `sales_order_working_copy_line` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_working_copy_lines(&self) -> SalesOrderWorkingCopyLineRepository<'_>;

        /// 从当前数据库取得 `sales_order_submission` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_submissions(&self) -> SalesOrderSubmissionRepository<'_>;

        /// 从当前数据库取得 `sales_order_submission_line` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_submission_lines(&self) -> SalesOrderSubmissionLineRepository<'_>;

        /// 从当前数据库取得 `sales_order_revision` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_revisions(&self) -> SalesOrderRevisionRepository<'_>;

        /// 从当前数据库取得 `sales_order_revision_line` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_revision_lines(&self) -> SalesOrderRevisionLineRepository<'_>;

        /// 从当前数据库取得 `sales_order_goods_service_line_revision` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_goods_service_line_revisions(
            &self,
        ) -> SalesOrderGoodsServiceLineRevisionRepository<'_>;

        /// 从当前数据库取得 `sales_order_voucher_line_revision` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_order_voucher_line_revisions(&self) -> SalesOrderVoucherLineRevisionRepository<'_>;

        /// 取得销售单领域仓储，供调用方使用原执行器处理销售单、工作副本和修订。
        fn sales_order(&self) -> SalesOrderDomainRepository<'_>;
    }

    impl SalesOrderExt for Database {
        type SalesOrderFilter = SalesOrderFilter;
        type WorkingCopyFilter = WorkingCopyFilter;
        type SubmissionFilter = SubmissionFilter;

        fn sales_orders(&self) -> SalesOrderRepository<'_> {
            SalesOrderRepository::new(self, Self::SALES_ORDERS)
        }

        fn sales_order_lines(&self) -> SalesOrderLineRepository<'_> {
            SalesOrderLineRepository::new(self, Self::SALES_ORDER_LINES)
        }

        fn sales_order_working_copies(&self) -> SalesOrderWorkingCopyRepository<'_> {
            SalesOrderWorkingCopyRepository::new(self, Self::SALES_ORDER_WORKING_COPIES)
        }

        fn sales_order_working_copy_lines(&self) -> SalesOrderWorkingCopyLineRepository<'_> {
            SalesOrderWorkingCopyLineRepository::new(self, Self::SALES_ORDER_WORKING_COPY_LINES)
        }

        fn sales_order_submissions(&self) -> SalesOrderSubmissionRepository<'_> {
            SalesOrderSubmissionRepository::new(self, Self::SALES_ORDER_SUBMISSIONS)
        }

        fn sales_order_submission_lines(&self) -> SalesOrderSubmissionLineRepository<'_> {
            SalesOrderSubmissionLineRepository::new(self, Self::SALES_ORDER_SUBMISSION_LINES)
        }

        fn sales_order_revisions(&self) -> SalesOrderRevisionRepository<'_> {
            SalesOrderRevisionRepository::new(self, Self::SALES_ORDER_REVISIONS)
        }

        fn sales_order_revision_lines(&self) -> SalesOrderRevisionLineRepository<'_> {
            SalesOrderRevisionLineRepository::new(self, Self::SALES_ORDER_REVISION_LINES)
        }

        fn sales_order_goods_service_line_revisions(
            &self,
        ) -> SalesOrderGoodsServiceLineRevisionRepository<'_> {
            SalesOrderGoodsServiceLineRevisionRepository::new(
                self,
                Self::SALES_ORDER_GOODS_SERVICE_LINE_REVISIONS,
            )
        }

        fn sales_order_voucher_line_revisions(&self) -> SalesOrderVoucherLineRevisionRepository<'_> {
            SalesOrderVoucherLineRevisionRepository::new(self, Self::SALES_ORDER_VOUCHER_LINE_REVISIONS)
        }

        fn sales_order(&self) -> SalesOrderDomainRepository<'_> {
            SalesOrderDomainRepository::new(self)
        }
    }
}
/// 域 D14 `sales_review` 仓储访问器。
///
/// 仅保留销售变更单与变更提交集合。旧采购确认、低毛利确认、卡券审批记录与
/// 变更复核集合已删除。
mod sales_review {
    use mongodb::Database;

    use super::super::sales_review::{SalesChangeOrderFilter, SalesReviewRepository};
    use crate::repository::owned::{
        SalesChangeOrderRepository, SalesChangeSubmissionLineRepository, SalesChangeSubmissionRepository,
    };

    /// 域 D14 仓储访问器。
    pub trait SalesReviewExt {
        /// `sales_change_order` 集合名。
        const SALES_CHANGE_ORDERS: &'static str = "sales_change_orders";
        /// `sales_change_submission` 集合名。
        const SALES_CHANGE_SUBMISSIONS: &'static str = "sales_change_submissions";
        /// `sales_change_submission_line` 集合名。
        const SALES_CHANGE_SUBMISSION_LINES: &'static str = "sales_change_submission_lines";

        /// 销售变更单列表筛选条件类型。
        type SalesChangeOrderFilter;

        /// 从当前数据库取得 `sales_change_order` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_change_orders(&self) -> SalesChangeOrderRepository<'_>;

        /// 从当前数据库取得 `sales_change_submission` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_change_submissions(&self) -> SalesChangeSubmissionRepository<'_>;

        /// 从当前数据库取得 `sales_change_submission_line` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_change_submission_lines(&self) -> SalesChangeSubmissionLineRepository<'_>;

        /// 取得销售变更仓储，供提交流程在同一事务保存变更单与提交明细。
        fn sales_review(&self) -> SalesReviewRepository<'_>;
    }

    impl SalesReviewExt for Database {
        type SalesChangeOrderFilter = SalesChangeOrderFilter;

        fn sales_change_orders(&self) -> SalesChangeOrderRepository<'_> {
            SalesChangeOrderRepository::new(self, Self::SALES_CHANGE_ORDERS)
        }

        fn sales_change_submissions(&self) -> SalesChangeSubmissionRepository<'_> {
            SalesChangeSubmissionRepository::new(self, Self::SALES_CHANGE_SUBMISSIONS)
        }

        fn sales_change_submission_lines(&self) -> SalesChangeSubmissionLineRepository<'_> {
            SalesChangeSubmissionLineRepository::new(self, Self::SALES_CHANGE_SUBMISSION_LINES)
        }

        fn sales_review(&self) -> SalesReviewRepository<'_> {
            SalesReviewRepository::new(self)
        }
    }
}
/// 销售选品集合名与仓储访问器。
mod sales_selection {
    use mongodb::Database;

    use super::super::owned::{
        SalesSelectionBookletRepository, SalesSelectionDisplayItemRepository,
        SalesSelectionIdempotencyRepository, SalesSelectionPoolMemberRepository,
        SalesSelectionPrepareTaskRepository, SalesSelectionProposalDisplayLineRepository,
        SalesSelectionProposalRepository, SalesSelectionProposalSkuLineRepository,
        SalesSelectionSessionRepository,
    };
    use super::super::sales_selection::SalesSelectionRateRepository;

    /// 销售选品仓储访问器。
    pub trait SalesSelectionExt {
        /// 选品册集合。
        const SALES_SELECTION_BOOKLETS: &'static str = "sales_selection_booklets";
        /// 陈列项集合。
        const SALES_SELECTION_DISPLAY_ITEMS: &'static str = "sales_selection_display_items";
        /// 商品池成员集合。
        const SALES_SELECTION_POOL_MEMBERS: &'static str = "sales_selection_pool_members";
        /// 准备任务集合。
        const SALES_SELECTION_PREPARE_TASKS: &'static str = "sales_selection_prepare_tasks";
        /// 会话集合。
        const SALES_SELECTION_SESSIONS: &'static str = "sales_selection_sessions";
        /// 方案集合。
        const SALES_SELECTION_PROPOSALS: &'static str = "sales_selection_proposals";
        /// 方案陈列行集合。
        const SALES_SELECTION_PROPOSAL_DISPLAY_LINES: &'static str = "sales_selection_proposal_display_lines";
        /// 方案 SKU 行集合。
        const SALES_SELECTION_PROPOSAL_SKU_LINES: &'static str = "sales_selection_proposal_sku_lines";
        /// 幂等集合。
        const SALES_SELECTION_IDEMPOTENCY: &'static str = "sales_selection_idempotency";
        /// 公开限流窗口集合。
        const SALES_SELECTION_RATE_WINDOWS: &'static str = "sales_selection_rate_windows";

        /// 从当前数据库取得选品册仓储，供相关用例复用调用方执行器。
        fn sales_selection_booklets(&self) -> SalesSelectionBookletRepository<'_>;
        /// 从当前数据库取得陈列项仓储，供相关用例复用调用方执行器。
        fn sales_selection_display_items(&self) -> SalesSelectionDisplayItemRepository<'_>;
        /// 从当前数据库取得商品池成员仓储，供相关用例复用调用方执行器。
        fn sales_selection_pool_members(&self) -> SalesSelectionPoolMemberRepository<'_>;
        /// 从当前数据库取得准备任务仓储，供相关用例复用调用方执行器。
        fn sales_selection_prepare_tasks(&self) -> SalesSelectionPrepareTaskRepository<'_>;
        /// 从当前数据库取得会话仓储，供相关用例复用调用方执行器。
        fn sales_selection_sessions(&self) -> SalesSelectionSessionRepository<'_>;
        /// 从当前数据库取得方案仓储，供相关用例复用调用方执行器。
        fn sales_selection_proposals(&self) -> SalesSelectionProposalRepository<'_>;
        /// 从当前数据库取得方案陈列行仓储，供相关用例复用调用方执行器。
        fn sales_selection_proposal_display_lines(&self) -> SalesSelectionProposalDisplayLineRepository<'_>;
        /// 从当前数据库取得方案 SKU 行仓储，供相关用例复用调用方执行器。
        fn sales_selection_proposal_sku_lines(&self) -> SalesSelectionProposalSkuLineRepository<'_>;
        /// 从当前数据库取得幂等仓储，供相关用例复用调用方执行器。
        fn sales_selection_idempotency(&self) -> SalesSelectionIdempotencyRepository<'_>;
        /// 从当前数据库取得公开限流仓储，供相关用例复用调用方执行器。
        fn sales_selection_rate(&self) -> SalesSelectionRateRepository<'_>;
    }

    impl SalesSelectionExt for Database {
        fn sales_selection_booklets(&self) -> SalesSelectionBookletRepository<'_> {
            SalesSelectionBookletRepository::new(self, Self::SALES_SELECTION_BOOKLETS)
        }

        fn sales_selection_display_items(&self) -> SalesSelectionDisplayItemRepository<'_> {
            SalesSelectionDisplayItemRepository::new(self, Self::SALES_SELECTION_DISPLAY_ITEMS)
        }

        fn sales_selection_pool_members(&self) -> SalesSelectionPoolMemberRepository<'_> {
            SalesSelectionPoolMemberRepository::new(self, Self::SALES_SELECTION_POOL_MEMBERS)
        }

        fn sales_selection_prepare_tasks(&self) -> SalesSelectionPrepareTaskRepository<'_> {
            SalesSelectionPrepareTaskRepository::new(self, Self::SALES_SELECTION_PREPARE_TASKS)
        }

        fn sales_selection_sessions(&self) -> SalesSelectionSessionRepository<'_> {
            SalesSelectionSessionRepository::new(self, Self::SALES_SELECTION_SESSIONS)
        }

        fn sales_selection_proposals(&self) -> SalesSelectionProposalRepository<'_> {
            SalesSelectionProposalRepository::new(self, Self::SALES_SELECTION_PROPOSALS)
        }

        fn sales_selection_proposal_display_lines(&self) -> SalesSelectionProposalDisplayLineRepository<'_> {
            SalesSelectionProposalDisplayLineRepository::new(
                self,
                Self::SALES_SELECTION_PROPOSAL_DISPLAY_LINES,
            )
        }

        fn sales_selection_proposal_sku_lines(&self) -> SalesSelectionProposalSkuLineRepository<'_> {
            SalesSelectionProposalSkuLineRepository::new(self, Self::SALES_SELECTION_PROPOSAL_SKU_LINES)
        }

        fn sales_selection_idempotency(&self) -> SalesSelectionIdempotencyRepository<'_> {
            SalesSelectionIdempotencyRepository::new(self, Self::SALES_SELECTION_IDEMPOTENCY)
        }

        fn sales_selection_rate(&self) -> SalesSelectionRateRepository<'_> {
            SalesSelectionRateRepository::new(self)
        }
    }
}

pub use command_receipt::SalesCommandExt;
pub use sales_order::SalesOrderExt;
pub use sales_review::SalesReviewExt;
pub use sales_selection::SalesSelectionExt;

/// 销售询价导入预览与永久命令回执集合。
mod sales_inquiry_import {
    use mongodb::Database;
    use persistence_core::Repository;

    use crate::entity::sales_inquiry_import::InquiryImportReceipt;
    use crate::repository::sales_inquiry_import::InquiryImportPreviewRepository;

    /// 导入预览及幂等命令回执访问入口。
    pub trait SalesInquiryImportExt {
        const INQUIRY_IMPORT_PREVIEWS: &'static str = "sales_inquiry_import_previews";
        const INQUIRY_IMPORT_RECEIPTS: &'static str = "sales_inquiry_import_receipts";

        /// 从当前数据库取得返回仅包含客户字段的导入预览仓储，供相关用例复用调用方执行器。
        fn inquiry_import_previews(&self) -> InquiryImportPreviewRepository<'_>;

        /// 从当前数据库取得返回不可过期的导入命令回执仓储，供相关用例复用调用方执行器。
        fn inquiry_import_receipts(&self) -> Repository<'_, InquiryImportReceipt>;
    }

    impl SalesInquiryImportExt for Database {
        fn inquiry_import_previews(&self) -> InquiryImportPreviewRepository<'_> {
            InquiryImportPreviewRepository::new(self)
        }

        fn inquiry_import_receipts(&self) -> Repository<'_, InquiryImportReceipt> {
            Repository::new(self, Self::INQUIRY_IMPORT_RECEIPTS)
        }
    }
}
pub use sales_inquiry_import::SalesInquiryImportExt;

/// 询价及独立命令回执集合访问器。
pub mod sales_inquiry {
    use mongodb::Database;
    use persistence_core::Repository;

    use crate::entity::sales_inquiry::{InquiryCommandReceipt, SalesInquiry};

    pub trait SalesInquiryExt {
        const SALES_INQUIRIES: &'static str = "sales_inquiries";
        const SALES_INQUIRY_COMMAND_RECEIPTS: &'static str = "sales_inquiry_command_receipts";
        /// 从当前数据库取得取得询价聚合仓储，供相关用例复用调用方执行器。
        fn sales_inquiries(&self) -> Repository<'_, SalesInquiry>;
        /// 从当前数据库取得取得只允许追加的命令回执仓储，供相关用例复用调用方执行器。
        fn inquiry_command_receipts(&self) -> Repository<'_, InquiryCommandReceipt>;
    }

    impl SalesInquiryExt for Database {
        fn sales_inquiries(&self) -> Repository<'_, SalesInquiry> {
            Repository::new(self, Self::SALES_INQUIRIES)
        }
        fn inquiry_command_receipts(&self) -> Repository<'_, InquiryCommandReceipt> {
            Repository::new(self, Self::SALES_INQUIRY_COMMAND_RECEIPTS)
        }
    }
}
pub use sales_inquiry::SalesInquiryExt;
