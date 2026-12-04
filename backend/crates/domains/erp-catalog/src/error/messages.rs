//! 按业务能力管理的错误文案。

pub(crate) mod authorization {
    pub(crate) const OBJECT_KEY_MISSING: &str = "授权对象缺少主键";
    pub(crate) const OBJECT_REVISION_MISSING: &str = "授权对象缺少业务版本";
    pub(crate) const PREDICATE_INVALID: &str = "共享资料未登记该授权事实";
    pub(crate) const PRODUCT_QUERY_INVALID: &str = "商品查询凭证的资源、集合或输出不符";
    pub(crate) const SOURCE_INVALID: &str = "共享资料未登记来源关系";
}

pub(crate) mod catalog {
    use crate::Error;

    pub(crate) fn category_chain_invalid() -> Error {
        Error::ValidationError("商品分类链非法".into())
    }

    pub(crate) fn build_voucher_category_update_draft_sku_not_found() -> Error {
        Error::NotFound("卡券类目 SKU 不存在".into())
    }

    pub(crate) fn build_voucher_category_update_draft_sku_product_blocked() -> Error {
        Error::BusinessLogicError("目标 SKU 不属于卡券类目商品".into())
    }

    pub(crate) const CATALOG_MAINTENANCE_PRIMARY_ORGANIZATION_MISSING: &str =
        "维护人缺少有效主属组织，请先维护组织成员关系";
    pub(crate) const BRAND_NAME_REQUIRED: &str = "品牌名称不能为空";
    pub(crate) const ATTRIBUTE_NAME_REQUIRED: &str = "属性名称不能为空";
    pub(crate) const BRAND_NAME_TOO_LONG: &str = "品牌名称过长";
    pub(crate) const ATTRIBUTE_NAME_TOO_LONG: &str = "属性名称过长";
    pub(crate) const VOUCHER_CATEGORY_DESCRIPTION_TOO_LONG: &str = "卡券类目描述过长";
    pub(crate) const BRAND_CODE_TOO_LONG: &str = "品牌代码过长";
    pub(crate) const ATTRIBUTE_DISPLAY_VALUE_TOO_LONG: &str = "展示值过长";
    pub(crate) const ATTRIBUTE_CODE_TOO_LONG: &str = "属性代码过长";
    pub(crate) const ATTRIBUTE_VALUE_CODE_REQUIRED: &str = "属性值代码不能为空";
    pub(crate) const ATTRIBUTE_VALUE_CODE_TOO_LONG: &str = "属性值代码过长";
    pub(crate) const CATALOG_PRODUCT_DISALLOWED: &str = "商品分类不能选自己作为上级分类，请另选上级分类";
    pub(crate) const CATALOG_PRODUCT_MAINTENANCE_REQUIRED: &str = "商品维护人不能为空";
    pub(crate) fn catalog_product_not_found() -> Error {
        Error::NotFound("商品品牌不存在".into())
    }

    pub(crate) fn catalog_sku_number_too_long() -> Error {
        Error::ValidationError("条码或所选 SKU 编号过长，请修改后重试".into())
    }

    pub(crate) const CATALOG_SPECIFICATION_INVALID: &str = "规格签名格式非法";
    pub(crate) const CATALOG_SPECIFICATION_REQUIRED: &str = "规格名不能为空";
    pub(crate) const CATALOG_SPECIFICATION_TOO_LONG: &str = "规格签名过长";
    pub(crate) const CATALOG_UNIT_REQUIRED: &str = "单位符号不能为空";
    pub(crate) const CATALOG_UNIT_TOO_LONG: &str = "单位符号过长";
    pub(crate) const COMPUTE_SPECIFICATION_SIGNATURE_SPECIFICATION_REQUIRED: &str = "规格值不能为空";
    pub(crate) const COMPUTE_SPECIFICATION_SIGNATURE_SPECIFICATION_TOO_LONG: &str = "规格名过长";
    pub(crate) fn create_sku_revision_sku_not_found() -> Error {
        Error::NotFound("公司 SKU 不存在".into())
    }

    pub(crate) fn current_source_sku_product_specification_not_found() -> Error {
        Error::NotFound("找不到该商品规格的当前版本，请核对商品档案".into())
    }

    pub(crate) fn delete_conflict() -> Error {
        Error::ConflictError("原品牌已删除，请核对品牌资料后使用新的文件重新导入".into())
    }

    pub(crate) fn delete_disallowed() -> Error {
        Error::BusinessLogicError("分类下存在子分类，不能删除".into())
    }

