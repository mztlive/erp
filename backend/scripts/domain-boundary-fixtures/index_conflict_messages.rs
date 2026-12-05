pub fn catalog(index_name: &str) -> Option<&'static str> {
    match index_name {
        "uk_builtin" | "uk_partial" | "uk_options" => Some("已有资料"),
        "uk_renamed" => Some("已改名的索引"),
        _ => None,
    }
}
