use crate::Error;

pub(crate) const ACTOR_TOO_LONG: &str = "操作人身份过长";
pub(crate) const AMOUNT_MUST_BE_POSITIVE: &str = "档位目标金额必须大于 0";
pub(crate) const AMOUNT_PRODUCT_MISMATCH: &str = "陈列项金额与商品金额不一致";
pub(crate) const AMOUNT_SCOPE_OUT_OF_RANGE: &str = "加价后金额超出可表示范围";
pub(crate) const APPLY_REQUIRES_ELIGIBLE_STATE: &str = "只有待发布的选品册可以改价";
pub(crate) fn authorized_session_selection_invalid() -> Error {
    Error::Forbidden("选品授权无效".into())
}

pub(crate) const BATCH_CHANGED: &str = "准备批次已变化，请刷新后改价";
pub(crate) fn batch_invalid() -> Error {
    Error::ValidationError("请重新预览并确认准备批次".into())
}

pub(crate) const BATCH_PRODUCT_INVALID: &str = "当前准备批次没有商品，请重新准备";
pub(crate) const BUILD_PROPOSAL_LINES_SELECTION_INVALID: &str = "选择了无效陈列项";
pub(crate) const BUNDLE_GENERATE_UNSUPPORTED: &str = "单品不支持组合重生成，请整册重新准备";
pub(crate) fn command_invalid() -> Error {
    Error::Internal("非法链接命令".into())
}

pub(crate) const CONTAINS_EXPECTED_COUNT_INVALID: &str = "每档期望套餐数必须在 1 到 20 之间";
pub(crate) const CONTAINS_PASSWORD_CHARS_INVALID: &str = "访问密码必须是 8 到 64 个字符";
pub(crate) const CONTAINS_QUANTITY_INVALID: &str = "份数必须是 1 到 100000 的整数";
pub(crate) const COPIED_SELECTION_BOOKLET_INVALID: &str = "选品册正在准备，请准备完成后再复制";
pub(crate) fn customer_create_disallowed() -> Error {
    Error::ValidationError("客户已停用，不能创建选品册".into())
}

pub(crate) const CUSTOMER_MUST_BE_POSITIVE: &str = "客户售价必须大于 0";
pub(crate) const CUSTOMER_NUMBER_REQUIRED: &str = "客户编号不能为空";
pub(crate) const CUSTOMER_NUMBER_TOO_LONG: &str = "客户编号过长";
pub(crate) fn customer_selection_booklet_disallowed() -> Error {
    Error::ValidationError("客户已停用，不能复制选品册".into())
}

pub(crate) const DATA_TOTAL_AMOUNT_INVALID: &str = "方案合计不能为空";
pub(crate) const DECRYPT_SELECTION_LINK_INVALID: &str = "选品链接密文无效";
pub(crate) fn delete_display_item_in_not_found() -> Error {
    Error::NotFound("陈列项不存在".into())
}

pub(crate) fn delete_display_item_in_requires_eligible_state() -> Error {
    Error::ValidationError("只有待发布可以删除陈列项".into())
}

pub(crate) const DELETE_INVALID: &str = "陈列项已删除";
pub(crate) const DRAFT_RESTRICTED: &str = "草稿只能发起首次准备";
pub(crate) const ENCRYPT_SELECTION_LINK_FAILED: &str = "选品链接加密失败";
pub(crate) fn ensure_batch_current_batch_changed() -> Error {
    Error::ValidationError("准备批次已变化，请重新预览后发布".into())
}

pub(crate) const ENSURE_CURRENT_SELECTION_INVALID: &str = "选品授权已失效，请重新输入密码";
pub(crate) fn ensure_current_selection_query_mismatch() -> Error {
    Error::ValidationError("选品授权查询集合不匹配".into())
}

pub(crate) const ENSURE_CURRENT_TOKEN_SELECTION_LINK_INVALID: &str = "选品链接无效";
pub(crate) fn ensure_item_of_batch_batch_invalid() -> Error {
    Error::ValidationError("陈列项不属于当前批次".into())
}

pub(crate) const ENSURE_NO_ACTIVE_TASK_TASK_INVALID: &str = "已有准备任务进行中，请等待完成后再试";
pub(crate) const ENSURE_PUBLIC_WRITE_SELECTION_END_ALREADY_ENDED: &str = "选品已结束";
pub(crate) const ENSURE_PUBLISHABLE_DISPLAY_PUBLISH_INVALID: &str = "没有可发布的陈列项";
pub(crate) const FILE_REQUIRED: &str = "套餐主图必须登记有效的文件资产引用";
pub(crate) fn generate_product_disallowed() -> Error {
    Error::ValidationError("重生成不能修改商品池或档位规则，请整册重新准备".into())
}

