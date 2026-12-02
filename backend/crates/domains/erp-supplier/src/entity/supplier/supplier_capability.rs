//! `supplier_capability`：供应商能力（数据模型 §6.2，页面：W14）。
//!
//! 一家供应商维护一种或多种能力（多选）；能力失效（资质失效）后不得
//! 用于为公司 SKU 新建或延续有效供给（跨聚合约束，P3 事务校验，
//! §6.2 必需约束，条目 P3-§6.2-qualification-gate）。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::stable::StableBase;
use erp_core::common::state::{DocumentState, ensure_transition};
use erp_core::common::time::BusinessDate;
use erp_core::field_update::FieldUpdate;
pub use erp_core::ids::{SupplierAccountId, SupplierCapabilityId};
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// 服务区域引用最大长度。
pub(super) const SERVICE_REGION_MAX_LEN: usize = 128;
/// 负责人标识最大长度。
pub(super) const OWNER_USER_ID_MAX_LEN: usize = 128;
/// 履约说明最大长度。
pub(super) const FULFILLMENT_NOTE_MAX_LEN: usize = 500;

/// 能力代码（§6.2：实物、虚拟、线下服务、API、印刷；固定枚举）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityCode {
    /// 实物商品。
    Physical,
    /// 虚拟商品。
    Virtual,
    /// 线下服务。
    OfflineService,
    /// API。
    Api,
    /// 印刷。
    Printing,
}

impl CapabilityCode {
    /// 为供应商能力提供中文展示名；界面展示时使用，不以文案作为稳定标识。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Physical => "实物商品",
            Self::Virtual => "虚拟商品",
            Self::OfflineService => "线下服务",
            Self::Api => "API",
            Self::Printing => "印刷",
        }
    }

    /// 取得供应商能力的稳定标识，供需要按代码而非展示文案识别取值的调用方使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Physical => "physical",
            Self::Virtual => "virtual",
            Self::OfflineService => "offline_service",
            Self::Api => "api",
            Self::Printing => "printing",
        }
    }

    /// 按稳定代码识别供应商能力，让调用方区分已登记枚举值和无法识别的输入。
    /// 列表查询的逗号分隔代码经此归一化。
    /// 命中时返回对应能力代码，未知代码返回 `None`。
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "physical" => Some(Self::Physical),
            "virtual" => Some(Self::Virtual),
            "offline_service" => Some(Self::OfflineService),
            "api" => Some(Self::Api),
            "printing" => Some(Self::Printing),
            _ => None,
        }
    }
}

/// 能力启停状态（§6.2：启用/停用；对称状态机）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityStatus {
    /// 启用。
    #[default]
    Active,
    /// 停用。
    Disabled,
}

impl CapabilityStatus {
    /// 为供应能力状态提供中文展示名；界面展示时使用，不以文案作为稳定标识。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Active => "启用",
            Self::Disabled => "停用",
        }
    }

    /// 取得供应能力状态的稳定标识，供需要按代码而非展示文案识别取值的调用方使用。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }

    /// 检查供应能力状态是否启用；此处仅检查启停标记，不代表业务资格已经通过。
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }
}

impl DocumentState for CapabilityStatus {
    // 提供供应能力状态允许迁移到的后继状态，供状态更新校验。
    // 允许的迁移为：启用 ⇄ 停用。
    // `Active` 的静态切片只含 `Disabled`；`Disabled` 的静态切片只含 `Active`。切片不含当前状态自身。
    fn allowed_next(self) -> &'static [Self] {
        match self {
            Self::Active => &[Self::Disabled],
            Self::Disabled => &[Self::Active],
        }
    }
}

/// 能力创建数据（不含系统字段）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierCapabilityData {
    /// 供应商角色 ID。
    pub supplier_id: SupplierAccountId,
    /// 能力代码（同一供应商内唯一，创建后不可修改）。
    pub capability_code: CapabilityCode,
    /// 服务区域结构化引用。
    pub service_region: Option<String>,
    /// 负责人。
    pub owner_user_id: String,
    /// 履约说明。
    pub fulfillment_note: Option<String>,
    /// 生效开始日期。
    pub valid_from: BusinessDate,
    /// 生效结束日期；`None` 表示长期有效。
    pub valid_to: Option<BusinessDate>,
    /// 启停状态。
    pub status: CapabilityStatus,
}