    pub(crate) const DISABLE_PRODUCT_ERR: &str = "商品已经停用";
    pub(crate) const END_START_REQUIRED: &str = "生效结束日必须晚于生效开始日";
    pub(crate) const ENSURE_BRAND_LOGO_EXISTS_FILE_NOT_FOUND: &str =
        "未找到品牌标志文件，请重新上传或选择文件";
    pub(crate) const ENSURE_NON_NEGATIVE_SORT_ORDER_INVALID: &str = "展示顺序不能为负数";
    pub(crate) fn ensure_product_dictionaries_product_disallowed() -> Error {
        Error::BusinessLogicError("所选分类不允许该商品类型".into())
    }

    pub(crate) fn ensure_product_dictionaries_product_not_found() -> Error {
        Error::NotFound("商品分类不存在".into())
    }

    pub(crate) fn ensure_product_dictionaries_product_specification_not_found() -> Error {
        Error::NotFound("未找到该商品规格的主图，请重新上传或选择文件".into())
    }

    pub(crate) fn ensure_voucher_default_unit_active_unit_blocked() -> Error {
        Error::BusinessLogicError("默认单位“张”已停用，请启用后再创建卡券类目".into())
    }

    pub(crate) fn fact_missing_parent_id_not_found() -> Error {
        Error::NotFound("父分类不存在".into())
    }

    pub(crate) fn file_not_found() -> Error {
        Error::NotFound("媒体文件不存在".into())
    }

    pub(crate) const FROM_OPTIONS_INVALID: &str = "分类只能二选一：引用已有分类或新建分类";
    pub(crate) const HANDOVER_MAINTENANCE_PRIMARY_ORGANIZATION_MISSING: &str =
        "维护人缺少有效主属组织，请先维护组织成员关系";
    pub(crate) fn image_file_not_found() -> Error {
        Error::NotFound("图片文件资产不存在".into())
    }

    pub(crate) fn image_file_unavailable() -> Error {
        Error::BusinessLogicError("图片文件未通过内容核验或已不可用".into())
    }

    pub(crate) fn image_quantity_invalid() -> Error {
        Error::ValidationError("图片数量过多".into())
    }

    pub(crate) fn images_len_invalid() -> Error {
        Error::ValidationError("SKU主图最多一张".into())
    }

    pub(crate) fn import_invalid() -> Error {
        Error::ValidationError("导入标识无效，请重新选择文件".into())
    }

    pub(crate) const IS_ACTIVE_ERR: &str = "当前 SKU 已经启用";
    pub(crate) const LIMIT_INVALID: &str = "修订序号已达上限";
    pub(crate) fn line_no_invalid() -> Error {
        Error::ValidationError("Excel 行号无效或重复".into())
    }

    pub(crate) fn load_attribute_value_specification_not_found() -> Error {
        Error::NotFound("规格属性值不存在".into())
    }

    pub(crate) fn load_voucher_update_currents_not_found() -> Error {
        Error::NotFound("卡券类目扩展修订不存在".into())
    }

    pub(crate) fn load_voucher_update_currents_product_not_found() -> Error {
        Error::NotFound("商品修订不存在".into())
    }

    pub(crate) const MAINTENANCE_ERR: &str = "目标已是当前维护人，无需交接";
    pub(crate) fn maintenance_primary_organization_missing() -> Error {
        Error::BusinessLogicError("维护人缺少有效主属组织，请先维护组织成员关系".into())
    }

    pub(crate) const MAINTENANCE_REQUIRED: &str = "目标维护人不能为空";
    pub(crate) const MAINTENANCE_TOO_LONG: &str = "目标维护人过长";
    pub(crate) fn name_record_mismatch() -> Error {
        Error::ConflictError("品牌名称或代码与已有记录不一致，请核对后重试".into())
    }

    pub(crate) const NAME_REQUIRED: &str = "分类名称不能为空";
    pub(crate) const NAME_TOO_LONG: &str = "分类名称过长";
    pub(crate) const NEW_INVALID: &str = "枚举值与文本值只能使用一种";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "分类代码不能为空";
    pub(crate) fn object_not_found_or_inaccessible() -> Error {
        Error::NotFound("对象不存在或无权访问".into())
    }

    pub(crate) const ORGANIZATION_REQUIRED: &str = "目标业务组织不能为空";
    pub(crate) const ORGANIZATION_TOO_LONG: &str = "目标业务组织过长";
    pub(crate) fn parent_id_is_some_and_parent_blocked() -> Error {
        Error::BusinessLogicError("父子关系不能形成环".into())
    }

    pub(crate) const PARSE_SPECIFICATION_SIGNATURE_SPECIFICATION_INVALID: &str = "规格签名不是规范形态";
    pub(crate) fn product_blocked() -> Error {
        Error::BusinessLogicError("商品分类层级过深或存在循环引用，请调整分类层级后重试".into())
    }

