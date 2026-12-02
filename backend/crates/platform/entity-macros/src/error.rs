use syn::{Error, Ident};

pub(crate) fn entity_derive_requires_struct(name: &Ident) -> Error {
    Error::new_spanned(name, "Entity 派生仅支持结构体")
}

pub(crate) fn entity_derive_requires_named_fields(name: &Ident) -> Error {
    Error::new_spanned(name, "Entity 派生要求具名结构体并含有 base 字段")
}

pub(crate) fn entity_derive_requires_base(name: &Ident) -> Error {
    Error::new_spanned(name, "Entity 派生要求含有 base 字段")
}