pub(crate) const GENERATE_WRITE_REQUIRED: &str = "套餐主图必须经生成端口写入";
pub(crate) const HASH_REQUIRED: &str = "访问密码哈希不能为空";
pub(crate) const HASH_SELECTION_PASSWORD_INVALID: &str = "访问密码设置失败";
pub(crate) const IDS_INSERT_TIER_INVALID: &str = "档位身份在册内不得重复";
pub(crate) fn image_forbidden() -> Error {
    Error::Forbidden("无权查看该图片".into())
}

pub(crate) const IMAGE_GENERATE_DISALLOWED: &str = "套餐成员均无可用图片，不能生成套餐主图";
pub(crate) const INPUT_SELECTION_INVALID: &str = "请先输入选品密码";
pub(crate) const ISSUE_SELECTION_BOOKLET_INVALID: &str = "选品册尚未设置访问密码";
pub(crate) const ISSUE_SELECTION_INVALID: &str = "选品授权无效";
pub(crate) fn lifecycle_in_failed() -> Error {
    Error::Internal("缺少链接密钥".into())
}

pub(crate) fn load_by_token_selection_link_invalid() -> Error {
    Error::NotFound("选品链接无效".into())
}

pub(crate) const NAME_DUPLICATE: &str = "档位名称在册内不得重复";
pub(crate) const NAME_REQUIRED: &str = "档位名称不能为空";
pub(crate) const NAME_TOO_LONG: &str = "档位名称过长";
pub(crate) const NORMALIZE_PRODUCT_REQUIRED: &str = "商品类型不能为空";
pub(crate) const NORMALIZE_SKU_REQUIRED: &str = "每套餐独立 SKU 数必须在 2 到 8 之间";
pub(crate) const NUMBER_REQUIRED: &str = "方案编号不能为空";
pub(crate) const ORGANIZATION_REQUIRED: &str = "业务组织不能为空";
pub(crate) const ORGANIZATION_TOO_LONG: &str = "业务组织过长";
pub(crate) const OWNER_REQUIRED: &str = "销售负责人不能为空";
pub(crate) const OWNER_TOO_LONG: &str = "销售负责人过长";
pub(crate) const PACKAGES_LEN_INVALID: &str = "套餐陈列项数不得超过 200";
pub(crate) const PERCENT_ZERO_INVALID: &str = "加价百分比必须大于 0";
pub(crate) const PREDICATE_SELECTION_INVALID: &str = "选品未提供该事实维度";
pub(crate) const PREPARE_PROGRESS_TASK_END_ALREADY_ENDED: &str = "准备任务已结束";
pub(crate) const PROCUREMENT_REQUIRED: &str = "按份采购必须填写份数";
pub(crate) const PRODUCT_BATCH_INVALID: &str = "商品不属于当前准备批次";
pub(crate) const PRODUCT_INVALID: &str = "勾选的商品身份无效";
pub(crate) const PRODUCT_QUANTITY_REQUIRED: &str = "勾选商品数量必须在 1 到 500 之间";
pub(crate) const PRODUCT_REQUIRED: &str = "商品池不能为空";
pub(crate) const PRODUCT_SOURCE_INVALID: &str = "商品池来源类型创建后不可修改";
pub(crate) const PRODUCT_TOO_LONG: &str = "商品类型过长";
pub(crate) const PUBLIC_ACCESS_INVALID: &str = "访问密码须为8至64个字符";
pub(crate) fn public_unlock_selection_end_already_ended() -> Error {
    Error::Forbidden("选品已结束".into())
}

pub(crate) const PUBLISH_BATCH_INVALID: &str = "没有可发布的准备批次";
pub(crate) const PUBLISH_GENERATE_INVALID: &str = "待发布请使用重生成或整册重新准备";
pub(crate) const PUBLISH_INVALID: &str = "每个档位至少保留 1 个套餐才可发布";
pub(crate) const PUBLISH_REQUIRES_ELIGIBLE_STATE: &str = "只有待发布的选品册可以发布";
pub(crate) fn read_selection_booklet_unavailable() -> Error {
    Error::ValidationError("当前无法一致读取选品册权限与内容，请刷新后重试".into())
}