    pub(crate) const PRODUCT_BRAND_NORMALIZE_REQUIRED_TEXT: &str = "品牌代码不能为空";
    pub(crate) const PRODUCT_CATEGORY_NORMALIZE_REQUIRED_TEXT: &str = "分类代码过长";
    pub(crate) fn product_changed() -> Error {
        Error::ConflictError("匹配商品已变化，请重新匹配".into())
    }

    pub(crate) fn product_conflict() -> Error {
        Error::ConflictError("同名商品资料过多，请先整理公司商品".into())
    }

    pub(crate) fn product_disallowed() -> Error {
        Error::BusinessLogicError("停用的商品不能上架".into())
    }

    pub(crate) const PRODUCT_ERR: &str = "商品修订不属于目标商品";
    pub(crate) fn product_exceeded() -> Error {
        Error::ConflictError("同名公司商品超过 200 项，请先整理重复商品".into())
    }

    pub(crate) fn product_invalid() -> Error {
        Error::ValidationError("商品资料类型无效".into())
    }

    pub(crate) fn product_maintenance_forbidden() -> Error {
        Error::Forbidden("当前账号的商品维护权限尚未校验通过，请刷新后重试".into())
    }

    pub(crate) const PRODUCT_MAINTENANCE_MISSING: &str = "商品缺少维护人或主属组织，请先交接";
    pub(crate) fn product_maintenance_required() -> Error {
        Error::ValidationError("商品维护人不能为空".into())
    }

    pub(crate) const PRODUCT_MAINTENANCE_TOO_LONG: &str = "商品维护人过长";
    pub(crate) fn product_missing() -> Error {
        Error::ConflictError("公司商品缺少当前资料".into())
    }

    pub(crate) fn product_name_conflict() -> Error {
        Error::ConflictError("商品名称查重数据尚未准备就绪，请联系管理员处理后再入库".into())
    }

    pub(crate) const PRODUCT_NAME_REQUIRED: &str = "商品名称不能为空";
    pub(crate) const PRODUCT_NAME_TOO_LONG: &str = "商品名称过长";
    pub(crate) fn product_not_found() -> Error {
        Error::NotFound("公司商品不存在".into())
    }

    pub(crate) fn product_not_found_or_inaccessible() -> Error {
        Error::NotFound("商品不存在或无权查看".into())
    }

    pub(crate) const PRODUCT_NUMBER_REQUIRED: &str = "商品编号不能为空";
    pub(crate) const PRODUCT_NUMBER_TOO_LONG: &str = "商品编号过长";
    pub(crate) const PRODUCT_ORGANIZATION_TOO_LONG: &str = "商品业务组织过长";
    pub(crate) fn product_resource_disallowed() -> Error {
        Error::ValidationError("商品访问器不能使用其他资源权限".into())
    }

    pub(crate) fn product_revision_changed() -> Error {
        Error::ConflictError("商品责任或版本已变化，请刷新后重试".into())
    }

    pub(crate) fn product_revision_out_of_range() -> Error {
        Error::Internal("商品版本超出存储范围".into())
    }

    pub(crate) fn product_sku_revisions_product_not_found() -> Error {
        Error::NotFound("商品不存在".into())
    }

    pub(crate) fn product_source_not_found() -> Error {
        Error::NotFound("商品资料来源不存在".into())
    }

    pub(crate) fn product_specification_blocked() -> Error {
        Error::BusinessLogicError("该商品规格没有当前版本，请核对商品档案".into())
    }

    pub(crate) fn product_specification_conflict() -> Error {
        Error::ConflictError("公司商品规格过多，请先整理后重新入库".into())
    }

    pub(crate) fn product_specification_current_revision_not_found() -> Error {
        Error::BusinessLogicError("找不到该商品规格的当前版本，请核对商品档案".into())
    }

    pub(crate) fn product_specification_duplicate() -> Error {
        Error::ConflictError("该公司商品已存在相同规格，请明确匹配已有 SKU".into())
    }

    pub(crate) fn product_specification_mismatch() -> Error {
        Error::ConflictError("匹配商品已停用，或品牌、规格、单位、商品类型不一致，请先核对商品档案".into())
    }

    pub(crate) fn product_specification_not_found() -> Error {
        Error::NotFound("商品规格不存在".into())
    }

    pub(crate) fn product_specification_revision_not_found() -> Error {
        Error::NotFound("找不到所选商品规格的版本，请刷新后重新选择".into())
    }

