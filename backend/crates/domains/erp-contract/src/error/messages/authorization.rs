use crate::Error;

pub(crate) const CONTRACT_KEY_MISSING: &str = "合同主键缺失";
pub(crate) const CONTRACT_QUERY_INVALID: &str = "合同查询凭证的资源、集合或输出不符";
pub(crate) const CONTRACT_REVISION_MISSING: &str = "合同缺少业务版本";
pub(crate) const CONTRACT_SOURCE_INVALID: &str = "合同历史参与来源集合无效";
pub(crate) const CONTRACT_UNSUPPORTED: &str = "合同不支持该授权事实";
pub(crate) const CUSTOMER_NOT_FOUND_OR_INACCESSIBLE: &str = "客户不存在或无权访问";
pub(crate) fn permission_resource_invalid() -> Error {
    Error::ValidationError("权限资源与对象访问器不符".into())
}

pub(crate) const RELATION_CONTRACT_SOURCE_INVALID: &str = "合同本体没有来源授权关系";
