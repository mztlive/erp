//! 为 MongoDB `Database` 实现的供应商仓储访问器。

/// 域 D09 `supplier` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as SupplierExt>::SUPPLIER_ACCOUNTS` 等值。
mod supplier {
    use mongodb::Database;

    use crate::entity::supplier::{
        SupplierCapabilityRevision, SupplierQualificationRevision, SupplierRatingRevision,
    };
    use crate::repository::owned::{
        SupplierAccountRepository, SupplierCapabilityRepository, SupplierCommercialProfileRevisionRepository,
        SupplierProfileCommandRepository, SupplierQualificationCapabilityRepository,
        SupplierQualificationRepository,
    };
    use crate::repository::supplier::SupplierRepository;

    /// 域 D09 仓储访问器。
    pub trait SupplierExt {
        /// `supplier_account` 集合名。
        const SUPPLIER_ACCOUNTS: &'static str = "supplier_accounts";
        /// `supplier_commercial_profile_revision` 集合名。
        const SUPPLIER_COMMERCIAL_PROFILE_REVISIONS: &'static str = "supplier_commercial_profile_revisions";
        /// `supplier_capability` 集合名。
        const SUPPLIER_CAPABILITIES: &'static str = "supplier_capabilities";
        /// `supplier_capability_revision` 集合名。
        const SUPPLIER_CAPABILITY_REVISIONS: &'static str = "supplier_capability_revisions";
        /// `supplier_qualification` 集合名。
        const SUPPLIER_QUALIFICATIONS: &'static str = "supplier_qualifications";
        /// `supplier_qualification_revision` 集合名。
        const SUPPLIER_QUALIFICATION_REVISIONS: &'static str = "supplier_qualification_revisions";
        /// `supplier_qualification_capability` 集合名。
        const SUPPLIER_QUALIFICATION_CAPABILITIES: &'static str = "supplier_qualification_capabilities";
        /// `supplier_rating_revision` 集合名。
        const SUPPLIER_RATING_REVISIONS: &'static str = "supplier_rating_revisions";
        /// `supplier_profile_command` 根级命令去重结果集合名。
        const SUPPLIER_PROFILE_COMMANDS: &'static str = "supplier_profile_commands";

        /// 用当前数据库打开 `supplier_account` 集合仓储。
        /// 返回 `SupplierAccountRepository<'_>`。
        fn supplier_accounts(&self) -> SupplierAccountRepository<'_>;

        /// 用当前数据库打开 `supplier_commercial_profile_revision` 集合仓储，供追加与读取历史修订。
        /// 返回 `SupplierCommercialProfileRevisionRepository<'_>`。
        fn supplier_commercial_profile_revisions(&self) -> SupplierCommercialProfileRevisionRepository<'_>;

        /// 用当前数据库打开 `supplier_capability` 集合仓储。
        /// 返回 `SupplierCapabilityRepository<'_>`。
        fn supplier_capabilities(&self) -> SupplierCapabilityRepository<'_>;

        /// 用当前数据库打开 `supplier_capability_revision` 集合仓储，供追加与读取历史修订。
        /// 返回 `persistence_core::Repository<'_, crate::entity::supplier::SupplierCapabilityRevision>`。
        fn supplier_capability_revisions(
            &self,
        ) -> persistence_core::Repository<'_, SupplierCapabilityRevision>;

        /// 用当前数据库打开 `supplier_qualification` 集合仓储。
        /// 返回 `SupplierQualificationRepository<'_>`。
        fn supplier_qualifications(&self) -> SupplierQualificationRepository<'_>;

        /// 用当前数据库打开 `supplier_qualification_revision` 集合仓储，供追加与读取历史修订。
        /// 返回 `persistence_core::Repository<'_, crate::entity::supplier::SupplierQualificationRevision>`。
        fn supplier_qualification_revisions(
            &self,
        ) -> persistence_core::Repository<'_, SupplierQualificationRevision>;

        /// 用当前数据库打开 `supplier_qualification_capability` 集合仓储，供查询或写入资质与能力的关联。
        /// 返回 `SupplierQualificationCapabilityRepository<'_>`。
        fn supplier_qualification_capabilities(&self) -> SupplierQualificationCapabilityRepository<'_>;

        /// 用当前数据库打开 `supplier_rating_revision` 集合仓储，供追加与读取历史修订。
        /// 返回 `persistence_core::Repository<'_, crate::entity::supplier::SupplierRatingRevision>`。
        fn supplier_rating_revisions(&self) -> persistence_core::Repository<'_, SupplierRatingRevision>;

        /// 获取供应商资料根级命令去重仓储。
        /// 返回 `SupplierProfileCommandRepository<'_>`。
        fn supplier_profile_commands(&self) -> SupplierProfileCommandRepository<'_>;

        /// 获取承载跨集合事务写入的域专用仓储。
        /// 返回 `SupplierRepository` 实例。
        fn supplier(&self) -> SupplierRepository<'_>;
    }

    impl SupplierExt for Database {
        fn supplier_accounts(&self) -> SupplierAccountRepository<'_> {
            SupplierAccountRepository::new(self, Self::SUPPLIER_ACCOUNTS)
        }

        fn supplier_commercial_profile_revisions(&self) -> SupplierCommercialProfileRevisionRepository<'_> {
            SupplierCommercialProfileRevisionRepository::new(
                self,
                Self::SUPPLIER_COMMERCIAL_PROFILE_REVISIONS,
            )
        }

        fn supplier_capabilities(&self) -> SupplierCapabilityRepository<'_> {
            SupplierCapabilityRepository::new(self, Self::SUPPLIER_CAPABILITIES)
        }

        fn supplier_capability_revisions(
            &self,
        ) -> persistence_core::Repository<'_, SupplierCapabilityRevision> {
            persistence_core::Repository::new(self, Self::SUPPLIER_CAPABILITY_REVISIONS)
        }

        fn supplier_qualifications(&self) -> SupplierQualificationRepository<'_> {
            SupplierQualificationRepository::new(self, Self::SUPPLIER_QUALIFICATIONS)
        }

        fn supplier_qualification_revisions(
            &self,
        ) -> persistence_core::Repository<'_, SupplierQualificationRevision> {
            persistence_core::Repository::new(self, Self::SUPPLIER_QUALIFICATION_REVISIONS)
        }

        fn supplier_qualification_capabilities(&self) -> SupplierQualificationCapabilityRepository<'_> {
            SupplierQualificationCapabilityRepository::new(self, Self::SUPPLIER_QUALIFICATION_CAPABILITIES)
        }

        fn supplier_rating_revisions(&self) -> persistence_core::Repository<'_, SupplierRatingRevision> {
            persistence_core::Repository::new(self, Self::SUPPLIER_RATING_REVISIONS)
        }

        fn supplier_profile_commands(&self) -> SupplierProfileCommandRepository<'_> {
            SupplierProfileCommandRepository::new(self, Self::SUPPLIER_PROFILE_COMMANDS)
        }

        fn supplier(&self) -> SupplierRepository<'_> {
            SupplierRepository::new(self)
        }
    }
}

pub use supplier::SupplierExt;