    pub(crate) fn product_transaction_required() -> Error {
        Error::Internal("商品匹配锁定必须使用事务".into())
    }

    pub(crate) fn product_unsupported() -> Error {
        Error::BusinessLogicError("所选分类不支持卡券商品，请重新选择分类".into())
    }

    pub(crate) fn product_write_forbidden() -> Error {
        Error::Forbidden("没有商品写入权限".into())
    }

    pub(crate) fn product_write_required() -> Error {
        Error::ValidationError("商品写入必须使用原快照事务".into())
    }

    pub(crate) fn product_write_transaction_required() -> Error {
        Error::Internal("商品匹配写入必须使用事务".into())
    }

    pub(crate) const QUANTITY_INVALID: &str = "数量小数位最多 6 位";
    pub(crate) const REVISION_SKU_ID_AS_REF_ERR: &str = "SKU 修订不属于目标 SKU";
    pub(crate) fn revisions_len_conflict() -> Error {
        Error::ConflictError("条码历史资料过多，请先核对归属".into())
    }

    pub(crate) fn rows_len_invalid() -> Error {
        Error::ValidationError("每次应包含 1–1000 行品牌".into())
    }

    pub(crate) const SALE_PRICE_DISALLOWED: &str = "最低销售价不能高于最高销售价";
    pub(crate) const SALE_PRICE_MUST_BE_NONNEGATIVE: &str = "销售价不能小于 0";
    pub(crate) const SCOPE_OUT_OF_RANGE: &str = "身份排序位超出可用范围";
    pub(crate) const SEEN_INSERT_ROW_INVALID: &str = "媒体展示顺序不能重复";
    pub(crate) fn selection_invalid() -> Error {
        Error::ValidationError("请选择升序或降序".into())
    }

    pub(crate) fn selection_unit_invalid() -> Error {
        Error::ValidationError("请选择启用的基础单位".into())
    }

    pub(crate) const SKU_ATTRIBUTE_NORMALIZE_REQUIRED_TEXT: &str = "属性代码不能为空";
    pub(crate) const SKU_ATTRIBUTE_VALUE_NORMALIZE_REQUIRED_TEXT: &str = "展示值不能为空";
    pub(crate) const SKU_DISALLOWED: &str = "停用的 SKU 不能上架";
    pub(crate) fn sku_invalid() -> Error {
        Error::ValidationError("SKU主图类型无效".into())
    }

    pub(crate) const SKU_NAME_REQUIRED: &str = "SKU名称不能为空";
    pub(crate) const SKU_NAME_TOO_LONG: &str = "SKU名称过长";
    pub(crate) fn sku_not_found() -> Error {
        Error::NotFound("SKU 不存在".into())
    }

    pub(crate) const SKU_NUMBER_REQUIRED: &str = "SKU编号不能为空";
    pub(crate) const SKU_NUMBER_TOO_LONG: &str = "SKU编号过长";
    pub(crate) fn sku_product_blocked() -> Error {
        Error::BusinessLogicError("商品下没有可上架的 SKU".into())
    }

    pub(crate) fn sku_product_disallowed() -> Error {
        Error::BusinessLogicError("停用商品下的 SKU 不能上架".into())
    }

    pub(crate) fn sku_product_duplicate() -> Error {
        Error::ConflictError("公司商品中存在多个重复的 SKU，请先整理重复商品后重试".into())
    }

    pub(crate) fn sku_reservation_conflict() -> Error {
        Error::ConflictError("条码已被其他 SKU 占用或存在歧义，请明确匹配后重新核对".into())
    }

    pub(crate) fn sku_reservation_required() -> Error {
        Error::Internal("条码占用必须与正式 SKU 建档共用事务".into())
    }

    pub(crate) fn sku_source_mismatch() -> Error {
        Error::ConflictError("来源条码与公司 SKU 当前条码不一致，请先核对条码归属".into())
    }

    pub(crate) const SKU_SPECIFICATION_INVALID: &str = "同一规格名在 SKU 规格中出现多次";
    pub(crate) const SLOT_INVALID: &str = "身份排序位重复";
    pub(crate) const SORT_ORDER_INVALID: &str = "展示排序不能为负数";
    pub(crate) fn source_company_content_product_not_found() -> Error {
        Error::BusinessLogicError("商品当前修订不存在".into())
    }

    pub(crate) fn source_product_blocked() -> Error {
        Error::BusinessLogicError("来源对应公司商品已停用".into())
    }

    pub(crate) fn source_unit_conflict() -> Error {
        Error::ConflictError("来源单位对应多个公司单位，请明确选择公司计量单位".into())
    }

