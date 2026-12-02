//! 财务集合名与拥有仓储工厂的唯一合同。

/// 财务命令回执集合名与拥有仓储访问器。
mod command_receipt {
    use mongodb::Database;

    use crate::repository::command_receipt::FinanceCommandReceiptRepository;

    /// 财务独立命令回执集合访问合同。
    pub trait FinanceCommandExt {
        /// 财务命令回执集合名。
        const FINANCE_COMMAND_RECEIPTS: &'static str = "finance_command_receipts";

        /// 从当前数据库取得返回绑定本域集合的命令回执仓储，供相关用例复用调用方执行器。
        fn finance_command_receipts(&self) -> FinanceCommandReceiptRepository<'_>;
    }

    impl FinanceCommandExt for Database {
        fn finance_command_receipts(&self) -> FinanceCommandReceiptRepository<'_> {
            FinanceCommandReceiptRepository::new(self, Self::FINANCE_COMMAND_RECEIPTS)
        }
    }
}
/// 域 D20 `cost` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as CostExt>::COST_ENTRIES` 等值。
mod cost {
    use mongodb::Database;

    use super::super::cost::{CostAllocationFilter, CostEntryFilter, CostEntryRow, CostRepository};
    use crate::repository::owned::{CostAllocationRepository, CostEntryRepository};

    /// 域 D20 仓储访问器。
    pub trait CostExt {
        /// `cost_entry` 集合名。
        const COST_ENTRIES: &'static str = "cost_entries";
        /// `cost_allocation` 集合名。
        const COST_ALLOCATIONS: &'static str = "cost_allocations";

        /// 成本事实列表筛选条件类型（定义见 `repository::cost`）。
        type CostEntryFilter;

        /// 成本事实列表持久化投影类型（定义见 `repository::cost`）。
        type CostEntryRow;

        /// 成本分配列表筛选条件类型（定义见 `repository::cost`）。
        type CostAllocationFilter;

        /// 从当前数据库取得 `cost_entry` 集合的类型化仓储，供调用方按自身执行器访问。
        fn cost_entries(&self) -> CostEntryRepository<'_>;

        /// 从当前数据库取得 `cost_allocation` 集合的类型化仓储，供调用方按自身执行器访问。
        fn cost_allocations(&self) -> CostAllocationRepository<'_>;

        /// 取得成本仓储，供成本分录和分配明细在调用方事务中一起写入。
        fn cost(&self) -> CostRepository<'_>;
    }

    impl CostExt for Database {
        type CostEntryFilter = CostEntryFilter;
        type CostEntryRow = CostEntryRow;
        type CostAllocationFilter = CostAllocationFilter;

        fn cost_entries(&self) -> CostEntryRepository<'_> {
            CostEntryRepository::new(self, Self::COST_ENTRIES)
        }

        fn cost_allocations(&self) -> CostAllocationRepository<'_> {
            CostAllocationRepository::new(self, Self::COST_ALLOCATIONS)
        }

        fn cost(&self) -> CostRepository<'_> {
            CostRepository::new(self)
        }
    }
}
/// 域 D19 `payable` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as PayableExt>::PAYABLE_ACCOUNTS` 等值。
///
/// `invoice` 由 D18 拥有，D19 在 P3 通过 `ReceivableExt::invoices()` 复用，
/// 本域只拥有 `purchase_invoice_allocation`（domains.md §3）。
mod payable {
    use mongodb::Database;

    use super::super::payable::{
        PayableAccountFilter, PayableRepository, PurchaseInvoiceAllocationFilter, SupplierPaymentFilter,
    };
    use crate::repository::owned::{
        PayableAccountRepository, PayableEntryOffsetRepository, PayableEntryRepository,
        PaymentAllocationRepository, PurchaseInvoiceAllocationRepository, SupplierPaymentRepository,
    };

    /// 域 D19 仓储访问器。
    pub trait PayableExt {
        /// `payable_account` 集合名。
        const PAYABLE_ACCOUNTS: &'static str = "payable_accounts";
        /// `payable_entry` 集合名。
        const PAYABLE_ENTRIES: &'static str = "payable_entries";
        /// `payable_entry_offset` 集合名。
        const PAYABLE_ENTRY_OFFSETS: &'static str = "payable_entry_offsets";
        /// `supplier_payment` 集合名。
        const SUPPLIER_PAYMENTS: &'static str = "supplier_payments";
        /// `payment_allocation` 集合名。
        const PAYMENT_ALLOCATIONS: &'static str = "payment_allocations";
        /// `purchase_invoice_allocation` 集合名。
        const PURCHASE_INVOICE_ALLOCATIONS: &'static str = "purchase_invoice_allocations";

