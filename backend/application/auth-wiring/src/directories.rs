//! 身份目录授权实现绑定。
use std::sync::Arc;

use erp_identity::repository::authorization::directories::{DirectoryFacts, DirectoryMapping};
use erp_identity::{AccessFactsPort, AccessMapping, Result};
use erp_permissions::{access_control as access, organization};
use mongodb::Database;

use super::{FactsBindings, MappingBindings};

// 构造组织、查询资格及三个人员目录的完整实现绑定。
// db 为身份数据库；所有读取继续使用调用方执行器。
// 五个资源的共享 Facts，以及组织和人员入口的静态 Mapping。
// 固定模型或资源标识非法时拒绝；构造不执行 I/O。
pub(super) fn bindings(db: Database) -> Result<(FactsBindings, MappingBindings)> {
    let reader: Arc<dyn AccessFactsPort> = DirectoryFacts::shared(db);
    let resources =
        ["org_unit", "person_query_qualification", "business_person", "sales_person", "procurement_person"];
    let facts = resources.into_iter().map(|resource| (resource.into(), reader.clone())).collect();
    let mut mappings: MappingBindings = Vec::new();
    for permission in [
        organization::LIST,
        access::PERSON_DIRECTORY_LIST_BUSINESS_PEOPLE,
        access::PERSON_DIRECTORY_LIST_SALESPEOPLE,
        access::PERSON_DIRECTORY_LIST_PROCUREMENT_PEOPLE,
    ] {
        let mapping: Arc<dyn AccessMapping> = Arc::new(DirectoryMapping::new(permission.resource())?);
        mappings.push((permission, mapping));
    }
    Ok((facts, mappings))
}