    pub(crate) const SPECIFICATION_DUPLICATE: &str = "规格集合中存在重复签名";
    pub(crate) fn specification_invalid() -> Error {
        Error::ValidationError("确认规格展示资料时，请指定对应的商品规格".into())
    }

    pub(crate) fn specification_not_found() -> Error {
        Error::NotFound("规格属性不存在".into())
    }

    pub(crate) const SPECIFICATION_REQUIRED: &str = "空规格签名必须为固定空规格签名";
    pub(crate) const SPECIFICATION_SELECTION_INVALID: &str = "请为该规格选择预设值或填写文字";
    pub(crate) const SPECIFICATION_TOO_LONG: &str = "规格值过长";
    pub(crate) const START_REQUIRED: &str = "修订序号必须从 1 开始";
    pub(crate) fn submission_number_invalid() -> Error {
        Error::ValidationError("本次差异确认的提交编号无效，请刷新页面后重试".into())
    }

    pub(crate) fn supplier_image_blocked() -> Error {
        Error::BusinessLogicError("供应商图片尚未归档".into())
    }

    pub(crate) fn supplier_product_restricted() -> Error {
        Error::ValidationError("从供应商商品库选品时，只能新增未上架的规格，规格编号由系统分配".into())
    }

    pub(crate) fn system_blocked() -> Error {
        Error::BusinessLogicError("系统的卡券根分类未设为卡券类型，请调整分类后再创建卡券类目".into())
    }

    pub(crate) const SYSTEM_PRODUCT_INVALID: &str = "系统卡券根分类的商品类型不是卡券";
    pub(crate) const TEMPLATE_NOT_FOUND: &str = "未找到产品报价表「对内」模板，请保留第 1 行原表头";
    pub(crate) fn unit_blocked() -> Error {
        Error::BusinessLogicError("基础单位已停用".into())
    }

    pub(crate) fn unit_delete_invalid() -> Error {
        Error::ValidationError("对应计量单位已停用或删除，请先维护单位字典".into())
    }

    pub(crate) const UNIT_INVALID: &str = "默认单位“张”已停用";
    pub(crate) const UNIT_NAME_REQUIRED: &str = "单位名称不能为空";
    pub(crate) const UNIT_NAME_TOO_LONG: &str = "单位名称过长";
    pub(crate) fn unit_not_found() -> Error {
        Error::NotFound("计量单位不存在".into())
    }

    pub(crate) const UNIT_REQUIRED: &str = "单位代码不能为空";
    pub(crate) const UNIT_RESULT_CHANGED: &str = "计量单位匹配结果已变化，请重新匹配后入库";
    pub(crate) const UNIT_TOO_LONG: &str = "单位代码过长";
    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) const VALIDATE_IDENTITY_POSITIONS_INVALID: &str = "身份排序位越界";
    pub(crate) const VOUCHER_CATEGORY_PROFILE_REVISION_NORMALIZE_REQUIRED_TEXT: &str = "卡券类目描述不能为空";
    pub(crate) fn write_disabled_product_product_not_found() -> Error {
        Error::NotFound("商品当前修订不存在".into())
    }

    pub(crate) fn xlsx_selection_invalid() -> Error {
        Error::ValidationError("请选择品牌 Excel 文件（.xlsx）".into())
    }

    pub(crate) const BARCODE_REQUIRED: &str = "条码不能为空";

    pub(crate) const LINKED_SKU_REQUIRED: &str = "关联的公司 SKU 不能为空，请重新选择";
}

pub(crate) mod handover_receipt {
    use crate::Error;

    pub(crate) fn product_command_invalid() -> Error {
        Error::Internal("商品交接命令回执无效".into())
    }

    pub(crate) fn submission_number_conflict() -> Error {
        Error::ConflictError("本次提交编号已用于另一项商品交接，请核对结果后重新发起交接".into())
    }
}

pub(crate) mod portal {
    use crate::Error;

    pub(crate) fn base_is_deleted_not_found() -> Error {
        Error::NotFound("找不到该新品提报单，请刷新列表后重试".into())
    }

    pub(crate) fn category_confirmation_blocked() -> Error {
        Error::BusinessLogicError("分类尚未完成有效匹配".into())
    }

    pub(crate) fn category_confirmation_failed() -> Error {
        Error::Internal("分类核对理由缺失".into())
    }

    pub(crate) fn category_confirmation_mapping_missing() -> Error {
        Error::Internal("新品生效映射缺失".into())
    }

