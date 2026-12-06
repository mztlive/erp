//! CSV case IDs with reviewed fixture and assertion contracts.

use super::{
    Contracts, brand_lifecycle, bulk, catalog, catalog_assets, catalog_imports, customer, customer_center,
    customer_imports, dictionary, documents, legacy, legacy_history, legacy_more, parties, party_supplement,
    products, quality, quality_mixed, sellable, settlement, source, source_diff,
};

pub(super) const GROUPS: &[Contracts] = &[
    (
        "catalog",
        catalog::run,
        &[
            ("TC_216", r#"success=true，data.items 按分类条件分页，包含预置分类，total 反映命中总数"#),
            ("TC_217", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_218", r#"success=true，data 保存商品分类名称、业务类型及初始版本，后续查询可见"#),
            ("TC_219", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 name"#),
            ("TC_220", r#"success=true，data.name 为新名称，版本递增"#),
            ("TC_221", r#"success=false，code=CONFLICT，分类名称与版本保持原值"#),
            ("TC_222", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_223", r#"success=true，data.parent_category_id 为新父分类，分类树保持无环"#),
            ("TC_224", r#"success=false，code=BUSINESS_RULE_BLOCKED，父分类关系保持不变"#),
            ("TC_225", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_226", r#"success=true，data=null，后续按启用状态查询时已删除分类不可见"#),
            ("TC_227", r#"success=false，code=BUSINESS_RULE_BLOCKED，父子分类仍可查询"#),
            (
                "TC_228",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_229", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_230", r#"success=true，data 包含 id、status、version，复查业务数据反映本次操作"#),
            ("TC_231", r#"success=false，code=CONFLICT，原品牌未被覆盖"#),
            ("TC_232", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 name"#),
            ("TC_234", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 request_id"#),
            ("TC_238", r#"success=true，data 包含 id、status、version，复查业务数据反映本次操作"#),
            ("TC_239", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_242", r#"success=true，data=null，复查业务对象反映本次操作"#),
            (
                "TC_243",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_244", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_245", r#"success=true，data 返回单位代码、符号与数量精度，列表可查询"#),
            ("TC_246", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 unit_code"#),
            ("TC_247", r#"success=true，data 包含 id、status、version，复查业务数据反映本次操作"#),
            ("TC_248", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_249", r#"success=true，data=null，复查业务对象反映本次操作"#),
        ],
    ),
    (
        "customer",
        customer::run,
        &[
            ("TC_405", r#"success=true，data 返回客户档案和关联主体，后续按幂等键可查同一保存结果"#),
            (
                "TC_406",
                r#"相同账号先成功保存同一载荷再重试。success=true，返回首次客户和主体身份，仅存在一份记录"#,
            ),
            ("TC_407", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key"#),
            ("TC_408", r#"success=true，data 返回对应的业务数据"#),
            ("TC_411", r#"success=true，前置为当前主体及客户版本，data 返回更新后的客户与主体资料及新版本"#),
            ("TC_412", r#"success=false，code=CONFLICT，原客户资料未变更"#),
            ("TC_413", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key"#),
            ("TC_414", r#"success=true，data 返回本账号同一幂等命令的保存结果，关联原客户与主体"#),
            (
                "TC_415",
                r#"success=true，前置为有揭示权限的当前账号从客户详情取得有效 reveal_token，data 返回该字段完整值"#,
            ),
            ("TC_416", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 reveal_token"#),
            ("TC_418", r#"success=false，code=INVALID_REQUEST，提示请使用专用查询入口"#),
            ("TC_419", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_421", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_423", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_424", r#"success=true，data 返回绑定既有主体的客户账户，编号和生效日期与请求一致"#),
            ("TC_425", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 party_id"#),
            ("TC_426", r#"success=true，data 返回对应的业务数据"#),
            ("TC_427", r#"success=true，data.status=disabled，data 反映版本递增"#),
            ("TC_428", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_429", r#"success=true，data=null，复查已删除客户不会进入可选集合"#),
            ("TC_431", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 request_id"#),
            ("TC_433", r#"success=false，code=QUERY_INVALID，提示 status 格式错误"#),
            (
                "TC_434",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_435", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_438", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 action"#),
            (
                "TC_2089",
                r#"success=false，code=CONFLICT，同账号用原幂等键成功提交后改变法定名称，提示命令已用于不同内容，保持原档案"#,
            ),
            (
                "TC_2090",
                r#"success=true，预置联系人手机、详细地址或银行账户，详情中对应字段脱敏，持有揭示权限的调用人得到短期令牌"#,
            ),
            (
                "TC_2091",
                r#"success=false，code=PERMISSION_DENIED，使用可登录但缺少敏感揭示功能资格的账号，返回拒绝，正文不含完整字段值"#,
            ),
            ("TC_2094", r#"success=true，data.items=[]，data.total=0，成功返回空分页"#),
            (
                "TC_2096",
                r#"success=false，code=QUERY_INVALID，显式空 owner_user_ids 不能被解释为查询所有人员"#,
            ),
            ("TC_2097", r#"success=true，data.items=[]，data.total=0，成功返回空分页"#),
        ],
    ),
    (
        "document_registry",
        documents::run,
        &[
            ("TC_467", r#"success=true，data.items 包含已登记且匹配的销售单，返回分页信息"#),
            ("TC_468", r#"success=false，code=INVALID_REQUEST，提示排序字段无效"#),
            (
                "TC_469",
                r#"success=true，data.id、document_type、document_no 与请求相符，返回 version 和 created_at"#,
            ),
            ("TC_470", r#"success=true，前置已登记同 ID、类型和编号，返回原记录，列表中仅一条"#),
            (
                "TC_471",
                r#"success=false，code=INVALID_REQUEST，fieldErrors.document_no 提示单据编号不能为空"#,
            ),
            ("TC_472", r#"success=false，code=NOT_FOUND，外部身份映射不存在"#),
            ("TC_473", r#"success=true，data.id 匹配路径，单据类型和编号与登记值相符"#),
            ("TC_474", r#"success=false，code=NOT_FOUND，单据注册不存在"#),
            ("TC_475", r#"success=true，data.items 仅含该单据的提交动作，返回分页信息"#),
            ("TC_476", r#"success=false，code=QUERY_INVALID，查询条件格式不正确"#),
            ("TC_477", r#"success=true，data 返回单据、动作、前后状态和备注，actor_id 与认证操作者一致"#),
            ("TC_478", r#"success=false，code=NOT_FOUND，目标单据未登记，流程动作未创建"#),
            ("TC_479", r#"success=true，data 数组包含该单据两种方向的关联且保留类型和方向"#),
            ("TC_480", r#"success=true，data=[]"#),
            (
                "TC_481",
                r#"success=true，data 返回关系 ID、from_document_id、to_document_id 和 relation_type=CHANGES"#,
            ),
            ("TC_482", r#"success=false，code=BUSINESS_RULE_BLOCKED，提示单据不能与自己建立关系"#),
            ("TC_483", r#"success=false，code=NOT_FOUND，目标单据未登记，关系未创建"#),
            (
                "TC_484",
                r#"success=true，data 数组中 participant_user_id 与查询值一致，保留参与角色和姓名快照"#,
            ),
            ("TC_485", r#"success=false，code=QUERY_INVALID，user_id 为必填查询参数"#),
            (
                "TC_486",
                r#"success=true，data 返回单据、owner_sales、参与人 ID 和姓名快照，recorded_by 等于认证操作者 ID"#,
            ),
            ("TC_487", r#"success=false，code=INVALID_REQUEST，fieldErrors.participant_name 提示不能为空"#),
            ("TC_2157", r#"success=true，前置已登记包含 IT-SO- 测试编号的单据，匹配条目可见"#),
            ("TC_2158", r#"success=false，code=INVALID_REQUEST，fieldErrors.page_size 返回允许范围"#),
            ("TC_2159", r#"success=false，code=QUERY_INVALID，document_type 无法解析"#),
            ("TC_2160", r#"success=true，data.id 非空，提供的类型与编号被登记"#),
            ("TC_2161", r#"success=true，映射存在，业务单据登记成功，返回单据 ID"#),
            ("TC_2162", r#"success=false，code=INVALID_REQUEST，fieldErrors.id 提示编号过长"#),
            ("TC_2163", r#"success=false，code=CONFLICT，前置已存在原类型和编号，唯一约束拒绝重复登记"#),
            ("TC_2164", r#"success=false，code=INVALID_REQUEST，排序方向只接受 asc 或 desc"#),
            (
                "TC_2165",
                r#"success=false，code=INVALID_REQUEST，fieldErrors.from_status 提示状态必填，未追加动作"#,
            ),
            (
                "TC_2166",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，状态代码不符合大写字母、数字、下划线格式，未追加动作"#,
            ),
            ("TC_2167", r#"success=false，code=BUSINESS_RULE_BLOCKED，缺少结构化审批上下文，未追加动作"#),
            ("TC_2168", r#"success=false，code=BUSINESS_RULE_BLOCKED，缺少结构化定义绑定上下文，未追加动作"#),
            ("TC_2169", r#"success=false，code=CONFLICT，前置同方向同类型关系已存在，关系数不增加"#),
            (
                "TC_2170",
                r#"success=false，code=REQUEST_FIELD_INVALID，relation_type 须使用已登记的大写下划线值"#,
            ),
            ("TC_2171", r#"success=false，code=INVALID_REQUEST，提示选择人员"#),
            ("TC_2172", r#"success=true，data.participant_role=co_sales，记录人来自当前认证身份"#),
            ("TC_2173", r#"success=false，code=NOT_FOUND，未写入参与记录"#),
            (
                "TC_2174",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 business_document:list，请求被拒绝"#,
            ),
            (
                "TC_2175",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 business_document:detail，请求被拒绝"#,
            ),
            (
                "TC_2176",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 business_document:create，未写入单据"#,
            ),
            (
                "TC_2177",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 workflow_action:list，请求被拒绝"#,
            ),
            (
                "TC_2178",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 workflow_action:create，未追加动作"#,
            ),
            (
                "TC_2179",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 document_relation:list，请求被拒绝"#,
            ),
            (
                "TC_2180",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 document_relation:create，未新增关系"#,
            ),
            (
                "TC_2181",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 document_participant:list，请求被拒绝"#,
            ),
            (
                "TC_2182",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 document_participant:create，参与记录未写入"#,
            ),
        ],
    ),
    (
        "legacy_import",
        legacy::run,
        &[
            ("TC_652", r#"success=true，data.items 列出匹配批次并返回来源名称和分页信息"#),
            ("TC_653", r#"success=false，code=QUERY_INVALID，起始基准日无法解析"#),
            (
                "TC_654",
                r#"success=true，前置存在来源系统，data.status=pending_validation，total_rows=1，返回批次 ID 和 background_job_id"#,
            ),
            ("TC_655", r#"success=true，前置已按同一载荷创建，返回原批次和后台任务 ID，导入行数仍为 1"#),
            (
                "TC_656",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示来源行标识重复，批次、后台任务和行均未保存"#,
            ),
            (
                "TC_657",
                r#"success=true，data.id 匹配路径，返回来源、导入规则版本、状态、行统计和后台任务关联"#,
            ),
            ("TC_658", r#"success=false，code=NOT_FOUND，导入批次不存在"#),
            (
                "TC_659",
                r#"success=true，data.items 的 batch_id、import_status 与条件一致，返回各行 source_object_type 和分页信息"#,
            ),
            ("TC_660", r#"success=false，code=QUERY_INVALID，导入行状态不合法"#),
            ("TC_2400", r#"success=true，预置区间边界和区间外批次，只返回范围内的基准日"#),
            ("TC_2401", r#"success=false，code=INVALID_REQUEST，返回排序字段不可用"#),
            (
                "TC_2402",
                r#"success=false，code=INVALID_REQUEST，fieldErrors.rows 指出导入行数量下限，未写入批次及任务"#,
            ),
            (
                "TC_2404",
                r#"预置三个不同的有效资产。创建响应中 successful_sanitized_file_asset_id、success_manifest_file_asset_id、failure_diagnostic_file_asset_id 分别等于请求的成功包、清单、诊断包 ID。另发 GET /admin/legacy-import-batches/{返回的批次ID}，三字段逐一等于原 ID，只有一个批次、一条源行和一个后台任务。"#,
            ),
            (
                "TC_2405",
                r#"先按 TC_654 成功提交来源行 1，记录批次 ID、版本和任务 ID。本次同号改成合法来源行 2，期望 409 冲突；回读原批次版本及任务 ID 均不变，明细仍只有行 1，未新增任务。完全相同的请求仍按 TC_655 重放成功。"#,
            ),
            ("TC_2407", r#"success=false，code=NOT_FOUND，无法给不存在的批次返回普通空页"#),
            ("TC_2408", r#"success=true，预置同批次内不同来源行键及另一批次同名行键，仅返回该批次的匹配行"#),
            ("TC_2409", r#"success=false，code=INVALID_REQUEST，fieldErrors.results 提示至少一条结果"#),
            ("TC_2417", r#"success=false，code=BUSINESS_RULE_BLOCKED，无此确认范围，未改变批次或产生工作项"#),
            (
                "TC_2418",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，前置需要 SALES 的 CUSTOMER 批次且规则版本一致，本范围未登记"#,
            ),
            ("TC_2419", r#"success=false，code=CONFLICT，批次现用规则 it-v1，提示重新试算"#),
            ("TC_2422", r#"success=false，code=NOT_FOUND，批次不存在"#),
            (
                "TC_3489",
                r#"先按 TC_654 创建原批次。使用相同批次号及来源行键 1，只将该行引用改为已存在但内容不同的合规资料。期望 409 冲突；回读批次与后台任务 ID、版本和行数不变；从持久化行核对原引用仍为 whitelist:IT-${run_id}:1，未登记第二个任务。"#,
            ),
        ],
    ),
    (
        "parties",
        parties::run,
        &[
            (
                "TC_687",
                r#"success=true，data 包含 items、total、page、page_size，只返回匹配主体并按 party_no 升序"#,
            ),
            ("TC_688", r#"success=false，code=INVALID_REQUEST，提示不支持该排序字段"#),
            (
                "TC_689",
                r#"success=true，data 含主体 id、party_kind=enterprise、status=active、current_revision_id、version，回读第一版法定名称与变更原因"#,
            ),
            ("TC_690", r#"success=false，code=CONFLICT，提示主体编号已存在，回查未新增记录"#),
            ("TC_691", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 legal_name，回查未新增记录"#),
            ("TC_692", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 party_kind"#),
            (
                "TC_693",
                r#"success=true，data.id 为路径主体 ID，data.current_revision.id 等于 current_revision_id，法定名称与夹具一致"#,
            ),
            ("TC_694", r#"success=false，code=NOT_FOUND，提示主体资料不存在"#),
            (
                "TC_695",
                r#"success=true，目标为 version=1 的普通非供应商主体，data.version 递增，current_revision_id 改变，修订列表保留旧版本和新版本"#,
            ),
            (
                "TC_696",
                r#"success=false，code=CONFLICT，目标普通主体版本为 2，返回冲突，原修订链与主体版本保持不变"#,
            ),
            ("TC_698", r#"success=true，data=null，之后主体详情为 404，列表不再返回目标主体"#),
            (
                "TC_700",
                r#"success=true，主体已创建并成功更新一次，data.items 依次包含 revision_no=1 和 revision_no=2 及各自法定名称与原因"#,
            ),
            ("TC_701", r#"success=false，code=INVALID_REQUEST，提示不支持该排序方向"#),
            (
                "TC_702",
                r#"success=true，预置对应的启用默认资料，data.items、total、page、page_size 符合筛选结果，目标项 mobile_masked=****1234，响应无手机号明文"#,
            ),
            ("TC_703", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 page_size"#),
            (
                "TC_704",
                r#"success=true，目标为无供应商角色的主体，data 含新记录 id、party_id、is_default=true、status=active，mobile_masked=****1234，响应无手机号明文"#,
            ),
            ("TC_705", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 contact_name"#),
            (
                "TC_706",
                r#"success=true，预置 version=1 的启用记录，data.status=disabled、is_default=false，version 递增"#,
            ),
            ("TC_707", r#"success=false，code=CONFLICT，目标记录当前版本为 2，回查未被请求覆盖"#),
            (
                "TC_708",
                r#"success=true，预置对应的启用默认资料，data.items、total、page、page_size 符合筛选结果，目标项 address_type=fulfillment，响应无地址明文"#,
            ),
            ("TC_709", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 page_size"#),
            (
                "TC_710",
                r#"success=true，目标为无供应商角色的主体，data 含新记录 id、party_id、is_default=true、status=active，address_type=fulfillment，响应无地址明文"#,
            ),
            ("TC_711", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 address"#),
            (
                "TC_712",
                r#"success=true，预置 version=1 的启用记录，data.status=disabled、is_default=false，version 递增"#,
            ),
            ("TC_713", r#"success=false，code=CONFLICT，目标记录当前版本为 2，回查未被请求覆盖"#),
            (
                "TC_714",
                r#"success=true，预置对应的启用默认资料，data.items、total、page、page_size 符合筛选结果，目标项 tax_no=TESTTAX012345"#,
            ),
            ("TC_715", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 page_size"#),
            (
                "TC_716",
                r#"success=true，目标为无供应商角色的主体，data 含新记录 id、party_id、is_default=true、status=active，tax_no=TESTTAX012345"#,
            ),
            ("TC_717", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 tax_no"#),
            (
                "TC_718",
                r#"success=true，预置 version=1 的启用记录，data.status=disabled、is_default=false，version 递增"#,
            ),
            ("TC_719", r#"success=false，code=CONFLICT，目标记录当前版本为 2，回查未被请求覆盖"#),
            (
                "TC_720",
                r#"success=true，预置对应的启用默认资料，data.items、total、page、page_size 符合筛选结果，目标项 account_number_masked=****1234，响应无银行账号明文"#,
            ),
            ("TC_721", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 page_size"#),
            (
                "TC_722",
                r#"success=true，目标为无供应商角色的主体，data 含新记录 id、party_id、is_default=true、status=active，account_number_masked=****1234，响应无银行账号明文"#,
            ),
            ("TC_723", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 account_number"#),
            (
                "TC_724",
                r#"success=true，预置 version=1 的启用记录，data.status=disabled、is_default=false，version 递增"#,
            ),
            ("TC_725", r#"success=false，code=CONFLICT，目标记录当前版本为 2，回查未被请求覆盖"#),
            ("TC_726", r#"success=false，code=NOT_FOUND，提示主体不存在"#),
            ("TC_727", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 valid_from"#),
            (
                "TC_728",
                r#"success=false，code=CONFLICT，预置相同内部编号且不同银行账号的记录，提示银行账户编号已存在"#,
            ),
            ("TC_729", r#"success=false，code=NOT_FOUND，提示税务资料不存在"#),
        ],
    ),
    (
        "source_registry",
        source::run,
        &[
            ("TC_1270", r#"success=true，data.items 仅包含筛选条件匹配的来源，返回 total、page、page_size"#),
            (
                "TC_1271",
                r#"success=false，code=INVALID_REQUEST，fieldErrors.page_size 提示大小须在 1–100 之间"#,
            ),
            (
                "TC_1272",
                r#"success=true，data.id 非空，data.code 和 data.name 等于请求值，data.system_type=ERP，data.status=active，返回当前 version"#,
            ),
            ("TC_1273", r#"success=false，code=CONFLICT，已存在同 code 的来源系统，来源记录数不增加"#),
            ("TC_1274", r#"success=false，code=INVALID_REQUEST，fieldErrors.code 指出代码不能为空"#),
            (
                "TC_1275",
                r#"success=true，前置来源版本为 1，返回更新后名称、status=disabled 和递增 version，code 保持原值"#,
            ),
            ("TC_1276", r#"success=false，code=CONFLICT，前置来源当前版本大于 1，名称和版本未变化"#),
            ("TC_1277", r#"success=false，code=NOT_FOUND，来源系统不存在"#),
            (
                "TC_1278",
                r#"success=true，data.items 的 source_system_id 均匹配且 mapping_status=pending，返回分页信息"#,
            ),
            ("TC_1279", r#"success=false，code=QUERY_INVALID，查询条件格式不正确"#),
            (
                "TC_1280",
                r#"success=true，data.id 非空，返回来源系统、外部类型与外部标识，mapping_status=pending，mapped_at 和 mapped_by 为 null"#,
            ),
            ("TC_1281", r#"success=false，code=CONFLICT，映射列表中只保留原记录"#),
            ("TC_1282", r#"success=false，code=NOT_FOUND，来源系统不存在，映射未创建"#),
            (
                "TC_1283",
                r#"success=false，code=INVALID_REQUEST，fieldErrors.valid_from 提示生效时间必须大于 0"#,
            ),
            ("TC_3084", r#"success=true，默认 page=1，page_size=20，预置时间不同的来源按 created_at 降序"#),
            ("TC_3085", r#"success=true，预置相近前缀的来源，data.items=[]，total=0"#),
            ("TC_3086", r#"success=false，code=INVALID_REQUEST，提示排序字段无效"#),
            ("TC_3087", r#"success=true，code 和 name 去除首尾空白，status=disabled"#),
            ("TC_3088", r#"success=false，code=BUSINESS_RULE_BLOCKED，来源系统代码超过 64 字符，未保存来源"#),
            ("TC_3089", r#"success=false，code=REQUEST_FIELD_INVALID，system_type 无法解析"#),
            (
                "TC_3090",
                r#"success=true，前置版本 2 的停用来源，status=active，原 name 和 code 保留，version 增加"#,
            ),
            (
                "TC_3091",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，前置版本 1 的启用来源，名称校验失败，状态和版本保持原值"#,
            ),
            ("TC_3092", r#"success=false，code=INVALID_REQUEST，fieldErrors.version 提示版本无效"#),
            ("TC_3093", r#"success=false，code=INVALID_REQUEST，外部标识不是该列表的可排序字段"#),
            (
                "TC_3094",
                r#"success=false，code=CONFLICT，前置相同来源和对象类型下的 IT-${run_id} 已存在，映射头和目标均未追加"#,
            ),
            (
                "TC_3095",
                r#"success=true，前置相同来源和对象类型下仅有 IT-CASE-${run_id}，返回独立 ID，external_id 保留小写"#,
            ),
            (
                "TC_3096",
                r#"success=true，前置另一已存在来源和相同标识已在第一来源登记，返回第二来源独立映射"#,
            ),
            (
                "TC_3097",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，目标有效期必须严格递增，映射头和目标均未创建"#,
            ),
            (
                "TC_3098",
                r#"success=false，code=INVALID_REQUEST，fieldErrors.internal_object_id 提示选择内部对象"#,
            ),
            (
                "TC_3099",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 source_system:list，请求被拒绝"#,
            ),
            (
                "TC_3100",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 source_system:create，未写入来源或审计"#,
            ),
            (
                "TC_3101",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 source_system:update，源记录及版本保持原值"#,
            ),
            (
                "TC_3102",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 external_identity_map:list，未返回映射记录"#,
            ),
            (
                "TC_3103",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 external_identity_map:create，映射头和目标均未写入"#,
            ),
        ],
    ),
    (
        "settlement_parties",
        settlement::run,
        &[
            (
                "TC_1263",
                r#"success=true，以仅通过后台身份认证的账号访问，data 含 items、total、page、page_size、scope_version、as_of，items 只包含公司 id、code、name、status"#,
            ),
            (
                "TC_1264",
                r#"success=true，先以相同条件查询第一页并取得 scope_version，目录固定且至少两条，返回第二条，版本保持相同"#,
            ),
            ("TC_1265", r#"success=false，code=INVALID_REQUEST，提示返回第一页刷新列表"#),
            (
                "TC_1266",
                r#"success=false，code=DATA_SCOPE_CHANGED，先取得第一页版本后修改匹配公司资料，提示从第一页重新查询"#,
            ),
            (
                "TC_1268",
                r#"success=true，data.page_size=100，items 返回两个可读公司（含停用项），忽略不存在的 ID"#,
            ),
            ("TC_1269", r#"success=false，code=QUERY_INVALID"#),
            ("TC_3075", r#"success=true，data.items=[]、total=0，仍有 scope_version 和 as_of"#),
            (
                "TC_3076",
                r#"success=false，code=DATA_SCOPE_CHANGED，先使用另一搜索条件取得版本，目录内容保持不变，提示从第一页重新查询"#,
            ),
            ("TC_3077", r#"success=false，code=INVALID_REQUEST，提示清除搜索条件并返回第一页后查看已选项目"#),
            ("TC_3078", r#"success=false，code=INVALID_REQUEST，提示每页可显示1至100条"#),
            (
                "TC_3079",
                r#"success=true，预置存续公司、普通主体及软删除公司，data.items 只包含一次存续公司的轻量信息，data.total=1"#,
            ),
            ("TC_3080", r#"success=false，code=QUERY_INVALID，查询提取拒绝空 ID 分段"#),
            ("TC_3081", r#"success=false，code=QUERY_INVALID，回显 DTO 只接受 ids，附加分页字段拒绝"#),
        ],
    ),
    (
        "customer_quality",
        quality::run,
        &[
            ("TC_440", r#"success=false，code=QUERY_INVALID，提示查询条件格式不正确"#),
            ("TC_442", r#"success=false，code=INVALID_REQUEST，提示从第一页刷新后再翻页"#),
            ("TC_443", r#"success=false，code=INVALID_REQUEST，提示每页条数必须为 20、50 或 100"#),
            ("TC_444", r#"success=false，code=QUERY_INVALID"#),
            ("TC_445", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_447", r#"success=false，code=INVALID_REQUEST，提示从第一页刷新后再翻页"#),
            ("TC_448", r#"success=false，code=INVALID_REQUEST，提示每页条数必须为 20、50 或 100"#),
            ("TC_449", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_451", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 from"#),
            ("TC_453", r#"success=false，code=REQUEST_FIELD_INVALID"#),
            ("TC_454", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 from"#),
            ("TC_2131", r#"success=false，code=INVALID_REQUEST，提示开始和结束日期范围错误"#),
            ("TC_2132", r#"success=false，code=INVALID_REQUEST，提示排序方式不支持"#),
            (
                "TC_2133",
                r#"success=true，使用无匹配的搜索词，data.rows.items=[]、data.rows.total=0，空原因和汇总字段完整"#,
            ),
            ("TC_2136", r#"success=false，code=INVALID_REQUEST，提示开始和结束日期范围错误"#),
            ("TC_2137", r#"success=false，code=INVALID_REQUEST，提示排序方式不支持"#),
            (
                "TC_2138",
                r#"success=true，使用无匹配的搜索词，data.rows.items=[]、data.rows.total=0，空原因和汇总字段完整"#,
            ),
            (
                "TC_2139",
                r#"success=true，查询当前范围内无订单的指定客户，data.rows.total=1，行与 totals 的 orderCount=0，grossTotal=0.00"#,
            ),
            (
                "TC_2140",
                r#"success=true，data.attributionUserOptions 与 data.attributionOrgOptions 为空，data.emptyReason=no_data"#,
            ),
        ],
    ),
    (
        "bulk_job",
        bulk::run,
        &[
            ("TC_192", r#"success=true，data.items 仅含 export 类型且状态为 pending 的快照，返回分页信息"#),
            ("TC_193", r#"success=false，code=INVALID_REQUEST，fieldErrors.page 提示页码必须大于 0"#),
            (
                "TC_194",
                r#"success=true，data.status=pending，data.item_count=1，data.created_by 是当前账号，返回快照 ID 和版本"#,
            ),
            ("TC_195", r#"success=false，code=INVALID_REQUEST，fieldErrors.items 提示快照明细不能为空"#),
            ("TC_196", r#"success=false，code=NOT_FOUND，销售单未登记，快照和项目都未写入"#),
            (
                "TC_197",
                r#"success=true，前置待确认快照版本为 1，data.status=confirmed，版本递增，逐项目标和预期版本相同"#,
            ),
            ("TC_199", r#"success=true，前置已确认快照版本为 2，data.status=expired，版本递增"#),
            ("TC_200", r#"success=false，code=NOT_FOUND，选择快照不存在"#),
            (
                "TC_201",
                r#"success=true，data.items 返回冻结的项目 ID、对象与预期版本，data.total 对应项目数"#,
            ),
            ("TC_202", r#"success=false，code=QUERY_INVALID，缺少 page_size"#),
            ("TC_203", r#"success=true，data.items 仅包含活跃批量任务，返回分页信息"#),
            ("TC_204", r#"success=false，code=QUERY_INVALID，active_only 必须为布尔值"#),
            (
                "TC_205",
                r#"success=true，data 返回任务状态、总任务项、已处理及成功、跳过、失败计数和 version"#,
            ),
            ("TC_206", r#"success=false，code=NOT_FOUND，后台任务不存在"#),
            ("TC_207", r#"success=true，data.status=pending，total_count=1，processed_count=0，返回任务 ID"#),
            (
                "TC_208",
                r#"success=true，前置已用同一请求创建任务，返回既有 ID，仅保留一条任务和一条项目记录"#,
            ),
            ("TC_209", r#"success=false，code=INVALID_REQUEST，fieldErrors.total_count 提示必须大于 0"#),
            (
                "TC_210",
                r#"success=true，前置任务版本为 1，data.status=cancelled，返回新版本，已处理结果保留"#,
            ),
            ("TC_214", r#"success=true，data.items 仅包含未处理项目且 status 为 null，返回分页信息"#),
            ("TC_215", r#"success=false，code=INVALID_REQUEST，提示页码无效"#),
            (
                "TC_1812",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，版本与内容摘要必须同时提供或同时省略，快照及项目均未写入"#,
            ),
            (
                "TC_1813",
                r#"success=false，code=CONFLICT，同一快照、类型、对象 ID 的唯一约束拒绝重复，快照和明细全部回滚"#,
            ),
            (
                "TC_1814",
                r#"success=false，code=INVALID_REQUEST，时间值通过 u64 反序列化但超出业务秒级边界，未创建快照"#,
            ),
            ("TC_1815", r#"success=false，code=INVALID_REQUEST，提示字段不在允许排序列表"#),
            ("TC_1818", r#"success=false，code=NOT_FOUND，快照不存在"#),
            ("TC_1820", r#"success=true，data.items=[]，total=0，查询未增加明细"#),
            (
                "TC_1826",
                r#"success=false，code=CONFLICT，前置已用相同 request_id 创建原任务，原任务和明细保持原样"#,
            ),
            ("TC_1827", r#"success=false，code=CONFLICT，前置已存在同 job_no，未新增任务"#),
            (
                "TC_1828",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，total_count 大于实际明细数，任务及项目均未写入"#,
            ),
            (
                "TC_1829",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，未提供 object_id，父任务和项目均未写入"#,
            ),
            ("TC_1830", r#"success=true，data.domain_job_type=IT_TEMP，domain_job_id=null"#),
            (
                "TC_1833",
                r#"success=false，code=PERMISSION_DENIED，使用拥有 background_job:cancel_all 的普通角色，无启用系统管理员资格，候选任务均未改变"#,
            ),
            ("TC_1836", r#"success=false，code=NOT_FOUND，使用有全局任务权限的账号，返回任务不存在"#),
            (
                "TC_1843",
                r#"success=true，隔离库没有未终态的 sync 任务，cancelled_count=0、skipped_count=0、failed_count=0，failures=[]"#,
            ),
            ("TC_1844", r#"success=false，code=INVALID_REQUEST，仅可按 created_at 或 updated_at 排序"#),
        ],
    ),
    (
        "catalog",
        dictionary::run,
        &[
            (
                "TC_250",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_252", r#"success=true，data 返回规格属性的代码、名称及类型"#),
            ("TC_254", r#"success=true，data 包含 id、status、version，复查业务数据反映本次操作"#),
            ("TC_255", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_256", r#"success=true，data=null，复查业务对象反映本次操作"#),
            (
                "TC_257",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_259", r#"success=true，data 返回新规格值及关联的规格属性"#),
            ("TC_260", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 attribute_id"#),
            ("TC_261", r#"success=true，data 包含 id、status、version，复查业务数据反映本次操作"#),
            ("TC_262", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_263", r#"success=true，data=null，复查业务对象反映本次操作"#),
            ("TC_1857", r#"success=true，data.items=[]，data.total=0，data.page=1，data.page_size=10"#),
            ("TC_1858", r#"success=true，data.page=1，data.page_size=20，按创建时间降序"#),
            ("TC_1859", r#"success=true，data.page_size=100，当前页条数不超过 100"#),
            ("TC_1860", r#"success=false，code=INVALID_REQUEST，提示排序方向，未进行结果查询"#),
            ("TC_1861", r#"success=false，code=INVALID_REQUEST，提示排序字段不支持"#),
            ("TC_1862", r#"success=true，预置匹配状态和其他状态的记录，只返回代码与停用状态同时匹配的记录"#),
            ("TC_1863", r#"success=true，data.items=[]，data.total=0，data.page=1，data.page_size=10"#),
            ("TC_1864", r#"success=true，data.page=1，data.page_size=20，按创建时间降序"#),
            ("TC_1865", r#"success=true，data.page_size=100，当前页条数不超过 100"#),
            ("TC_1866", r#"success=false，code=INVALID_REQUEST，提示排序方向，未进行结果查询"#),
            ("TC_1867", r#"success=false，code=INVALID_REQUEST，提示排序字段不支持"#),
            ("TC_1868", r#"success=true，预置匹配状态和其他状态的记录，只返回代码与停用状态同时匹配的记录"#),
            ("TC_1869", r#"success=false，code=CONFLICT，使用已被成功写入取代的版本，复查品牌仍为最新版本"#),
            ("TC_1870", r#"success=false，code=NOT_FOUND，无对应资源，data=null"#),
            ("TC_1871", r#"success=true，data.status=disabled，版本增加，列表可按停用状态检索"#),
            ("TC_1872", r#"success=true，data.items=[]，data.total=0，data.page=1，data.page_size=10"#),
            ("TC_1873", r#"success=true，data.page=1，data.page_size=20，按创建时间降序"#),
            ("TC_1874", r#"success=true，data.page_size=100，当前页条数不超过 100"#),
            ("TC_1875", r#"success=false，code=INVALID_REQUEST，提示排序方向，未进行结果查询"#),
            ("TC_1876", r#"success=false，code=INVALID_REQUEST，提示排序字段不支持"#),
            ("TC_1877", r#"success=true，预置匹配状态和其他状态的记录，只返回代码与停用状态同时匹配的记录"#),
            (
                "TC_1878",
                r#"success=false，code=CONFLICT，使用已被成功写入取代的版本，复查计量单位仍为最新版本"#,
            ),
            ("TC_1879", r#"success=false，code=NOT_FOUND，无对应资源，data=null"#),
            ("TC_1880", r#"success=true，data.status=disabled，版本增加，列表可按停用状态检索"#),
            ("TC_1881", r#"success=true，data.items=[]，data.total=0，data.page=1，data.page_size=10"#),
            ("TC_1882", r#"success=true，data.page=1，data.page_size=20，按创建时间降序"#),
            ("TC_1883", r#"success=true，data.page_size=100，当前页条数不超过 100"#),
            ("TC_1884", r#"success=false，code=INVALID_REQUEST，提示排序方向，未进行结果查询"#),
            ("TC_1885", r#"success=false，code=INVALID_REQUEST，提示排序字段不支持"#),
            ("TC_1886", r#"success=true，预置匹配状态和其他状态的记录，只返回代码与停用状态同时匹配的记录"#),
            (
                "TC_1887",
                r#"success=false，code=CONFLICT，使用已被成功写入取代的版本，复查规格属性仍为最新版本"#,
            ),
            ("TC_1888", r#"success=false，code=NOT_FOUND，无对应资源，data=null"#),
            ("TC_1889", r#"success=true，data.status=disabled，版本增加，列表可按停用状态检索"#),
            ("TC_1890", r#"success=true，data.items=[]，data.total=0，data.page=1，data.page_size=10"#),
            ("TC_1891", r#"success=true，data.page=1，data.page_size=20，按创建时间降序"#),
            ("TC_1892", r#"success=true，data.page_size=100，当前页条数不超过 100"#),
            ("TC_1893", r#"success=false，code=INVALID_REQUEST，提示排序方向，未进行结果查询"#),
            ("TC_1894", r#"success=false，code=INVALID_REQUEST，提示排序字段不支持"#),
            ("TC_1895", r#"success=true，预置匹配状态和其他状态的记录，只返回代码与停用状态同时匹配的记录"#),
            (
                "TC_1896",
                r#"success=false，code=CONFLICT，使用已被成功写入取代的版本，复查规格属性值仍为最新版本"#,
            ),
            ("TC_1897", r#"success=false，code=NOT_FOUND，无对应资源，data=null"#),
            ("TC_1898", r#"success=true，data.status=disabled，版本增加，列表可按停用状态检索"#),
            ("TC_1899", r#"success=false，code=CONFLICT，同一代码不能创建第二条记录，原记录完整保留"#),
            ("TC_1900", r#"success=false，code=CONFLICT，同一代码不能创建第二条记录，原记录完整保留"#),
            (
                "TC_1901",
                r#"success=true，新子分类 parent_category_id 指向预置父分类，父分类过滤只命中相应直接子分类"#,
            ),
            ("TC_1902", r#"success=true，data.parent_category_id=null，原父分类的子级查询不再包含该记录"#),
            ("TC_1903", r#"success=false，code=NOT_FOUND，提示父分类不存在，原层级保留"#),
            ("TC_1904", r#"success=false，code=BUSINESS_RULE_BLOCKED，检测到循环，整棵分类树保持原状"#),
        ],
    ),
    (
        "catalog",
        products::run,
        &[
            ("TC_264", r#"success=true，data 包含 scope_version"#),
            (
                "TC_266",
                r#"success=true，data 返回商品 ID 及初始修订身份，商品详情和 SKU 列表可见对应初始版本"#,
            ),
            ("TC_267", r#"success=false，code=INVALID_REQUEST，fieldErrors 包含 skus，未创建商品"#),
            ("TC_268", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 product_kind"#),
            ("TC_274", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 file_name"#),
            ("TC_276", r#"success=false，code=QUERY_INVALID，提示查询条件格式不正确"#),
            ("TC_278", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 object_key"#),
            ("TC_280", r#"success=false，code=QUERY_INVALID，提示查询条件格式不正确"#),
            ("TC_285", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_287", r#"success=false，code=QUERY_INVALID，提示 status 格式错误"#),
            ("TC_288", r#"success=true，前置为当前商品版本，data 返回新商品修订，保留原有 SKU 稳定身份"#),
            ("TC_289", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_290", r#"success=true，data 包含 id、status、version"#),
            ("TC_292", r#"success=true，目标人为有效维护候选，data 返回交接结果，后续详情反映新维护人"#),
            ("TC_293", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 target_user_id"#),
            ("TC_294", r#"success=true，data 为数组，条目来自当前授权数据及查询条件"#),
            (
                "TC_295",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            (
                "TC_296",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            (
                "TC_297",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_300", r#"success=true，data 返回停用后的商品，后续可售列表不再返回其 SKU"#),
            ("TC_301", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_302", r#"success=true，data 返回 SPU 派生上架状态和 SKU 数量，启用 SKU 按目标状态更新"#),
            ("TC_303", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 listing_status"#),
            (
                "TC_304",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            (
                "TC_306",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_307", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_308", r#"success=true，data 返回指定 SKU 的新上架状态和版本"#),
            (
                "TC_309",
                r#"前置为已上架 SKU。success=true，data.listing_status=unlisted，该 SKU 不再出现在公司可售商品池"#,
            ),
            ("TC_310", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_313", r#"success=true，data 按输入 SKU 和地区返回配送覆盖提示，对应输入业务行"#),
            (
                "TC_315",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            (
                "TC_317",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_318", r#"success=false，code=QUERY_INVALID，提示 page 格式错误"#),
            ("TC_319", r#"success=true，前置为可用卡券分类及基础单位，data 返回卡券类目 SKU，后续可读配置"#),
            ("TC_320", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 voucher_no"#),
            ("TC_321", r#"success=true，data 包含 id、status、version，复查业务数据反映本次操作"#),
            ("TC_322", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 version"#),
            ("TC_323", r#"success=true，data 返回对应的业务数据"#),
            ("TC_325", r#"success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 idempotency_key"#),
            ("TC_1905", r#"success=false，code=INVALID_REQUEST，提示销售价格区间不合法"#),
            ("TC_1906", r#"success=false，code=INVALID_REQUEST，提示销售价格区间须为非负"#),
            ("TC_1908", r#"success=true，data.items=[]，data.total=0"#),
            ("TC_1909", r#"success=true，返回新 SPU，SKU 接口出现两条具不同规格值和稳定编号的行"#),
            (
                "TC_1910",
                r#"success=false，code=CONFLICT，使用已被成功写入取代的版本，复查商品及 SKU 修订仍为最新版本"#,
            ),
            (
                "TC_1911",
                r#"success=false，code=CONFLICT，使用已被成功写入取代的版本，复查SKU 上架状态仍为最新版本"#,
            ),
        ],
    ),
    (
        "catalog",
        catalog_assets::run,
        &[
            (
                "TC_236",
                r#"使用 multipart/form-data。success=true，data 返回品牌和 Logo 文件引用，读取品牌可见关联"#,
            ),
            ("TC_237", r#"使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段"#),
            ("TC_240", r#"使用 multipart/form-data。success=true，data 返回修订后的品牌及新 Logo 引用"#),
            ("TC_241", r#"使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段"#),
            (
                "TC_269",
                r#"使用 multipart/form-data。success=true，data 返回新商品及初始修订，商品详情可见本次上传的轮播图"#,
            ),
            ("TC_270", r#"使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段"#),
            (
                "TC_298",
                r#"使用 multipart/form-data。success=true，前置为当前商品版本，data 返回新修订，商品详情可见更新后的媒体"#,
            ),
            ("TC_299", r#"使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段"#),
        ],
    ),
    (
        "catalog",
        catalog_imports::run,
        &[
            ("TC_233", r#"success=true，data 返回后台导入任务身份，通过任务结果核对有效行的落库记录"#),
            (
                "TC_271",
                r#"使用 multipart/form-data。success=true，data 返回导入任务 ID，查询任务能看到本次工作簿及处理状态"#,
            ),
            ("TC_272", r#"使用 multipart/form-data。success=false，code=INVALID_REQUEST，提示缺少必填分段"#),
            ("TC_273", r#"success=true，data 返回 upload_id、object_key 和分片上传所需信息"#),
            (
                "TC_275",
                r#"success=true，前置为当前操作者的有效直传会话，data.url 为分片 1 签名上传 URL，data.expires_in_secs 为有效期"#,
            ),
            ("TC_277", r#"success=true，前置为当前操作者已按顺序上传分片，data 返回后台导入任务身份"#),
            (
                "TC_279",
                r#"success=true，前置为当前操作者的有效直传会话，data=null，已取消的会话无法继续上传"#,
            ),
            (
                "TC_281",
                r#"success=true，data.items 为数组，data.total 为命中总量，data.page 与 data.page_size 反映分页"#,
            ),
            ("TC_283", r#"success=true，data 包含 id、status、version"#),
            ("TC_284", r#"success=true，data 返回该导入任务的逐项结果及分页信息"#),
            ("TC_286", r#"success=true，data 仅包含指定状态分类对应的源结果行，结果属于当前任务"#),
            (
                "TC_1912",
                r#"success=false，code=INVALID_REQUEST，使用 multipart/form-data。提示仅支持 XLSX，后台没有登记导入任务"#,
            ),
            (
                "TC_1913",
                r#"success=true，前置为已经用原 request_id 和相同内容成功提交。重复返回原任务身份，后台任务只登记一次"#,
            ),
            (
                "TC_1914",
                r#"success=false，code=CONFLICT，前置为已经提交同 request_id 的原内容。拒绝不同内容占用原请求号，原任务保留"#,
            ),
            (
                "TC_1915",
                r#"success=true，提交生成一个后台任务。等待处理完毕，有效行成功落库，非法空白名称行进入失败分类并保留原行号"#,
            ),
            ("TC_1921", r#"success=false，code=INVALID_REQUEST，提示源行号无效或重复，后台未登记任务"#),
        ],
    ),
    (
        "bulk_job",
        bulk::run,
        &[
            (
                "TC_212",
                r#"success=true，前置为独立测试库，data 返回 cancelled_count、skipped_count、failed_count 和 failures，其他类型任务未被取消"#,
            ),
            ("TC_213", r#"success=false，code=REQUEST_FIELD_INVALID，job_type 无法识别，任务均未取消"#),
            (
                "TC_1816",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，前置版本 2 的 expired 快照，状态和 version 保持原值"#,
            ),
            (
                "TC_1821",
                r#"success=true，预置两个账号各有一条任务，使用拥有 background_job:list 的普通账号，仅有自己创建的记录"#,
            ),
            (
                "TC_1822",
                r#"success=true，使用持有启用系统管理员角色和列表资格的账号，仅列其他发起人匹配任务"#,
            ),
            (
                "TC_1823",
                r#"success=false，code=PERMISSION_DENIED，后台账号有 background_job:detail，预置任务属于另一账号且该账号无全局管理角色，不返回任务数据"#,
            ),
            (
                "TC_1824",
                r#"success=false，code=PERMISSION_DENIED，后台账号仅有 background_job_item:list，无全局任务角色且不是发起人"#,
            ),
            (
                "TC_1825",
                r#"success=false，code=PERMISSION_DENIED，当前账号有 background_job:cancel 但无全局任务角色且不是发起人，任务和明细保持原样"#,
            ),
            (
                "TC_1837",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 bulk_selection_snapshot:list，请求被拒绝"#,
            ),
            (
                "TC_1838",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 bulk_selection_snapshot:create，未写入快照及明细"#,
            ),
            (
                "TC_1839",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 bulk_selection_snapshot:confirm，原状态和版本不变"#,
            ),
            (
                "TC_1840",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 bulk_selection_snapshot:expire，原状态和版本不变"#,
            ),
            (
                "TC_1841",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 bulk_selection_item:list，请求被拒绝"#,
            ),
            (
                "TC_1842",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 background_job:create，父任务和明细均未写入"#,
            ),
            (
                "TC_1845",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 background_job:list，请求被拒绝"#,
            ),
        ],
    ),
    (
        "catalog",
        sellable::run,
        &[
            (
                "TC_311",
                r#"按唯一 SKU 编号查启用且已上架的商品，夹具代发参考价 129.00、集采参考价 119.00、市场价 159.00、集采起订量 10。先建可供供应商 SUP-B，再建 SUP-A，另有已过期的 SUP-C。销售账号前后两次取得同一行，sales_visible_price_gross、bulk_price_gross、market_price、bulk_min_quantity 与四个夹具值一致，supplier_codes 顺序均为 [SUP-A，SUP-B] 且无重复。响应不含供应商内部 ID、供给成本、进项税率或供应商 MOQ。"#,
            ),
            (
                "TC_1907",
                r#"success=true，返回满足 BULK 价格区间的可售 SKU，以集采参考价筛选，不以代发参考价替代"#,
            ),
            (
                "TC_1918",
                r#"success=true，预置可配送与不可配送 SKU，匹配指定地区及配送程度的合格 SKU，返回对销售可见的配送提示"#,
            ),
        ],
    ),
    (
        "catalog",
        sellable::run,
        &[(
            "TC_3488",
            r#"使用 TC_311 的 SKU，按发布时 129.00 报价发布一份仅含该 SKU 的选品册；以该链接有效的 X-Selection-Access 解锁凭证读取。data.items 中有该展示项，price=129.00。递归核对公开响应不含内部三价字段、bulk_min_quantity、supplier_codes、supplier_id 或供给成本，且没有 SUP-A、SUP-B、SUP-C 编号值。"#,
        )],
    ),
    (
        "customer",
        customer_imports::run,
        &[
            ("TC_430", r#"success=true，data 返回后台导入任务身份，通过任务结果核对有效行的落库记录"#),
            ("TC_432", r#"success=true，data 返回原任务相应分类结果行，行序与源工作表一致"#),
            (
                "TC_2086",
                r#"success=true，前置为已经用原 request_id 和相同内容成功提交。重复返回原任务身份，后台任务只登记一次"#,
            ),
            (
                "TC_2087",
                r#"success=false，code=CONFLICT，前置为已经提交同 request_id 的原内容。拒绝不同内容占用原请求号，原任务保留"#,
            ),
            (
                "TC_2088",
                r#"success=true，提交生成一个后台任务。等待处理完毕，有效行成功落库，非法空白名称行进入失败分类并保留原行号"#,
            ),
            ("TC_2107", r#"success=false，code=PERMISSION_DENIED，使用同权限的另一账号，原工作表数据不下发"#),
            ("TC_2108", r#"success=false，code=INVALID_REQUEST，提示至少需要一条数据行，后台未登记任务"#),
            ("TC_2109", r#"success=false，code=INVALID_REQUEST，提示 Excel 行号无效或重复，后台未登记任务"#),
            ("TC_2110", r#"success=false，code=CONFLICT，前置为本人任务仍处理中，提示等待任务结束"#),
        ],
    ),
    (
        "legacy_import",
        legacy_more::run,
        &[
            (
                "TC_663",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，前置批次为 ready_to_apply，提示未到导入阶段，行和任务进度未变"#,
            ),
            ("TC_664", r#"success=true，前置为版本 1 的客户导入批次、试算 1，返回确认事实和 work_item_id"#),
            ("TC_665", r#"success=true，前置已创建同一确认，返回原确认 ID 和 work_item_id"#),
            ("TC_666", r#"success=false，code=REQUEST_FIELD_INVALID，缺少 trial_version"#),
            ("TC_667", r#"success=true，data.items 均属于指定批次和范围，返回确认状态和分页信息"#),
            (
                "TC_669",
                r#"success=true，前置为销售范围的可办理任务，版本来自当前投影，data.result_status=CONFIRMED，返回确认事实、审计回执及下一步。若全部范围确认完成则 next_step=START_APPLY"#,
            ),
            (
                "TC_670",
                r#"success=true，前置同一操作者已成功执行完全相同载荷，返回相同 audit_receipt，确认与任务不重复推进"#,
            ),
            (
                "TC_671",
                r#"success=false，code=REQUEST_FIELD_INVALID，decision.action 必须是受支持的确认决定"#,
            ),
            ("TC_673", r#"success=false，code=INVALID_REQUEST，提示命令批次与路径不一致"#),
            (
                "TC_674",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，正式写入执行能力尚未开放，未启动任务或改变批次"#,
            ),
            (
                "TC_675",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，正式写入执行能力尚未开放，未更新失败行或任务"#,
            ),
            (
                "TC_2406",
                r#"success=true，预置历史批次的来源系统不可查询，data.source_system_id 保留，source_system_name=null"#,
            ),
            ("TC_2410", r#"success=false，code=INVALID_REQUEST，重复结果校验失败，行和任务进度均不增加"#),
            ("TC_2411", r#"success=false，code=INVALID_REQUEST，成功行缺少目标标识，未记录结果"#),
            ("TC_2412", r#"success=false，code=INVALID_REQUEST，失败结果字段不匹配，未记录行和任务进度"#),
            ("TC_2420", r#"success=false，code=CONFLICT，前置版本 1 的原确认已登记，确认和工作项保持原值"#),
            (
                "TC_2421",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，前置批次规则及必要范围正确、role-sales 已停用，创建确认、任务及批次推进全部回滚"#,
            ),
            ("TC_2423", r#"success=true，同批次预置多个确认试算版本，按 trial_version 升序返回"#),
            ("TC_2424", r#"success=false，code=INVALID_REQUEST，退回修复原因缺失，任务及批次未更新"#),
            ("TC_2425", r#"success=false，code=INVALID_REQUEST，确认动作不能携带退回原因，无业务状态变化"#),
            (
                "TC_2426",
                r#"success=true，前置有效任务与快照，处理结论 REJECTED，next_step=FIX_AND_REVALIDATE，回执可追踪"#,
            ),
            (
                "TC_2428",
                r#"success=false，code=CONFLICT，前置任务和批次 CAS 仍匹配，主体版本过时，要求刷新当前试算"#,
            ),
            (
                "TC_2430",
                r#"success=false，code=CONFLICT，前置相同办理人已完成原确认，同幂等键不同载荷未写第二份结果"#,
            ),
            ("TC_2431", r#"success=false，code=INVALID_REQUEST，提示提供取消原因"#),
            (
                "TC_2432",
                r#"success=false，code=CONFLICT，前置批次当前版本大于 1，行、批次和后台任务保持原样"#,
            ),
            (
                "TC_2433",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，前置匹配版本且状态 pending_validation，当前状态禁止取消"#,
            ),
            (
                "TC_2436",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_batch:list，请求被拒绝"#,
            ),
            (
                "TC_2437",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_batch:detail，请求被拒绝"#,
            ),
            (
                "TC_2438",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_row:list，请求被拒绝"#,
            ),
            (
                "TC_2439",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_batch:create，批次、行和任务均未写入"#,
            ),
            (
                "TC_2440",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_batch:apply，对应批次、行和后台进度不变"#,
            ),
            (
                "TC_2441",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_batch:execute，批次、行与任务保持原样"#,
            ),
            (
                "TC_2442",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_confirmation:list，请求被拒绝"#,
            ),
            (
                "TC_2443",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_confirmation:create，无确认事实或工作项新增"#,
            ),
            (
                "TC_2444",
                r#"success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 legacy_import_confirmation:complete，未保存决定"#,
            ),
        ],
    ),
    (
        "parties",
        party_supplement::run,
        &[
            (
                "TC_697",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示请在公司主体维护中修改公司资料，档案内容不变"#,
            ),
            (
                "TC_2468",
                r#"success=true，data.unified_credit_code=91310115MA1K00000X，回查首版修订和 party.create 成功审计"#,
            ),
            (
                "TC_2469",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示统一社会信用代码必须是18位字母数字，无主体或首版修订写入"#,
            ),
            (
                "TC_2470",
                r#"success=false，code=CONFLICT，预置其他编号主体使用相同大写信用代码，返回信用代码冲突，原主体不变"#,
            ),
            (
                "TC_2471",
                r#"success=false，code=CONFLICT，预置软删除普通主体，主体编号不可重复使用，回查该主体仍不可见"#,
            ),
            (
                "TC_2472",
                r#"success=false，code=CONFLICT，预置法定名称为 已建档企业名称 的企业且编号不同，提示复用已有主体，未创建主体或首版修订"#,
            ),
            (
                "TC_2473",
                r#"success=false，code=PERMISSION_DENIED，使用缺少 party:detail 的有效后台账号，requiredPermission=party:detail，操作者只可列主体，响应无目标详情"#,
            ),
            (
                "TC_2475",
                r#"success=true，目标版本1且有信用代码，data.unified_credit_code=null，追加新修订且前一条修订仍可回查"#,
            ),
            ("TC_2476", r#"success=true，目标版本1且已有信用代码，返回原信用代码及新的 current_revision_id"#),
            (
                "TC_2477",
                r#"success=false，code=CONFLICT，目标版本1，另一主体已使用同信用代码，目标 version、current_revision_id 及修订总数保持原值"#,
            ),
            (
                "TC_2479",
                r#"success=false，code=NOT_FOUND，已通过接口成功软删除该普通主体，同路径再次删除返回 NOT_FOUND，不增加第二条成功的 party.delete 审计"#,
            ),
            (
                "TC_2480",
                r#"success=true，预置相同历史名称筛选能匹配目标的旧修订，另一主体也有同名的历史修订，结果限定到目标的旧修订"#,
            ),
            (
                "TC_2481",
                r#"success=false，code=PERMISSION_DENIED，使用缺少 party_revision:list 的有效后台账号，requiredPermission=party_revision:list，操作者有 party:detail，响应不交付修订记录"#,
            ),
            (
                "TC_2482",
                r#"success=true，本主体和另一主体各已有默认联系人，创建后本主体仅新联系人为默认，旧联系人版本递增且另一主体默认不变，审计有 party_contact.create"#,
            ),
            (
                "TC_2483",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示手机号格式无效，现有默认联系人保留"#,
            ),
            ("TC_2484", r#"success=false，code=BUSINESS_RULE_BLOCKED，提示邮箱格式无效，不创建联系人"#),
            (
                "TC_2485",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，目标开始日为2025-01-01、版本1，拒绝相同结束日，原结束日和版本不变"#,
            ),
            (
                "TC_2487",
                r#"success=false，code=PERMISSION_DENIED，使用缺少 party_contact:update 的有效后台账号，requiredPermission=party_contact:update，操作者有 party_contact:list，目标记录未更新"#,
            ),
            (
                "TC_2488",
                r#"success=true，预置本主体的默认履约地址，新增后同主体只剩新注册地址为默认，另一主体的默认地址不受影响"#,
            ),
            (
                "TC_2489",
                r#"success=true，目标版本1、状态 disabled、结束日早于新日期，返回 active 和新结束日，原地址明文不在响应中"#,
            ),
            (
                "TC_2491",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示税号只能包含字母和数字，无新税务资料"#,
            ),
            (
                "TC_2492",
                r#"success=true，预置目标版本1且非默认，另一条税务资料为默认，返回目标 is_default=true，回查旧记录 is_default=false"#,
            ),
            (
                "TC_2493",
                r#"success=true，data.bank_routing_number=000123456789、account_number_masked=****1234，回查列表同样保持前导零"#,
            ),
            (
                "TC_2494",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示联行号必须为12位数字，未创建银行账户"#,
            ),
            (
                "TC_2495",
                r#"success=false，code=CONFLICT，同一主体已有相同银行账号且为默认，提交不同内部编号并设为默认，提示该主体下银行账号已存在，旧记录仍为默认且版本不变"#,
            ),
            (
                "TC_2496",
                r#"success=true，另一主体已使用同一账号且内部编号不同，响应 party_id 对应本次路径，两个主体各有自己的银行账户"#,
            ),
        ],
    ),
    (
        "bulk_job",
        bulk::run,
        &[
            (
                "TC_1831",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，前置 version=3、status=succeeded，终态和进度计数保持不变"#,
            ),
            ("TC_1835", r#"success=true，预置多种状态的明细，data.items 仅成功项目，total 与该状态匹配"#),
        ],
    ),
    (
        "customer",
        customer::run,
        &[
            ("TC_422", r#"success=true，data 返回当前账号可选且有效的客户选项，不返回已停用对象"#),
            ("TC_436", r#"success=true，data 返回新增归属，当前人员、角色和有效区间与请求一致"#),
            ("TC_437", r#"前置为归属目前仍有效。success=true，归属的结束日期更新，历史归属保留"#),
            (
                "TC_2092",
                r#"success=false，code=NOT_FOUND，使用拥有详情功能资格但无该客户对象范围的账号，提示记录不存在或无权"#,
            ),
            (
                "TC_2093",
                r#"success=false，code=NOT_FOUND，使用拥有详情功能资格但无该客户对象范围的账号，提示记录不存在或无权"#,
            ),
            ("TC_2100", r#"success=true，data.items=[]，data.total=0，成功返回空分页"#),
            ("TC_2103", r#"success=true，预置名称与筛选相符的停用客户，候选为空"#),
            (
                "TC_2104",
                r#"success=false，code=CONFLICT，使用已被成功写入取代的版本，复查客户账户状态仍为最新版本"#,
            ),
        ],
    ),
    (
        "customer_quality",
        quality::run,
        &[
            ("TC_439", r#"success=true，data 返回指定期间的历史冻结归属候选，人员与组织来自历史订单事实"#),
            ("TC_441", r#"success=true，data 返回按当前客户负责人归集的分页及范围版本，与当前归属夹具一致"#),
            (
                "TC_446",
                r#"success=true，data 返回按销售单冻结时责任归集的历史贡献，变更现任负责人后历史归属保持一致"#,
            ),
            (
                "TC_450",
                r#"success=true，使用当前负责查询返回的 scope_version。data.csvContent 为所选授权范围内完整明细及汇总，data.rowCount 与数据行数一致"#,
            ),
            (
                "TC_452",
                r#"success=true，使用历史贡献查询返回的 scope_version。data.csvContent 包含完整匹配行及冻结归属，data.rowCount 与结果行数一致"#,
            ),
            (
                "TC_2129",
                r#"success=true，先读取第一页得到 scopeVersion，原条件及授权不变时使用同一版本翻到第二页，返回稳定范围与当前页"#,
            ),
            (
                "TC_2134",
                r#"success=true，先读取第一页得到 scopeVersion，原条件及授权不变时使用同一版本翻到第二页，返回稳定范围与当前页"#,
            ),
        ],
    ),
    (
        "parties",
        party_supplement::run,
        &[
            (
                "TC_699",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示请在供应商资料页面修改该供应商的主体资料，回查主体仍存在"#,
            ),
            (
                "TC_2478",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示请在供应商资料页面修改该供应商的主体资料，原主体和修订不变"#,
            ),
            (
                "TC_2486",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，提示去供应商资料页面处理，联系人及默认标记均未写入"#,
            ),
            (
                "TC_2497",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，目标记录归属于绑定供应商角色的主体，提示从供应商资料页面处理，原状态和版本不变"#,
            ),
        ],
    ),
    (
        "customer",
        customer::run,
        &[
            ("TC_417", r#"success=true，data 返回当前客户范围内分页与范围版本，其他归属数据按授权过滤"#),
            ("TC_420", r#"success=true，data 返回当前账号有读取资格的客户分页，跨范围记录缺席"#),
            (
                "TC_2095",
                r#"success=true，预置交叉归属的控制记录。返回同时符合组织和负责人的可见客户，筛选不能扩大原授权范围"#,
            ),
            (
                "TC_2098",
                r#"success=true，预置交叉归属的控制记录。返回同时符合组织和负责人的可见客户，筛选不能扩大原授权范围"#,
            ),
            (
                "TC_2101",
                r#"success=true，预置交叉归属的控制记录。返回同时符合组织和负责人的可见客户，筛选不能扩大原授权范围"#,
            ),
            (
                "TC_2105",
                r#"success=false，code=INVALID_REQUEST，业务校验提示缺少生效日期，当前人员归属无变更"#,
            ),
            (
                "TC_2106",
                r#"success=false，code=CONFLICT，使用已被成功写入取代的版本，复查归属日期仍为最新版本"#,
            ),
        ],
    ),
    (
        "legacy_import",
        legacy_more::run,
        &[
            (
                "TC_2427",
                r#"success=false，code=CONFLICT，前置任务已变为版本 2 或更高，其他请求条件有效，任务和试算状态不变"#,
            ),
            (
                "TC_2429",
                r#"success=false，code=PERMISSION_DENIED，操作者有完成权限并能查看任务，但任务指派给另一账号，批次和确认事实未推进"#,
            ),
        ],
    ),
    (
        "customer_quality",
        quality::run,
        &[
            (
                "TC_2130",
                r#"预置首次查询后调整调用人数据授权。success=false，code=DATA_SCOPE_CHANGED，必须刷新首页"#,
            ),
            (
                "TC_2135",
                r#"预置首次查询后调整调用人数据授权。success=false，code=DATA_SCOPE_CHANGED，必须刷新首页"#,
            ),
        ],
    ),
    (
        "customer",
        customer_center::run,
        &[
            ("TC_409", r#"success=true，data 返回当前客户可见合同及销售摘要，归属其他客户的记录缺席"#),
            ("TC_410", r#"success=true，data 按当前客户授权返回应收汇总，可与预置应收事实核对"#),
        ],
    ),
    (
        "legacy_import",
        legacy_history::run,
        &[
            (
                "TC_661",
                r#"success=true，预置 importing 批次、运行中关联任务、有效客户主体及身份映射，成功行变为 imported，批次和任务成功数增加 1"#,
            ),
            ("TC_662", r#"success=true，预置已终结批次，返回既有状态与计数，行与后台任务进度相同"#),
            (
                "TC_672",
                r#"success=true，前置 importing 批次、运行中关联任务且有未处理行，result_status=CANCELLED，next_step=REVIEW_RESULT，后台任务已取消，保留已处理行及计数"#,
            ),
            (
                "TC_2403",
                r#"success=false，code=NOT_FOUND，软删除文件按缺失处理，批次、导入行和后台任务均未保存"#,
            ),
            (
                "TC_2413",
                r#"success=false，code=INVALID_REQUEST，预置导入中批次和对应运行任务，目标含其他批次行，整次操作均未写入"#,
            ),
            (
                "TC_2414",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，预置 importing 批次及 status=pending 的关联任务，行和进度无变化"#,
            ),
            (
                "TC_2415",
                r#"success=true，预置两个尚未导入的行和运行中的任务，提交其中一行。其状态及成功数变化，另一行仍 pending_import，批次仍 importing"#,
            ),
            (
                "TC_2416",
                r#"success=true，预置处于导入阶段且未处理的客户行，data.failed_rows 增加，相关行成为 failed 且 error_code=CUSTOMER_NOT_FOUND，任务不计成功"#,
            ),
            (
                "TC_2434",
                r#"success=true，前置同一账号成功执行完全相同的取消命令，返回原 audit_receipt 和退出状态"#,
            ),
            ("TC_2435", r#"success=false，code=CONFLICT，前置原命令已被处理，不产生额外的业务状态修改"#),
        ],
    ),
    (
        "parties",
        party_supplement::run,
        &[
            (
                "TC_2474",
                r#"success=true，预置当前修订 ID 缺失的历史主体，data.id 正确、current_revision_id=null、current_revision=null"#,
            ),
            (
                "TC_2490",
                r#"success=false，code=NOT_FOUND，预置已软删除的地址，提示地址不存在，已有默认地址不变"#,
            ),
        ],
    ),
    (
        "catalog",
        catalog_imports::run,
        &[
            ("TC_1922", r#"success=false，code=CONFLICT，前置为本人任务仍在运行，提示等待任务结束"#),
            ("TC_1923", r#"success=false，code=CONFLICT，前置为本人任务仍在运行，提示等待任务结束"#),
        ],
    ),
    (
        "bulk_job",
        bulk::run,
        &[
            ("TC_198", r#"success=false，code=CONFLICT，前置待确认快照版本大于 1，未更新状态"#),
            ("TC_211", r#"success=false，code=CONFLICT，前置任务当前版本大于 1，后台任务未取消"#),
            (
                "TC_1817",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，前置版本 3 的 executing 快照，状态和 version 保持原值"#,
            ),
            ("TC_1819", r#"success=true，前置含成功和失败明细，只返回 result_status=failed 的项目"#),
            (
                "TC_1832",
                r#"success=false，code=BUSINESS_RULE_BLOCKED，预置 job_type=import、domain_job_type=DATA_TRANSFER、version=2、status=running，状态及进度均不变"#,
            ),
            (
                "TC_1834",
                r#"success=true，隔离库中有一条运行中的 DATA_TRANSFER 导入及一条普通 pending 导入，前者计入 skipped_count，后者计入 cancelled_count"#,
            ),
        ],
    ),
    (
        "catalog",
        brand_lifecycle::run,
        &[
            (
                "TC_235",
                r#"终态任务包含第 2 行已建、第 3 行同名同代码已跳过、第 4 行有业务错误、第 5 行因取消未执行。原提交人仍有 product_brand:create 权限。data.rows 和 data.results 仅含原 Excel 第 4、5 行，逐项按 row_number 配对，核对品牌名称、代码、行号，结果分别说明失败原因及尚未执行；没有第 2、3 行。"#,
            ),
            (
                "TC_3483",
                r#"提交三条各有唯一名称及代码的有效新品牌（Excel 行 2、3、4），用测试执行屏障在行 2 的事务提交后、行 3 的事务开始前暂停 worker。以有取消资格的发起人使用此时实读版本取消，解除屏障并让 worker 再运行一轮。回读任务 status=cancelled，total_count=3、processed_count=success_count=1、skipped_count=failed_count=0。仅行 2 的品牌和创建审计各一条，行 3、4 均未创建。"#,
            ),
            (
                "TC_3484",
                r#"提交三条各有唯一名称及代码的有效新品牌（Excel 行 2、3、4），用测试执行屏障在行 2 的事务提交后、行 3 的事务开始前暂停 worker。该隔离普通角色只授予 product_brand:create，提交人没有其他创建权来源。由有权管理员清空角色权限并确认生效，再恢复 worker。以任务管理员回读任务，status=failed，错误摘要提示提交人权限失效，total_count=3、processed_count=success_count=1、skipped_count=failed_count=0；仅行 2 有品牌和创建审计，继续调度也不写入行 3、4。"#,
            ),
            (
                "TC_3485",
                r#"提交三条各有唯一名称及代码的有效新品牌（Excel 行 2、3、4），用测试执行屏障在行 2 的事务提交后、行 3 的事务开始前暂停 worker。停止旧 worker，保留数据库和源对象，提交人权限仍有效。推进测试时钟超过两分钟无进展窗口，冷启动 worker 并轮询本接口至结束。total_count=processed_count=success_count=3、skipped_count=failed_count=0；三个品牌各一次创建、各一条创建审计，无重复行结果。"#,
            ),
            (
                "TC_3486",
                r#"沿用 TC_235 的终态任务。以另一名同时具备后台任务管理权和 product_brand:create 的有效账号请求。拒绝读取，响应不含 rows、results 或任何品牌源值；原提交人在相同任务上仍可按 TC_235 下载。"#,
            ),
            (
                "TC_3487",
                r#"使用 TC_235 的终态任务；原提交人仍能登录，撤回其全部 product_brand:create 来源并确认生效后请求。拒绝交付品牌源行及逐行结果，原任务状态和计数不变。"#,
            ),
        ],
    ),
    (
        "catalog",
        source_diff::run,
        &[
            (
                "TC_324",
                r#"success=true，前置为指定商品与 SKU 版本和待处理来源差异，data 返回处理结果，复查差异状态已更新"#,
            ),
            (
                "TC_1916",
                r#"success=true，预置来源与 ERP 字段版本不同。返回待处理字段、来源值及公司值，商品对外展示价保持当前版本"#,
            ),
            (
                "TC_1917",
                r#"success=false，code=CONFLICT，先更新源商品使比较版本过期，拒绝旧确认，商品和差异保持现有状态"#,
            ),
            (
                "TC_1924",
                r#"success=true，前置为同商品与同样决策载荷已成功，返回原处理结果，商品修订和源版本不重复递增"#,
            ),
            (
                "TC_1925",
                r#"success=false，code=CONFLICT，先成功按来源采纳，持相同命令键改为 KEEP。拒绝异载荷，原差异效果保留"#,
            ),
        ],
    ),
    (
        "customer_quality",
        quality_mixed::run,
        &[
            (
                "TC_3481",
                r#"在同一客户和期间仅预置两张已生效正式销售单，税率均为 0。实物单成交 100.00，履约完成、实际净采购成本 70.00，无履约费用或冲减；卡券单成交 200.00。卡券应收为预置存量记录，持久化 review_status=opening_pending。另设一张期间外订单和另一客户的期间内订单。调用人有该客户读取权；data.rows 只有该客户，订单数 orderCount=2、含税成交额 grossTotal=300.00，data.totals 同为 2 和 300.00。查询后从存量应收回读 review_status 仍为 opening_pending，该卡券的复核工作项数与查询前相同。"#,
            ),
            (
                "TC_3482",
                r#"沿用 TC_3481 的夹具、账号及查询返回的 scopeVersion。解析 data.csvContent，data.rowCount=1，仅含该客户的数据行，订单数 2、含税总额 300.00，包含历史票款未核实的卡券成交。其他客户和期间外的成交均不计入。"#,
            ),
        ],
    ),
];