        /// 应付往来子账列表筛选条件类型（定义见 `repository::payable`）。
        type PayableAccountFilter;

        /// 供应商付款单列表筛选条件类型（定义见 `repository::payable`）。
        type SupplierPaymentFilter;

        /// 进项发票分配服务端分页筛选条件类型（定义见 `repository::payable`）。
        type PurchaseInvoiceAllocationFilter;

        /// 从当前数据库取得 `payable_account` 集合的类型化仓储，供调用方按自身执行器访问。
        fn payable_accounts(&self) -> PayableAccountRepository<'_>;

        /// 从当前数据库取得 `payable_entry` 集合的类型化仓储，供调用方按自身执行器访问。
        fn payable_entries(&self) -> PayableEntryRepository<'_>;

        /// 从当前数据库取得 `payable_entry_offset` 集合的类型化仓储，供调用方按自身执行器访问。
        fn payable_entry_offsets(&self) -> PayableEntryOffsetRepository<'_>;

        /// 从当前数据库取得 `supplier_payment` 集合的类型化仓储，供调用方按自身执行器访问。
        fn supplier_payments(&self) -> SupplierPaymentRepository<'_>;

        /// 从当前数据库取得 `payment_allocation` 集合的类型化仓储，供调用方按自身执行器访问。
        fn payment_allocations(&self) -> PaymentAllocationRepository<'_>;

        /// 从当前数据库取得 `purchase_invoice_allocation` 集合的类型化仓储，供调用方按自身执行器访问。
        fn purchase_invoice_allocations(&self) -> PurchaseInvoiceAllocationRepository<'_>;

        /// 取得应付仓储，供应付建账、付款分配与采购发票分配沿用调用方事务。
        fn payable(&self) -> PayableRepository<'_>;
    }

    impl PayableExt for Database {
        type PayableAccountFilter = PayableAccountFilter;
        type SupplierPaymentFilter = SupplierPaymentFilter;
        type PurchaseInvoiceAllocationFilter = PurchaseInvoiceAllocationFilter;

        fn payable_accounts(&self) -> PayableAccountRepository<'_> {
            PayableAccountRepository::new(self, Self::PAYABLE_ACCOUNTS)
        }

        fn payable_entries(&self) -> PayableEntryRepository<'_> {
            PayableEntryRepository::new(self, Self::PAYABLE_ENTRIES)
        }

        fn payable_entry_offsets(&self) -> PayableEntryOffsetRepository<'_> {
            PayableEntryOffsetRepository::new(self, Self::PAYABLE_ENTRY_OFFSETS)
        }

        fn supplier_payments(&self) -> SupplierPaymentRepository<'_> {
            SupplierPaymentRepository::new(self, Self::SUPPLIER_PAYMENTS)
        }

        fn payment_allocations(&self) -> PaymentAllocationRepository<'_> {
            PaymentAllocationRepository::new(self, Self::PAYMENT_ALLOCATIONS)
        }

        fn purchase_invoice_allocations(&self) -> PurchaseInvoiceAllocationRepository<'_> {
            PurchaseInvoiceAllocationRepository::new(self, Self::PURCHASE_INVOICE_ALLOCATIONS)
        }

        fn payable(&self) -> PayableRepository<'_> {
            PayableRepository::new(self)
        }
    }
}
/// 域 D18 `receivable` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as ReceivableExt>::RECEIVABLE_ACCOUNTS` 等值。
///
/// `invoice` 由 D18 拥有（domains.md §3 唯一跨批次共享聚合），D19 在 P3 通过
/// `invoices()` 访问器复用，禁止复制发票实体或另建访问路径。
mod receivable {
    use mongodb::Database;

    use super::super::receivable::{
        CustomerReceiptFilter, InvoiceFilter, ReceivableAccountFilter, ReceivableRepository,
    };
    use crate::repository::owned::{
        CustomerReceiptRepository, InvoiceRepository, ReceiptAllocationRepository,
        ReceivableAccountRepository, ReceivableEntryOffsetRepository, ReceivableEntryRepository,
        SalesInvoiceAllocationRepository, SalesInvoiceRequestRepository,
    };