pub(crate) const RESULT_SELECTION_BOOKLET_EMPTY: &str = "筛选结果为空，不能准备选品册";
pub(crate) const REVOKE_ACCESS_REQUIRES_ELIGIBLE_STATE: &str = "只有已提交的选品册可以撤销链接访问";
pub(crate) const ROTATE_LINK_REQUIRES_PUBLISHED: &str = "只有已发布且未提交的选品册可以更换链接";
pub(crate) const SALE_PRICE_DISALLOWED: &str = "销售价不能为负数";
pub(crate) const SALE_PRICE_LIMIT_DISALLOWED: &str = "销售价下限不能大于上限";
pub(crate) fn sales_proposal_not_found() -> Error {
    Error::NotFound("销售方案不存在".into())
}

pub(crate) fn sales_proposal_not_found_or_inaccessible() -> Error {
    Error::NotFound("销售方案不存在或无权查看".into())
}

pub(crate) const SALES_SELECTION_OWNER_REQUIRED: &str = "销售负责人不能为空";
pub(crate) const SALES_VISIBLE_PRICE_GROSS_ZERO_INVALID: &str = "销售可见含税价必须大于 0";
pub(crate) fn search_booklets_selection_failed() -> Error {
    Error::Internal("选品计数超限".into())
}

pub(crate) const SELECTION_BOOKLET_GENERATE_SELECTION_PREPARE_FAILED: &str =
    "暂未能为选品册生成套餐，请重新准备；如仍失败，请联系支持人员";
pub(crate) const SELECTION_BOOKLET_INVALID: &str = "选品册准备超时，请重新准备";
pub(crate) fn selection_booklet_not_found() -> Error {
    Error::NotFound("选品册不存在".into())
}

pub(crate) fn selection_booklet_not_found_or_inaccessible() -> Error {
    Error::NotFound("选品册不存在或无权查看".into())
}

pub(crate) const SELECTION_BOOKLET_OWNER_MISSING: &str = "历史选品册缺少销售负责人，请重新准备";
pub(crate) const SELECTION_BOOKLET_REQUIRED: &str = "复制选品册必须使用新的身份";
pub(crate) const SELECTION_BOOKLET_SALES_PROPOSAL_RESTRICTED: &str = "一本选品册只能有一份销售方案";
pub(crate) fn selection_booklet_selection_session_missing() -> Error {
    Error::NotFound("该选品册尚无选品会话".into())
}

pub(crate) const SELECTION_BOOKLET_UPDATE_INVALID: &str = "选品册已被更新，请刷新后重试";
pub(crate) fn selection_code_unavailable() -> Error {
    Error::Internal("选择载荷无法编码".into())
}

pub(crate) fn selection_command_invalid() -> Error {
    Error::Internal("非法选品生命周期命令".into())
}

pub(crate) const SELECTION_CUSTOMER_INVALID: &str = "选品客户来源映射未装配";
pub(crate) const SELECTION_CUSTOMER_MISMATCH: &str = "选品客户来源映射不匹配";
pub(crate) const SELECTION_DISALLOWED: &str = "同一陈列项不能重复选择";
pub(crate) fn selection_end_already_ended() -> Error {
    Error::BusinessLogicError("选品已结束".into())
}

pub(crate) const SELECTION_FAILED: &str = "选品授权签发失败";
pub(crate) fn selection_forbidden() -> Error {
    Error::Forbidden("选品授权已失效，请重新输入密码".into())
}

pub(crate) fn selection_generate_invalid() -> Error {
    Error::ValidationError("请选择本册需要重生成的档位".into())
}

pub(crate) fn selection_invalid() -> Error {
    Error::ValidationError("请先设置选品访问密码".into())
}

pub(crate) const SELECTION_LINK_FAILED: &str = "选品链接加密初始化失败";
pub(crate) const SELECTION_LINK_GENERATE_FAILED: &str = "选品链接随机数生成失败";
pub(crate) fn selection_link_invalid() -> Error {
    Error::ValidationError("当前没有可复制的选品链接".into())
}

pub(crate) fn selection_permission_invalid() -> Error {
    Error::ValidationError("选品权限与目标资源不符".into())
}

pub(crate) fn selection_query_invalid() -> Error {
    Error::ValidationError("不是选品查询资源".into())
}

pub(crate) fn selection_query_mismatch() -> Error {
    Error::ValidationError("选品授权查询模型不匹配".into())
}

pub(crate) const SELECTION_RESOURCE_INVALID: &str = "非选品资源";
pub(crate) const SELECTION_SELECTION_BOOKLET_RESTRICTED: &str = "只能选择本选品册中的商品";
pub(crate) const SELECTION_SOURCE_INVALID: &str = "选品模型未登记该来源关系";
pub(crate) const SELECTION_SUBMISSION_ALREADY_SUBMITTED: &str = "选品已提交，不能再修改";
pub(crate) const SELECTION_SUBMISSION_MISMATCH: &str =
    "本次选品操作与之前提交的内容不一致，请先查询原操作结果";