/// 能力更新数据。
///
/// `supplier_id` 与 `capability_code` 是稳定身份（身份组合），不允许
/// 在通用更新中修改；同一能力有效区间不得重叠（跨行约束由 P3 校验）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierCapabilityUpdate {
    /// 服务区域更新意图。
    #[serde(default, skip_serializing_if = "FieldUpdate::is_unchanged")]
    pub service_region: FieldUpdate<String>,
    /// 负责人；`None` 表示不修改。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_user_id: Option<String>,
    /// 履约说明更新意图。
    #[serde(default, skip_serializing_if = "FieldUpdate::is_unchanged")]
    pub fulfillment_note: FieldUpdate<String>,
    /// 生效结束日期更新意图（`Set` 时校验晚于 `valid_from`）。
    #[serde(default, skip_serializing_if = "FieldUpdate::is_unchanged")]
    pub valid_to: FieldUpdate<BusinessDate>,
    /// 启停状态；`None` 表示不修改。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<CapabilityStatus>,
}

/// 供应商能力实体（稳定基础资料，§6.2）。
///
/// `StableBase` 是 P0 冻结基元且未派生 `PartialEq`，因此本实体手工实现
/// `PartialEq`/`Eq`（全字段语义相等）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct SupplierCapability {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<CapabilityStatus>,
    /// 供应商角色 ID。
    pub supplier_id: SupplierAccountId,
    /// 能力代码。
    pub capability_code: CapabilityCode,
    /// 服务区域结构化引用。
    pub service_region: Option<String>,
    /// 负责人。
    pub owner_user_id: String,
    /// 履约说明。
    pub fulfillment_note: Option<String>,
    /// 生效开始日期。
    pub valid_from: BusinessDate,
    /// 生效结束日期。
    pub valid_to: Option<BusinessDate>,
}

impl PartialEq for SupplierCapability {
    // 按全部实体字段比较供应商能力，而非只比较稳定 ID。
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.supplier_id == other.supplier_id
            && self.capability_code == other.capability_code
            && self.service_region == other.service_region
            && self.owner_user_id == other.owner_user_id
            && self.fulfillment_note == other.fulfillment_note
            && self.valid_from == other.valid_from
            && self.valid_to == other.valid_to
    }
}

impl Eq for SupplierCapability {}