    /// 域 D18 仓储访问器。
    pub trait ReceivableExt {
        /// 销项开票申请集合。
        const SALES_INVOICE_REQUESTS: &'static str = "sales_invoice_requests";
        /// 从当前数据库取得返回开票申请拥有仓储，供相关用例复用调用方执行器。
        fn sales_invoice_requests(&self) -> SalesInvoiceRequestRepository<'_>;
        /// `receivable_account` 集合名。
        const RECEIVABLE_ACCOUNTS: &'static str = "receivable_accounts";
        /// `receivable_entry` 集合名。
        const RECEIVABLE_ENTRIES: &'static str = "receivable_entries";
        /// `receivable_entry_offset` 集合名。
        const RECEIVABLE_ENTRY_OFFSETS: &'static str = "receivable_entry_offsets";
        /// `customer_receipt` 集合名。
        const CUSTOMER_RECEIPTS: &'static str = "customer_receipts";
        /// `receipt_allocation` 集合名。
        const RECEIPT_ALLOCATIONS: &'static str = "receipt_allocations";
        /// `invoice` 集合名。
        const INVOICES: &'static str = "invoices";
        /// `sales_invoice_allocation` 集合名。
        const SALES_INVOICE_ALLOCATIONS: &'static str = "sales_invoice_allocations";

        /// 应收往来子账列表筛选条件类型（定义见 `repository::receivable`）。
        type ReceivableAccountFilter;

        /// 客户回款单列表筛选条件类型（定义见 `repository::receivable`）。
        type CustomerReceiptFilter;

        /// 发票列表筛选条件类型（定义见 `repository::receivable`）。
        type InvoiceFilter;

        /// 从当前数据库取得 `receivable_account` 集合的类型化仓储，供调用方按自身执行器访问。
        fn receivable_accounts(&self) -> ReceivableAccountRepository<'_>;

        /// 从当前数据库取得 `receivable_entry` 集合的类型化仓储，供调用方按自身执行器访问。
        fn receivable_entries(&self) -> ReceivableEntryRepository<'_>;

        /// 从当前数据库取得 `receivable_entry_offset` 集合的类型化仓储，供调用方按自身执行器访问。
        fn receivable_entry_offsets(&self) -> ReceivableEntryOffsetRepository<'_>;

        /// 从当前数据库取得 `customer_receipt` 集合的类型化仓储，供调用方按自身执行器访问。
        fn customer_receipts(&self) -> CustomerReceiptRepository<'_>;

        /// 从当前数据库取得 `receipt_allocation` 集合的类型化仓储，供调用方按自身执行器访问。
        fn receipt_allocations(&self) -> ReceiptAllocationRepository<'_>;

        /// 获取 `invoice` 集合的 Repository（D19 通过本访问器复用）。
        fn invoices(&self) -> InvoiceRepository<'_>;

        /// 从当前数据库取得 `sales_invoice_allocation` 集合的类型化仓储，供调用方按自身执行器访问。
        fn sales_invoice_allocations(&self) -> SalesInvoiceAllocationRepository<'_>;

        /// 取得应收仓储，供应收建账、销售发票分配及受账户范围约束的查询使用。
        fn receivable(&self) -> ReceivableRepository<'_>;
    }

    impl ReceivableExt for Database {
        fn sales_invoice_requests(&self) -> SalesInvoiceRequestRepository<'_> {
            SalesInvoiceRequestRepository::new(self, Self::SALES_INVOICE_REQUESTS)
        }
        type ReceivableAccountFilter = ReceivableAccountFilter;
        type CustomerReceiptFilter = CustomerReceiptFilter;
        type InvoiceFilter = InvoiceFilter;

        fn receivable_accounts(&self) -> ReceivableAccountRepository<'_> {
            ReceivableAccountRepository::new(self, Self::RECEIVABLE_ACCOUNTS)
        }

        fn receivable_entries(&self) -> ReceivableEntryRepository<'_> {
            ReceivableEntryRepository::new(self, Self::RECEIVABLE_ENTRIES)
        }

        fn receivable_entry_offsets(&self) -> ReceivableEntryOffsetRepository<'_> {
            ReceivableEntryOffsetRepository::new(self, Self::RECEIVABLE_ENTRY_OFFSETS)
        }

        fn customer_receipts(&self) -> CustomerReceiptRepository<'_> {
            CustomerReceiptRepository::new(self, Self::CUSTOMER_RECEIPTS)
        }

        fn receipt_allocations(&self) -> ReceiptAllocationRepository<'_> {
            ReceiptAllocationRepository::new(self, Self::RECEIPT_ALLOCATIONS)
        }

        fn invoices(&self) -> InvoiceRepository<'_> {
            InvoiceRepository::new(self, Self::INVOICES)
        }

        fn sales_invoice_allocations(&self) -> SalesInvoiceAllocationRepository<'_> {
            SalesInvoiceAllocationRepository::new(self, Self::SALES_INVOICE_ALLOCATIONS)
        }

        fn receivable(&self) -> ReceivableRepository<'_> {
            ReceivableRepository::new(self)
        }
    }
}

pub use command_receipt::FinanceCommandExt;
pub use cost::CostExt;
pub use payable::PayableExt;
pub use receivable::ReceivableExt;