    pub(crate) const CATEGORY_HIERARCHY_PRODUCT_BLOCKED: &str = "商品分类上级已停用";
    pub(crate) const COMMAND_DRAFT_ID_BASE_VALIDATION: &str = "建档决定与新品提报身份不一致";
    pub(crate) const CONVERSION_RESULT_REQUIRED: &str = "包装关系及转换结果必须由供应商明确确认后重新提交";
    pub(crate) fn current_submission_id_submission_missing() -> Error {
        Error::BusinessLogicError("申请缺少当前提交".into())
    }

    pub(crate) fn draft_supplier_id_not_found() -> Error {
        Error::NotFound("新品申请不存在".into())
    }

    pub(crate) const DUPLICATE_SKU_CANDIDATE_PRODUCT_SPECIFICATION_CONFLICT: &str =
        "所选商品规格资料不完整，请核对商品档案后再匹配";
    pub(crate) const ENSURE_CATEGORY_HIERARCHY_MAPPING_VALIDATION: &str = "分类映射须冻结完整根到叶路径";
    pub(crate) fn ensure_dictionaries_blocked() -> Error {
        Error::BusinessLogicError("品牌尚未完成有效匹配".into())
    }

    pub(crate) const ENSURE_SKU_RESULT_SKU_REQUIRED: &str = "本次新建 SKU 必须保持未上架";
    pub(crate) fn expected_actual_conflict() -> Error {
        Error::ConflictError("分类完整路径已变化，请重新核对每级分类".into())
    }

    pub(crate) fn expected_base_version_conflict() -> Error {
        Error::ConflictError("新品提报已变化，请刷新后重新核对".into())
    }

    pub(crate) fn handle_duplicate() -> Error {
        Error::ConflictError("该新品提报已处理，无需重复确认，请刷新查看最新状态".into())
    }

    pub(crate) fn hierarchy_len_invalid() -> Error {
        Error::ValidationError("分类完整层级非法".into())
    }

    pub(crate) fn id_version_input_blocked() -> Error {
        Error::BusinessLogicError("所选分类不存在".into())
    }

    pub(crate) const IMAGE_ATTACHMENT_DUPLICATE: &str = "新品图片或附件引用重复";
    pub(crate) const IMAGE_ATTACHMENT_VALIDATION: &str = "新品图片或附件数量过多";
    pub(crate) fn input_brand_raw_name_blocked() -> Error {
        Error::BusinessLogicError(
            "未知品牌尚未完成匹配；如确认为无品牌商品，请明确选择“无品牌”，不要与已有品牌混用".into(),
        )
    }

    pub(crate) fn input_missing() -> Error {
        Error::Internal("新品冻结输入缺失".into())
    }

    pub(crate) const IS_SOME_AND_TEXT_CHARS_INVALID: &str = "搜索文本过长";
    pub(crate) fn mapping_blocked() -> Error {
        Error::BusinessLogicError("映射字典已停用".into())
    }

    pub(crate) fn mapping_changed() -> Error {
        Error::ConflictError("映射字典已变化，请重新核对".into())
    }

    pub(crate) const MAPPING_MISMATCH: &str = "分类映射路径与所选叶分类不一致";
    pub(crate) const MAPPING_MISSING: &str = "分类映射路径缺失";
    pub(crate) fn mapping_required() -> Error {
        Error::Internal("分类映射必须来自真实新品生效决定".into())
    }

    pub(crate) const MAPPING_VALIDATION: &str = "分类映射冻结路径不完整或存在循环";
    pub(crate) const NAME_SUPPLIER_VALIDATION: &str = "内部名称只允许整理首尾空白，实质变化须退回供应商确认";
    pub(crate) const NODE_REVISION_INVALID: &str = "分类路径节点版本或商品类型无效";
    pub(crate) fn object_changed() -> Error {
        Error::ConflictError("申请或匹配对象已变化，请重新核对".into())
    }

    pub(crate) const PORTAL_PRODUCT_BLOCKED: &str = "商品分类已停用";
    pub(crate) const PRODUCT_CATEGORY_PATH_INCOMPATIBLE: &str = "商品分类路径与商品类型不兼容";
    pub(crate) fn product_blocked() -> Error {
        Error::BusinessLogicError("分类与商品类型不兼容".into())
    }

    pub(crate) fn product_changed() -> Error {
        Error::ConflictError("匹配商品已变化或不可用".into())
    }

    pub(crate) fn product_image_invalid() -> Error {
        Error::ValidationError("商品图片过多".into())
    }

    pub(crate) const PRODUCT_INVALID: &str = "商品分类路径非法";
    pub(crate) fn product_maintenance_changed() -> Error {
        Error::ConflictError("商品维护人主属组织已变化".into())
    }

