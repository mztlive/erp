//! Response contracts for access-control integration cases.
use std::error::Error;

use serde_json::{Value, json};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

pub fn verify_managed_scope(
    scope: &Value,
    target_id: &str,
    term: &Value,
    previous_version: u64,
) -> Result<()> {
    let Some([item]) = scope["items"].as_array().map(Vec::as_slice) else {
        return Err("expected the managed account's single saved scope".into());
    };
    expect_field(item, "user_id", &json!(target_id))?;
    expect_field(item, "resource", &json!("work_item"))?;
    expect_field(item, "action", &json!("manage"))?;
    expect_field(&item["expression"], "alternatives", &json!([[term]]))?;
    expect_field(scope, "retired_items", &json!([]))?;
    let Some([business]) = scope["businesses"].as_array().map(Vec::as_slice) else {
        return Err("expected only the managed account's work_item business".into());
    };
    expect_field(business, "resource", &json!("work_item"))?;
    expect_field(business, "actions", &json!(["manage"]))?;
    expect_field(business, "configurable_actions", &json!(["manage"]))?;
    if !scope["policy_version"].as_u64().is_some_and(|version| version > previous_version) {
        return Err("expected the current policy version after saving the managed account's scope".into());
    }
    Ok(())
}

pub fn expect_field(body: &Value, field: &str, expected: &Value) -> Result<()> {
    if body.get(field) != Some(expected) {
        return Err(format!("expected response field {field} to equal {expected}").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_scope_requires_the_targets_saved_configuration() {
        let term = json!({
            "scope_type": "organization", "target_dimension": "internal_org",
            "target_mode": "own_org", "include_descendants": false, "scope_targets": [],
        });
        let mut scope = json!({
            "items": [{
                "user_id": "managed", "resource": "work_item", "action": "manage",
                "expression": {"alternatives": [[term]]},
            }],
            "retired_items": [],
            "businesses": [{"resource": "work_item", "actions": ["manage"], "configurable_actions": ["manage"]}],
            "policy_version": 2,
        });
        assert!(verify_managed_scope(&scope, "managed", &term, 1).is_ok());
        assert!(verify_managed_scope(&scope, "managed", &term, 2).is_err());
        assert!(verify_managed_scope(&scope, "another-user", &term, 1).is_err());
        scope["items"][0]["expression"]["alternatives"] = json!([]);
        assert!(verify_managed_scope(&scope, "managed", &term, 1).is_err());
        scope["items"] = json!([]);
        assert!(verify_managed_scope(&scope, "managed", &term, 1).is_err());
    }
}