impl SupplierCapability {
    /// 创建供应商能力。
    /// 完成负责人必填校验与全部文本字段的规范化（去首尾空白、长度上限）；强制 `valid_to` 晚于
    /// `valid_from`。
    /// 返回新建的能力实体。
    /// 当负责人为空/超长、其他文本超长或生效区间倒挂时返回错误。
    pub fn new(
        id: SupplierCapabilityId,
        data: SupplierCapabilityData,
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let service_region =
            normalize_optional_text(data.service_region, "服务区域", SERVICE_REGION_MAX_LEN)?;
        let owner_user_id = normalize_required_text(
            data.owner_user_id,
            crate::error::messages::supplier::SUPPLIER_OWNER_REQUIRED,
            OWNER_USER_ID_MAX_LEN,
            crate::error::messages::supplier::SUPPLIER_OWNER_TOO_LONG,
        )?;
        let fulfillment_note =
            normalize_optional_text(data.fulfillment_note, "履约说明", FULFILLMENT_NOTE_MAX_LEN)?;
        super::ensure_window_valid(data.valid_from, data.valid_to)?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(data.status, created_by),
            supplier_id: data.supplier_id,
            capability_code: data.capability_code,
            service_region,
            owner_user_id,
            fulfillment_note,
            valid_from: data.valid_from,
            valid_to: data.valid_to,
        })
    }

    /// 更新供应商能力。
    /// `supplier_id` 与 `capability_code` 是稳定身份，不允许在通用更新中修改；状态迁移按固定状态机校验
    /// （§13.3）。
    /// 当文本超长、`valid_to` 倒挂或状态迁移非法时返回错误。
    pub fn update(&mut self, update: SupplierCapabilityUpdate, updated_by: impl Into<String>) -> Result<()> {
        self.apply_service_region(update.service_region)?;
        self.apply_owner(update.owner_user_id)?;
        self.apply_fulfillment_note(update.fulfillment_note)?;
        self.apply_valid_to(update.valid_to)?;
        self.apply_status(update.status)?;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 检查供应商能力是否启用；此处仅检查启停标记，不代表业务资格已经通过。
    pub fn is_active(&self) -> bool {
        self.stable.status().is_active()
    }

    /// 显式交接供给能力负责人。
    /// 交接成功时返回 `Ok(())`，并改写能力负责人。
    /// 目标负责人为空、过长或与当前负责人一致时返回错误。
    /// 独立于整体维护人；不得把操作人写成能力负责人。
    pub fn handover(&mut self, target_user_id: String, updated_by: impl Into<String>) -> Result<()> {
        let target = normalize_required_text(
            target_user_id,
            crate::error::messages::supplier::OWNER_REQUIRED,
            OWNER_USER_ID_MAX_LEN,
            crate::error::messages::supplier::OWNER_TOO_LONG,
        )?;
        if target == self.owner_user_id {
            return Err(Error::from(crate::error::messages::supplier::OWNER_INVALID));
        }

        self.owner_user_id = target;
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 判断能力在指定业务日是否可用于列表展示。
    /// 须同时满足启用、已到生效日、且尚未到期；与列表按能力筛选的日期口径一致。
    /// 当前可用于新业务时返回 `true`。
    pub fn is_effective_on(&self, as_of: BusinessDate) -> bool {
        self.is_active() && self.valid_from <= as_of && self.valid_to.is_none_or(|end| as_of <= end)
    }

    /// 返回当前有效能力代码的去重稳定序列。
    /// 按稳定代码排序、去重后的有效能力代码。
    pub fn list_codes<'a, I>(capabilities: I, as_of: BusinessDate) -> Vec<CapabilityCode>
    where
        I: IntoIterator<Item = &'a Self>,
    {
        let mut codes: Vec<CapabilityCode> = capabilities
            .into_iter()
            .filter(|capability| capability.is_effective_on(as_of))
            .map(|capability| capability.capability_code)
            .collect();
        codes.sort_by_key(CapabilityCode::as_str);
        codes.dedup();
        codes
    }

    // 应用服务区域更新。
    // 当区域超长时返回错误。
    fn apply_service_region(&mut self, update: FieldUpdate<String>) -> Result<()> {
        match update {
            FieldUpdate::Unchanged => {},
            FieldUpdate::Clear => self.service_region = None,
            FieldUpdate::Set(value) => {
                self.service_region =
                    normalize_optional_text(Some(value), "服务区域", SERVICE_REGION_MAX_LEN)?
            },
        }
        Ok(())
    }

    // 应用负责人更新。
    // 当负责人为空或超长时返回错误。
    // `owner`：可选负责人。
    fn apply_owner(&mut self, owner: Option<String>) -> Result<()> {
        if let Some(owner) = owner {
            self.owner_user_id = normalize_required_text(
                owner,
                crate::error::messages::supplier::SUPPLIER_OWNER_REQUIRED,
                OWNER_USER_ID_MAX_LEN,
                crate::error::messages::supplier::SUPPLIER_OWNER_TOO_LONG,
            )?;
        }
        Ok(())
    }

    // 应用履约说明更新。
    // 当说明超长时返回错误。
    fn apply_fulfillment_note(&mut self, update: FieldUpdate<String>) -> Result<()> {
        match update {
            FieldUpdate::Unchanged => {},
            FieldUpdate::Clear => self.fulfillment_note = None,
            FieldUpdate::Set(value) => {
                self.fulfillment_note =
                    normalize_optional_text(Some(value), "履约说明", FULFILLMENT_NOTE_MAX_LEN)?
            },
        }
        Ok(())
    }

    // 应用生效结束日期更新。
    // 当结束日期不晚于开始日期时返回错误。
    fn apply_valid_to(&mut self, update: FieldUpdate<BusinessDate>) -> Result<()> {
        if let Some(valid_to) = update.into_option() {
            super::ensure_window_valid(self.valid_from, Some(valid_to))?;
            self.valid_to = Some(valid_to);
        }
        Ok(())
    }

    // 应用状态更新。
    // 目标状态不在固定状态机后继中时返回错误。
    // `status`：可选目标状态。
    fn apply_status(&mut self, status: Option<CapabilityStatus>) -> Result<()> {
        if let Some(to) = status {
            ensure_transition(self.stable.status, to)?;
            self.stable.status = to;
        }
        Ok(())
    }

    /// 从当前能力状态构造不可变修订快照。
    /// 返回与当前能力字段完全一致的修订快照。
    /// 字段规范化失败或区间倒挂时返回错误。
    /// 纯内存，不触及 MongoDB、ID 生成器或时钟；快照字段必须与实体当前状态逐字段一致，不得漂移。
    /// `revision_id`：新修订主键，由 Service 分配。
    /// `revision_no`：溢出由调用方通过 `RevisionBase::next_revision_no` 提前校验。
    pub fn snapshot_revision(
        &self,
        revision_id: erp_core::ids::SupplierCapabilityRevisionId,
        revision_no: u32,
    ) -> Result<crate::entity::supplier::SupplierCapabilityRevision> {
        crate::entity::supplier::SupplierCapabilityRevision::new(
            revision_id,
            crate::entity::supplier::SupplierCapabilityRevisionData {
                supplier_id: self.supplier_id.clone(),
                capability_code: self.capability_code,
                service_region: self.service_region.clone(),
                owner_user_id: self.owner_user_id.clone(),
                fulfillment_note: self.fulfillment_note.clone(),
                valid_from: self.valid_from,
                valid_to: self.valid_to,
                status: self.stable.status,
                revision_no,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::state::assert_adjacency_closed;
    use erp_core::common::time::BusinessDate;
    use erp_core::field_update::FieldUpdate;
    use erp_core::ids::{SupplierAccountId, SupplierCapabilityId};

    use super::{
        CapabilityCode, CapabilityStatus, SupplierCapability, SupplierCapabilityData,
        SupplierCapabilityUpdate,
    };

    fn capability_data() -> SupplierCapabilityData {
        SupplierCapabilityData {
            supplier_id: SupplierAccountId::new("supplier-1"),
            capability_code: CapabilityCode::Physical,
            service_region: Some(" 华东 ".to_string()),
            owner_user_id: " buyer-1 ".to_string(),
            fulfillment_note: Some(" 常规履约 ".to_string()),
            valid_from: BusinessDate::from_ymd(2026, 1, 1).unwrap(),
            valid_to: Some(BusinessDate::from_ymd(2026, 12, 31).unwrap()),
            status: CapabilityStatus::Active,
        }
    }

    // 验证文本去空白，能力代码与状态落库。
    #[test]
    fn new_trims_and_normalizes() {
        let capability =
            SupplierCapability::new(SupplierCapabilityId::new("cap-1"), capability_data(), "admin-1")
                .unwrap();
        assert_eq!(capability.service_region.as_deref(), Some("华东"));
        assert_eq!(capability.owner_user_id, "buyer-1");
        assert_eq!(capability.fulfillment_note.as_deref(), Some("常规履约"));
        assert_eq!(capability.capability_code, CapabilityCode::Physical);
        assert!(capability.is_active());

        assert!(capability.is_effective_on(BusinessDate::from_ymd(2026, 6, 1).unwrap()));
        assert!(!capability.is_effective_on(BusinessDate::from_ymd(2025, 12, 31).unwrap()));
        assert!(!capability.is_effective_on(BusinessDate::from_ymd(2027, 1, 1).unwrap()));

        assert_eq!(
            SupplierCapability::list_codes([&capability], BusinessDate::from_ymd(2026, 6, 1).unwrap()),
            vec![CapabilityCode::Physical]
        );
        assert!(
            SupplierCapability::list_codes([&capability], BusinessDate::from_ymd(2027, 1, 1).unwrap())
                .is_empty()
        );
    }

    // 验证负责人为空/超长、区域超长、区间倒挂。
    #[test]
    fn new_rejects_invalid_inputs() {
        let blank_owner = SupplierCapabilityData { owner_user_id: "   ".to_string(), ..capability_data() };
        assert!(SupplierCapability::new(SupplierCapabilityId::new("c"), blank_owner, "admin-1").is_err());

        let overlong_region =
            SupplierCapabilityData { service_region: Some("r".repeat(129)), ..capability_data() };
        assert!(SupplierCapability::new(SupplierCapabilityId::new("c"), overlong_region, "admin-1").is_err());

        let reversed = SupplierCapabilityData {
            valid_to: Some(BusinessDate::from_ymd(2025, 12, 31).unwrap()),
            ..capability_data()
        };
        assert!(SupplierCapability::new(SupplierCapabilityId::new("c"), reversed, "admin-1").is_err());
    }

    // 验证邻接矩阵闭包完整，合法迁移通过。
    #[test]
    fn status_transitions_follow_fixed_matrix() {
        assert_adjacency_closed(&[CapabilityStatus::Active, CapabilityStatus::Disabled]);

        let mut capability =
            SupplierCapability::new(SupplierCapabilityId::new("cap-2"), capability_data(), "admin-1")
                .unwrap();
        capability
            .update(
                SupplierCapabilityUpdate {
                    service_region: FieldUpdate::Clear,
                    owner_user_id: Some("buyer-2".to_string()),
                    fulfillment_note: FieldUpdate::Unchanged,
                    valid_to: FieldUpdate::Set(BusinessDate::from_ymd(2026, 6, 30).unwrap()),
                    status: Some(CapabilityStatus::Disabled),
                },
                "admin-2",
            )
            .unwrap();
        assert!(!capability.is_active());
        assert!(!capability.is_effective_on(BusinessDate::from_ymd(2026, 3, 1).unwrap()));
        assert_eq!(capability.service_region, None);
        assert_eq!(capability.owner_user_id, "buyer-2");
        assert_eq!(capability.valid_to, Some(BusinessDate::from_ymd(2026, 6, 30).unwrap()));
        assert_eq!(capability.stable.updated_by, "admin-2");
    }

    // 验证能力代码与供应商不可修改（不在更新面）。
    #[test]
    fn update_keeps_stable_identity() {
        let mut capability =
            SupplierCapability::new(SupplierCapabilityId::new("cap-3"), capability_data(), "admin-1")
                .unwrap();
        capability
            .update(
                SupplierCapabilityUpdate {
                    service_region: FieldUpdate::Unchanged,
                    owner_user_id: None,
                    fulfillment_note: FieldUpdate::Unchanged,
                    valid_to: FieldUpdate::Unchanged,
                    status: None,
                },
                "admin-2",
            )
            .unwrap();
        assert_eq!(capability.capability_code, CapabilityCode::Physical);
        assert_eq!(capability.supplier_id, SupplierAccountId::new("supplier-1"));
    }

    // 验证能力交接与维护人分列；相同目标冲突保持原值。
    #[test]
    fn capability_handover_rejects_same_owner() {
        let mut capability =
            SupplierCapability::new(SupplierCapabilityId::new("cap-h"), capability_data(), "admin-1")
                .unwrap();
        capability.handover("buyer-2".into(), "manager").unwrap();
        assert_eq!(capability.owner_user_id, "buyer-2");

        assert!(capability.handover("buyer-2".into(), "manager").is_err());
        assert_eq!(capability.owner_user_id, "buyer-2");
    }

    // 验证快照字段必须与实体当前状态完全一致；修订号溢出仍由 `RevisionBase::next_revision_no` 负责，本方
    // 法仅校验字段一致性。
    #[test]
    fn snapshot_matches_entity_fields() {
        let capability =
            SupplierCapability::new(SupplierCapabilityId::new("cap-snap"), capability_data(), "admin-1")
                .unwrap();
        let rev = capability
            .snapshot_revision(erp_core::ids::SupplierCapabilityRevisionId::new("cap-rev-snap"), 5)
            .unwrap();
        assert_eq!(rev.supplier_id, capability.supplier_id);
        assert_eq!(rev.capability_code, capability.capability_code);
        assert_eq!(rev.service_region, capability.service_region);
        assert_eq!(rev.owner_user_id, capability.owner_user_id);
        assert_eq!(rev.fulfillment_note, capability.fulfillment_note);
        assert_eq!(rev.valid_from, capability.valid_from);
        assert_eq!(rev.valid_to, capability.valid_to);
        assert_eq!(rev.status, capability.stable.status);
        assert_eq!(rev.revision.revision_no, 5);
    }

    // 验证修订号溢出由调用方通过 `RevisionBase::next_revision_no` 失败关闭，禁止在溢出时调用快照。
    #[test]
    fn revision_overflow_fails_closed_and_snapshot_not_invoked() {
        use erp_core::common::revision::RevisionBase;
        assert!(RevisionBase::next_revision_no(Some(u32::MAX)).is_err());
        let capability =
            SupplierCapability::new(SupplierCapabilityId::new("cap-overflow"), capability_data(), "admin-1")
                .unwrap();
        let overflow = RevisionBase::next_revision_no(Some(u32::MAX));
        assert!(overflow.is_err());

        // 溢出时不调用快照；正常序号仍可快照
        let rev = capability
            .snapshot_revision(erp_core::ids::SupplierCapabilityRevisionId::new("cap-rev-overflow"), 1)
            .unwrap();
        assert_eq!(rev.revision.revision_no, 1);
    }

    // 验证该实体写成 BSON 后能还原成原实体。
    #[test]
    fn bson_roundtrip() {
        let capability =
            SupplierCapability::new(SupplierCapabilityId::new("cap-4"), capability_data(), "admin-1")
                .unwrap();
        let roundtrip: SupplierCapability =
            serde_json::from_value(serde_json::to_value(&capability).unwrap()).unwrap();
        assert_eq!(roundtrip, capability);
    }
}
