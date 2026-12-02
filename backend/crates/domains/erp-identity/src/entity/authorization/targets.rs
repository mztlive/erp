use std::collections::BTreeSet;

use erp_core::validation::normalize_required_text_ref;

use super::ObjectFacts;
#[cfg(test)]
use crate::Error;
use crate::Result;

/// 当前操作待核验的记录身份；账号的记录授权范围须另行取证。
#[derive(Debug, Clone)]
pub struct ResourceTargets(
    // 经输入校验、去重并按 ID 排序的目标集合。
    BTreeSet<String>,
);
impl ResourceTargets {
    /// 取证后核对非空目标集；缺失、重复、额外或资源错配的根对象均使整次检查失败。
    pub(crate) fn ensure_objects(&self, resource: &str, objects: &[ObjectFacts]) -> Result<()> {
        let mut seen = BTreeSet::new();
        if self.0.is_empty()
            || objects.len() != self.0.len()
            || objects.iter().any(|object| {
                object.resource != resource
                    || !self.0.contains(object.id.as_str())
                    || !seen.insert(object.id.as_str())
            })
        {
            return Err(crate::error::messages::authorization::object_not_found());
        }
        Ok(())
    }
    /// 校验并去重服务端确认的完整目标，去重前最多接收 1000 项。
    /// 每个 ID 必须非空、最多 128 个字符且无首尾空白；空集可构造，记录授权查询会跳过空集。
    pub fn new(ids: &[&str]) -> Result<Self> {
        if ids.len() > 1000 {
            return Err(crate::error::messages::authorization::ids_len_invalid());
        }
        let mut targets = BTreeSet::new();
        for id in ids {
            if normalize_required_text_ref(
                id,
                crate::error::messages::shared::NORMALIZE_REQUIRED_TEXT_REF_ID_NORMALIZE_REQUIRED_TEXT_REF,
                128,
                crate::error::messages::shared::NEW_NORMALIZE_REQUIRED_TEXT_REF,
            )? != *id
            {
                return Err(crate::error::messages::shared::normalize_required_text_ref_id_invalid());
            }
            targets.insert((*id).to_owned());
        }
        Ok(Self(targets))
    }
    /// 借用去重后的目标 ID，供本次事实读取和身份核对使用。
    pub fn ids(&self) -> &BTreeSet<String> {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 验证输入规模和 ID 格式限制，以及去重后保留空集合的行为。
    #[test]
    fn targets_are_bounded_normalized_and_deduplicated() {
        assert_eq!(
            ResourceTargets::new(&["b", "a", "a"]).unwrap().ids(),
            &BTreeSet::from(["a".into(), "b".into()])
        );
        assert!(ResourceTargets::new(&[" a"]).is_err());
        assert!(ResourceTargets::new(&[""]).is_err());
        assert!(ResourceTargets::new(&vec!["a"; 1001]).is_err());
        assert!(ResourceTargets::new(&[]).unwrap().ids().is_empty());
    }

    // 验证根对象必须与非空目标集完全对应，资源类型也须一致。
    #[test]
    fn complete_roots_reject_missing_extra_duplicate_and_wrong_resource() {
        let targets = ResourceTargets::new(&["a", "b"]).unwrap();
        let a = ObjectFacts { resource: "order".into(), id: "a".into(), ..Default::default() };
        let b = ObjectFacts { id: "b".into(), ..a.clone() };
        assert!(targets.ensure_objects("order", &[b.clone(), a.clone()]).is_ok());
        let extra = ObjectFacts { id: "extra".into(), ..a.clone() };
        for objects in [
            vec![a.clone()],
            vec![a.clone(), a.clone()],
            vec![a.clone(), b.clone(), extra.clone()],
            vec![a.clone(), extra],
        ] {
            assert!(matches!(
                targets.ensure_objects("order", &objects),
                Err(Error::NotFound(message)) if message == "对象不存在或必要目标不完整"
            ));
        }
        assert!(targets.ensure_objects("customer", &[a, b]).is_err());
        assert!(ResourceTargets::new(&[]).unwrap().ensure_objects("order", &[]).is_err());
    }
}