    pub(crate) fn product_mapping_mismatch() -> Error {
        Error::BusinessLogicError("匹配商品的品牌或分类与内部确认映射不一致".into())
    }

    pub(crate) const PRODUCT_MISSING: &str = "候选商品当前资料缺失";
    pub(crate) const PRODUCT_NOT_FOUND: &str = "商品分类上级不存在";
    pub(crate) const PRODUCT_READ_REQUIRED: &str = "商品查重读取必须使用快照事务";
    pub(crate) fn product_specification_conflict() -> Error {
        Error::ConflictError("所选商品规格或计量单位已更新，请刷新后重新核对匹配".into())
    }

    pub(crate) const PRODUCT_SPECIFICATION_MISSING: &str = "所选商品规格缺少基础计量单位，请补充后再匹配";
    pub(crate) fn product_specification_not_found() -> Error {
        Error::ConflictError("找不到所选商品规格的版本，请刷新后重新匹配".into())
    }

    pub(crate) const QUANTITY_DISALLOWED: &str = "可供数量不能为负数";
    pub(crate) fn resolve_product_product_missing() -> Error {
        Error::ConflictError("匹配商品当前资料缺失".into())
    }

    pub(crate) const RESULT_MISSING: &str = "新品生效结果缺少供给";
    pub(crate) fn revision_invalid() -> Error {
        Error::ValidationError("分类完整层级身份或版本非法".into())
    }

    pub(crate) fn revision_mismatch() -> Error {
        Error::ValidationError("分类核对目标与完整路径版本不一致".into())
    }

    pub(crate) fn selection_not_found() -> Error {
        Error::BusinessLogicError("所选品牌不存在".into())
    }

    pub(crate) const SKU_CODE_DUPLICATE: &str = "SKU 订货编码重复";
    pub(crate) const SKU_DUPLICATE: &str = "SKU 行标识重复";
    pub(crate) const SKU_MAPPING_DUPLICATE: &str = "审核映射包含重复 SKU 行";
    pub(crate) const SKU_MAPPING_REQUIRED: &str = "审核映射必须完整包含本次全部 SKU";
    pub(crate) const SKU_MAPPING_VALIDATION: &str = "审核映射包含非本次提交的 SKU 行";
    pub(crate) fn sku_mismatch() -> Error {
        Error::BusinessLogicError("匹配SKU条码不一致，须重新核对".into())
    }

    pub(crate) fn sku_not_found() -> Error {
        Error::NotFound("匹配SKU不存在".into())
    }

    pub(crate) const SKU_REQUIRED: &str = "复用已有 SKU 必须显式提供匹配决定";
    pub(crate) fn sku_reservation_conflict() -> Error {
        Error::ConflictError("条码已被SKU占用，请明确匹配后重试".into())
    }

    pub(crate) const SKU_RESULT_DUPLICATE: &str = "新品生效结果包含重复 SKU";
    pub(crate) const SKU_RESULT_MISMATCH: &str = "新品结果与明确匹配的已有 SKU 不一致";
    pub(crate) const SKU_RESULT_REQUIRED: &str = "新品生效结果必须完整包含全部 SKU";
    pub(crate) const SKU_RESULT_VALIDATION: &str = "新品生效结果包含非本次提交的 SKU";
    pub(crate) const SKU_REVISION_MUST_BE_POSITIVE: &str = "匹配 SKU 版本必须为正数";
    pub(crate) const SKU_SPECIFICATION_DISALLOWED: &str = "多条提报规格不能重复匹配同一 SKU";
    pub(crate) const SKU_SPECIFICATION_VALIDATION: &str = "SKU 规格属性过多";
    pub(crate) const SKU_TERMS_REQUIRED: &str = "SKU 首次供给条款不能为空且必须为对象";
    pub(crate) const SKU_UNIT_REQUIRED: &str = "包装基础单位必须与 SKU 本次填写的单位一致";
    pub(crate) const SKUS_LEN_VALIDATION: &str = "一张新品提报最多包含 100 个 SKU";
    pub(crate) const SKUS_VALIDATION: &str = "新品至少需要一个 SKU";
    pub(crate) fn source_path_confirmation_source_original_category_path_invalid() -> Error {
        Error::ValidationError("分类核对不得改写原始完整路径".into())
    }

    pub(crate) const SUBMISSION_ALREADY_EFFECTIVE: &str = "待确认或已生效新品不能修改或重新提交";
    pub(crate) fn submission_missing() -> Error {
        Error::Internal("新品当前提交关联缺失".into())
    }

    pub(crate) const SUBMISSION_NOT_SUBMITTED: &str = "新品尚未提交";
    pub(crate) fn submission_save_conflict() -> Error {
        Error::ConflictError("本次提交已保存分类核对决定".into())
    }

