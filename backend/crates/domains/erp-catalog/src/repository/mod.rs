//! Catalog MongoDB repositories and accessors.

pub mod catalog;
pub mod extensions;
/// Collection-scoped aliases for [`persistence_core::Repository`].
///
/// Domain-specific methods are extension traits on the generic repository.
pub mod owned {
    use persistence_core::Repository;

    use crate::entity::catalog::sku_barcode_claim::SkuBarcodeClaim;

    pub type ProductRepository<'a> = persistence_core::Repository<'a, crate::entity::catalog::Product>;
    pub type ProductBrandRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::ProductBrand>;
    pub type ProductCategoryRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::ProductCategory>;
    pub type ProductCategoryAttributeRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::ProductCategoryAttribute>;
    pub type ProductRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::ProductRevision>;
    pub type ProductRevisionMediaRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::ProductRevisionMedia>;
    pub type SkuRepository<'a> = persistence_core::Repository<'a, crate::entity::catalog::Sku>;
    pub type SkuAttributeRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::SkuAttribute>;
    pub type SkuAttributeValueRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::SkuAttributeValue>;
    pub type SkuRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::SkuRevision>;
    pub type SkuBarcodeClaimRepository<'a> = Repository<'a, SkuBarcodeClaim>;
    pub type UnitOfMeasureRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::UnitOfMeasure>;
    pub type VoucherCategoryProfileRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::catalog::VoucherCategoryProfileRevision>;
}
/// Extension traits for collection repositories.
pub mod prelude {
    pub use super::catalog::{
        ProductBrandRepositoryExt, ProductBrandRepositoryImportLookupExt, ProductCategoryRepositoryExt,
        ProductCategoryRepositoryImportLookupExt, ProductCategoryRepositoryParentChainExt,
        ProductRepositoryExt, ProductRepositoryImportLookupExt, ProductRevisionMediaRepositoryExt,
        ProductRevisionRepositoryExt, SkuAttributeRepositoryExt, SkuAttributeValueRepositoryExt,
        SkuRepositoryExt, SkuRevisionRepositoryExt, UnitOfMeasureRepositoryExt,
        UnitOfMeasureRepositoryImportLookupExt, VoucherCategoryProfileRevisionRepositoryExt,
    };
}

pub use catalog::{
    CatalogReadScope, CatalogRepository, CategoryParentChainFact, ProductBrandFilter, ProductBrandRow,
    ProductCategoryAttributeFilter, ProductCategoryFilter, ProductCategoryRow, ProductFilter,
    ProductListingSummary, ProductRevisionFilter, ProductRevisionRow, ProductRow,
    SELLABLE_SKU_PROJECTION_VERSION, SellableSkuFilter, SellableSkuProjectionState,
    SellableSkuProjectionStore, SellableSkuRow, SellableSort, SellableSortField, SkuAttributeFilter,
    SkuAttributeRow, SkuAttributeValueFilter, SkuAttributeValueRow, SkuFilter, SkuRevisionFilter,
    SkuRevisionRow, SkuRow, UnitOfMeasureFilter, UnitOfMeasureRow, VoucherCategoryProfileRevisionFilter,
    VoucherCategoryProfileRevisionRow, sku_is_listed_expr,
};
pub use extensions::CatalogExt;
pub use owned::{
    ProductBrandRepository, ProductCategoryAttributeRepository, ProductCategoryRepository, ProductRepository,
    ProductRevisionMediaRepository, ProductRevisionRepository, SkuAttributeRepository,
    SkuAttributeValueRepository, SkuRepository, SkuRevisionRepository, UnitOfMeasureRepository,
    VoucherCategoryProfileRevisionRepository,
};
pub use prelude::{
    ProductBrandRepositoryExt, ProductBrandRepositoryImportLookupExt, ProductCategoryRepositoryExt,
    ProductCategoryRepositoryImportLookupExt, ProductCategoryRepositoryParentChainExt, ProductRepositoryExt,
    ProductRepositoryImportLookupExt, ProductRevisionMediaRepositoryExt, ProductRevisionRepositoryExt,
    SkuAttributeRepositoryExt, SkuAttributeValueRepositoryExt, SkuRepositoryExt, SkuRevisionRepositoryExt,
    UnitOfMeasureRepositoryExt, UnitOfMeasureRepositoryImportLookupExt,
    VoucherCategoryProfileRevisionRepositoryExt,
};

pub mod handover_receipt;
