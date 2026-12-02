//! `product_brand` 商品品牌（数据模型 §6.3，稳定字典）。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::Result;
use erp_core::common::stable::StableBase;
use erp_core::ids::{FileAssetId, ProductBrandId};
use erp_core::validation::normalize_required_text;
use serde::{Deserialize, Serialize};

use crate::entity::catalog::status::EnableStatus;

/// 品牌代码最大长度。
const CODE_MAX_LEN: usize = 64;
/// 品牌名称最大长度。
const NAME_MAX_LEN: usize = 128;

/// 商品品牌创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProductBrandData {
    /// 稳定品牌代码（唯一，创建后不可修改）。
    pub brand_code: String,
    /// 品牌名称。
    pub name: String,
    /// 启停状态。
    pub status: EnableStatus,
    /// 品牌 Logo（已登记受控文件，D05；可空）。
    pub logo_file_asset_id: Option<FileAssetId>,
}

impl ProductBrandData {
    /// 以稳定品牌代码与品牌名称构造创建数据，状态缺省为启用。
    pub fn new(brand_code: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            brand_code: brand_code.into(),
            name: name.into(),
            status: EnableStatus::Active,
            logo_file_asset_id: None,
        }
    }

    /// 设置品牌 Logo。
    ///
    /// `logo_file_asset_id` 为已登记受控文件。
    pub fn with_logo_file_asset_id(mut self, logo_file_asset_id: FileAssetId) -> Self {
        self.logo_file_asset_id = Some(logo_file_asset_id);
        self
    }
}

/// 商品品牌更新数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ProductBrandUpdate {
    /// 品牌名称；`None` 表示不修改。
    pub name: Option<String>,
    /// 启停状态；`None` 表示不修改。
    pub status: Option<EnableStatus>,
    /// 品牌 Logo（已登记受控文件，D05）；`None` 表示不修改。
    pub logo_file_asset_id: Option<Option<FileAssetId>>,
}

/// 商品品牌实体（稳定基础资料，数据模型 §6.3）。
///
/// `StableBase` 是 P0 冻结基元且未派生 `PartialEq`，因此本实体手工实现
/// `PartialEq`/`Eq`（全字段语义相等）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct ProductBrand {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<EnableStatus>,
    /// 稳定品牌代码（创建后不可修改）。
    pub brand_code: String,
    /// 品牌名称。
    pub name: String,
    /// 品牌 Logo（已登记受控文件，D05）。
    pub logo_file_asset_id: Option<FileAssetId>,
}

impl PartialEq for ProductBrand {
    // 逐字段比较品牌，仅持有相同标识不视为内容相等。
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.brand_code == other.brand_code
            && self.name == other.name
            && self.logo_file_asset_id == other.logo_file_asset_id
    }
}

impl Eq for ProductBrand {}

impl ProductBrand {
    /// 创建商品品牌。
    ///
    /// 完成 brand_code/name 的校验与规范化（去首尾空白、非空、长度上限）。
    ///
    /// 当 brand_code/name 为空或超长时返回错误。
    ///
    /// - `id`：实体主键（`erp_core::ids::ProductBrandId`）。
    /// - `created_by`：创建人（账号或系统身份）。
    pub fn new(id: ProductBrandId, data: ProductBrandData, created_by: impl Into<String>) -> Result<Self> {
        let brand_code = normalize_required_text(
            data.brand_code,
            crate::error::messages::catalog::PRODUCT_BRAND_NORMALIZE_REQUIRED_TEXT,
            CODE_MAX_LEN,
            crate::error::messages::catalog::BRAND_CODE_TOO_LONG,
        )?;
        let name = normalize_required_text(
            data.name,
            crate::error::messages::catalog::BRAND_NAME_REQUIRED,
            NAME_MAX_LEN,
            crate::error::messages::catalog::BRAND_NAME_TOO_LONG,
        )?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(data.status, created_by),
            brand_code,
            name,
            logo_file_asset_id: data.logo_file_asset_id,
        })
    }

    /// 更新商品品牌。
    ///
    /// 复用 `new` 的校验规则；`brand_code` 是稳定代码，不允许在通用更新中修改。
    ///
    /// 当更新字段校验失败时返回错误。
    pub fn update(&mut self, update: ProductBrandUpdate, updated_by: impl Into<String>) -> Result<()> {
        if let Some(name) = update.name {
            self.name = normalize_required_text(
                name,
                crate::error::messages::catalog::BRAND_NAME_REQUIRED,
                NAME_MAX_LEN,
                crate::error::messages::catalog::BRAND_NAME_TOO_LONG,
            )?;
        }
        if let Some(status) = update.status {
            self.stable.status = status;
        }
        if let Some(logo_file_asset_id) = update.logo_file_asset_id {
            self.logo_file_asset_id = logo_file_asset_id;
        }
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 读取品牌的启用标记，供调用方过滤停用记录。
    pub fn is_active(&self) -> bool {
        self.stable.status().is_active()
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::state::{assert_adjacency_closed, ensure_transition};
    use erp_core::ids::ProductBrandId;

    use super::*;

    fn data() -> ProductBrandData {
        ProductBrandData {
            brand_code: " BR-001 ".to_string(),
            name: " 山姆自营 ".to_string(),
            status: EnableStatus::Active,
            logo_file_asset_id: Some(FileAssetId::new("asset-logo-1")),
        }
    }

    // 字段 去除首尾空白，状态与审计人按请求保存。
    #[test]
    fn new_trims_and_normalizes_fields() {
        let brand = ProductBrand::new(ProductBrandId::new("brand-1"), data(), "admin-1").unwrap();

        assert_eq!(brand.brand_code, "BR-001");
        assert_eq!(brand.name, "山姆自营");
        assert_eq!(brand.stable.status(), EnableStatus::Active);
        assert_eq!(brand.logo_file_asset_id, Some(FileAssetId::new("asset-logo-1")));
        assert!(brand.is_active());
    }

    // 商品品牌的必填字段为空或超长时均应拒绝创建。
    #[test]
    fn new_rejects_empty_and_overlong_fields() {
        let empty_code = ProductBrandData { brand_code: "   ".to_string(), ..data() };
        assert!(ProductBrand::new(ProductBrandId::new("brand-1"), empty_code, "admin-1").is_err());

        let overlong_name = ProductBrandData { name: "n".repeat(129), ..data() };
        assert!(ProductBrand::new(ProductBrandId::new("brand-1"), overlong_name, "admin-1").is_err());
    }

    // 更新时修改名称与状态并更新审计人。
    #[test]
    fn update_applies_fields_and_preserves_code() {
        let mut brand = ProductBrand::new(ProductBrandId::new("brand-1"), data(), "admin-1").unwrap();

        brand
            .update(
                ProductBrandUpdate {
                    name: Some(" 新品牌 ".to_string()),
                    status: Some(EnableStatus::Disabled),
                    logo_file_asset_id: Some(None),
                },
                "admin-2",
            )
            .unwrap();

        assert_eq!(brand.name, "新品牌");
        assert!(!brand.is_active());
        assert_eq!(brand.logo_file_asset_id, None);
        assert_eq!(brand.brand_code, "BR-001");
        assert_eq!(brand.stable.updated_by, "admin-2");
    }

    // 锁定商品品牌启停的正向、反向与幂等迁移，防止状态表缺边。
    #[test]
    fn status_transitions_follow_document_state() {
        assert!(ensure_transition(EnableStatus::Active, EnableStatus::Disabled).is_ok());
        assert_adjacency_closed(&[EnableStatus::Active, EnableStatus::Disabled]);
    }
}