pub(crate) const SELECTION_UPDATE_INVALID: &str = "选品内容已被其他人更新，请核对后再提交";
pub(crate) const SELECTION_UPDATE_SELECTION_CONFLICT: &str = "选择已在其他设备更新，请核对后重试";
pub(crate) const SELECTION_VALIDATION_FAILED: &str = "选品校验信息生成失败，请刷新后重试";
pub(crate) const SKU_DUPLICATE: &str = "同一套餐内 SKU 不得重复";
pub(crate) const SKU_NAME_REQUIRED: &str = "SKU 名称不能为空";
pub(crate) const SKU_NAME_TOO_LONG: &str = "SKU 名称过长";
pub(crate) const SKU_PRODUCT_DISALLOWED: &str = "每册商品池 SKU 数不得超过 500";
pub(crate) const SKU_REQUIRED: &str = "套餐必须包含成员 SKU";
pub(crate) const SKU_SKU_DISALLOWED: &str = "每套餐独立 SKU 数不得超过商品池 SKU 数";
pub(crate) const SKU_UNIT_REQUIRED: &str = "SKU 单位不能为空";
pub(crate) const SKU_UNIT_TOO_LONG: &str = "SKU 单位过长";
pub(crate) const STAFF_ORGANIZATION_ERROR: &str = "人员或组织条件最多 100 个，请缩小条件";
pub(crate) const STATUS_START_DISALLOWED: &str = "当前状态不能开始准备";
pub(crate) const STATUS_VOID_DISALLOWED: &str = "当前状态不能作废";
pub(crate) fn submission_code_unavailable() -> Error {
    Error::Internal("提交载荷无法编码".into())
}

pub(crate) const SUBMISSION_DISALLOWED: &str = "未选任何陈列项，不能提交";
pub(crate) const SUBMISSION_MISSING: &str = "本次操作缺少提交标识，请刷新页面后重新操作";
pub(crate) const SUBMISSION_TOO_LONG: &str = "本次操作提交标识过长，请刷新页面后重新操作";
pub(crate) const TASK_COMMAND_MISSING: &str = "准备任务缺少有效命令，请重新准备";
pub(crate) const TASK_END_ALREADY_ENDED: &str = "准备任务已结束";
pub(crate) const TASK_END_WRITE_ALREADY_ENDED_DISALLOWED: &str = "准备任务已结束，不能写入结果";
pub(crate) const TASK_INVALID: &str = "准备任务已被新运行替代";
pub(crate) fn task_not_found() -> Error {
    Error::NotFound("准备任务不存在".into())
}

pub(crate) const TASK_SELECTION_PREPARE_FAILED: &str = "准备任务已被其他操作替代";
pub(crate) const TIER_ID_INVALID: &str = "档位身份不能为空";
pub(crate) const TIERS_INVALID: &str = "单品形态不填写档位";
pub(crate) const TIERS_LEN_SUPER_ERRORS_INVALID: &str = "套餐形态必须填写 1 到 10 个档位";
pub(crate) const TIME_INVALID: &str = "授权时间无效";
pub(crate) const TOLERANCE_ZERO_INVALID: &str = "档位容差必须大于或等于 0";
pub(crate) const TRY_ADD_AMOUNT_SCOPE_OUT_OF_RANGE: &str = "金额合计超出可表示范围";
pub(crate) const TRY_MUL_U32_AMOUNT_SCOPE_OUT_OF_RANGE: &str = "行金额超出可表示范围";
pub(crate) fn unlock_session_forbidden() -> Error {
    Error::Forbidden("访问密码有误，请核对后重新输入".into())
}

pub(crate) const UPDATE_DRAFT_RULES_REQUIRES_DRAFT: &str = "只有草稿可以修改商品池或档位规则";
pub(crate) fn update_forbidden() -> Error {
    Error::Forbidden("访问密码已更新，请重新输入".into())
}

pub(crate) const VOID_SELECTION_BOOKLET_ALREADY_VOIDED: &str = "已作废的选品册不能设置访问密码";

pub(crate) const CREATOR_REQUIRED: &str = "创建人不能为空";

pub(crate) const PUBLISHER_REQUIRED: &str = "发布人不能为空";

pub(crate) const OPERATOR_REQUIRED: &str = "操作人不能为空";