    pub(crate) fn submission_task_conflict() -> Error {
        Error::ConflictError("本次提交或确认任务已被处理，请刷新后查看最新状态".into())
    }

    pub(crate) fn submission_task_invalid() -> Error {
        Error::Internal("新品当前提交决定或任务关联无效".into())
    }

    pub(crate) fn supplier_mapping_changed() -> Error {
        Error::ConflictError("供应商分类映射已变化，请重新核对".into())
    }

    pub(crate) fn supplier_mapping_missing() -> Error {
        Error::Internal("供应商分类映射缺少内部核对事实".into())
    }

    pub(crate) fn supplier_owner_mismatch() -> Error {
        Error::ValidationError("供应商归属缺失".into())
    }

    pub(crate) fn supplier_pagination_invalid() -> Error {
        Error::ValidationError("供应商或分页参数非法".into())
    }

    pub(crate) fn supplier_selection_disallowed() -> Error {
        Error::BusinessLogicError("不能直接替换供应商已选择的属性字典，请退回供应商确认或核对同义关系".into())
    }

    pub(crate) fn supplier_specification_invalid() -> Error {
        Error::ValidationError("供应商规格尚未匹配公司商品规格，请先完成匹配".into())
    }

    pub(crate) const SUPPLIER_TIME_INVALID: &str = "供应商填报时间无效";
    pub(crate) fn time_invalid() -> Error {
        Error::ValidationError("分类核对时间非法".into())
    }

    pub(crate) const TRIM_INVALID: &str = "重复匹配搜索不能为空";
    pub(crate) const UNIT_MAPPING_VALIDATION: &str = "单位同义映射须明确确认本行原始基础单位含义";
    pub(crate) const UNIT_QUANTITY_MUST_BE_POSITIVE: &str = "每个包装的基础单位数量必须大于零";
    pub(crate) fn validate_confirmation_invalid() -> Error {
        Error::ValidationError("分类层级缺失".into())
    }
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) const ATTACHMENT_INVALID: &str = "所选附件尚未上传，请上传后再提交";
    pub(crate) const FILE_INVALID: &str = "有已上传文件未关联到本次操作，请核对附件后再提交";
    pub(crate) const FILE_MISSING: &str = "缺少上传文件的信息，请重新选择并上传文件";
    pub(crate) fn object_number_required() -> Error {
        Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
    }

    pub(crate) fn persist_failed() -> Error {
        Error::Internal("审计端口未接线".into())
    }
}

pub(crate) mod source_sync {
    use crate::Error;

    pub(crate) fn field_disallowed() -> Error {
        Error::ValidationError("差异字段不能重复".into())
    }

    pub(crate) fn image_required() -> Error {
        Error::ValidationError("编辑图片必须是当前可选的已归档素材".into())
    }

    pub(crate) fn product_field_invalid() -> Error {
        Error::ValidationError("商品资料字段类型或内容无效".into())
    }

    pub(crate) fn product_source_changed() -> Error {
        Error::ConflictError("商品或来源资料已变化，请重新比较".into())
    }

    pub(crate) fn product_specification_changed() -> Error {
        Error::ConflictError("商品规格已变化，请重新比较".into())
    }

    pub(crate) fn product_supplier_forbidden() -> Error {
        Error::Forbidden("仅可选用当前商品或本次已核验的供应商图片".into())
    }

    pub(crate) fn selection_field_invalid() -> Error {
        Error::ValidationError("请选择需要确认的差异字段".into())
    }

    pub(crate) fn submission_number_conflict() -> Error {
        Error::ConflictError("本次提交编号已用于其他差异确认操作，请刷新后重新提交".into())
    }

    pub(crate) fn supplier_image_blocked() -> Error {
        Error::BusinessLogicError("供应商图片尚未核验或归档，请保留公司版本或先完成素材核验".into())
    }

    pub(crate) fn validate_decisions_conflict() -> Error {
        Error::ConflictError("差异已变化，请重新比较".into())
    }

    pub(crate) fn validate_decisions_invalid() -> Error {
        Error::ValidationError("编辑后确认必须填写内容".into())
    }

    // 公司资料与供应商来源合并阻断。
    pub(crate) const SUPPLIER_IMAGES_REQUIRE_VERIFICATION: &str =
        "供应商图片尚未核验或归档，请保留公司版本或先完成素材核验";

    pub(crate) fn company_field_capacity_exceeded(field: &str, max: usize) -> String {
        format!("供应商{field}超过公司字段的{max}字限制，请编辑整理后确认；完整来源资料已保留")
    }
}
