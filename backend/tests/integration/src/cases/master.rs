//! Master-data scenarios that arrange and verify their own data through the API.

mod brand_lifecycle;
mod bulk;
mod catalog;
mod catalog_assets;
mod catalog_imports;
mod contracts;
mod customer;
mod customer_center;
mod customer_imports;
mod dictionary;
mod documents;
mod legacy;
mod legacy_history;
mod legacy_more;
mod parties;
mod party_supplement;
mod products;
mod quality;
pub(super) mod quality_mixed;
mod sellable;
mod settlement;
mod source;
mod source_diff;

use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::TestSession;
use crate::fixture::Result;
use crate::spec::{CaseHandler, RegisteredCase, ScenarioFn, bind_template, expect_field};

pub fn cases() -> Vec<RegisteredCase> {
    contracts::GROUPS
        .iter()
        .flat_map(|&(module, scenario, entries)| {
            entries.iter().map(move |&(id, expected_contract)| RegisteredCase {
                id,
                module,
                expected_contract,
                handler: CaseHandler::Scenario(scenario),
            })
        })
        .collect()
}

type Contracts = (&'static str, ScenarioFn, &'static [(&'static str, &'static str)]);

struct Admin<'a> {
    session: &'a TestSession,
    token: String,
}

impl<'a> Admin<'a> {
    fn login(session: &'a TestSession) -> Result<Self> {
        Ok(Self { session, token: session.login_admin()? })
    }

    fn request(&self, method: &str, path: &str, payload: Option<&Value>, status: u16) -> Result<Value> {
        let body = self.session.request(method, path, Some(&self.token), payload, status)?;
        expect_field(&body, "success", &json!(status < 400))?;
        Ok(body)
    }

    fn get(&self, path: &str) -> Result<Value> {
        Ok(self.request("GET", path, None, 200)?["data"].clone())
    }

    fn send(&self, method: &str, path: &str, payload: &Value) -> Result<Value> {
        Ok(self.request(method, path, Some(payload), 200)?["data"].clone())
    }

    fn case(&self, case: &Case, vars: &[(&str, &str)], numbers: &[(&str, u64)]) -> Result<Value> {
        let path = bind_template(&case.url, vars)?;
        let payload = payload(case, vars, numbers)?;
        self.request(&case.method, &path, payload.as_ref(), case.expected_status)
    }

    fn with_permissions(&self, permissions: &[&str]) -> Result<Self> {
        let role = self.send(
            "POST",
            "/admin/roles",
            &json!({
                "name": "API integration fixture role", "permissions": permissions
            }),
        )?;
        let role = role.as_str().ok_or("expected a fixture role ID")?;
        let account = "api-integration-limited";
        self.send(
            "POST",
            "/admin/admins",
            &json!({
                "account": account, "name": "API integration fixture account",
                "password": self.session.admin_password(), "role_ids": [role]
            }),
        )?;
        Ok(Self { session: self.session, token: self.session.login(account, self.session.admin_password())? })
    }
}

fn payload(case: &Case, vars: &[(&str, &str)], numbers: &[(&str, u64)]) -> Result<Option<Value>> {
    if case.payload.is_empty() {
        return Ok(None);
    }
    let mut template = case.payload.clone();
    for (key, number) in numbers {
        template = template.replace(&format!(r#""${{{key}}}""#), &number.to_string());
    }
    Ok(Some(serde_json::from_str(&bind_template(&template, vars)?)?))
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    value[field]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("expected non-empty {field} in {value}").into())
}

fn number(value: &Value, field: &str) -> Result<u64> {
    value[field].as_u64().ok_or_else(|| format!("expected numeric {field} in {value}").into())
}

fn page(data: &Value, current_page: u64, size: u64) -> Result<&[Value]> {
    expect_field(data, "page", &json!(current_page))?;
    expect_field(data, "page_size", &json!(size))?;
    let total = number(data, "total")?;
    let items = data["items"].as_array().ok_or("expected a page of items")?;
    if items.len() as u64 > size || items.len() as u64 > total {
        return Err(format!("invalid page counts in {data}").into());
    }
    Ok(items)
}

fn one(data: &Value, size: u64) -> Result<&Value> {
    expect_field(data, "total", &json!(1))?;
    match page(data, 1, size)? {
        [item] => Ok(item),
        _ => Err(format!("expected one matching item in {data}").into()),
    }
}

fn empty(data: &Value) -> Result<()> {
    expect_field(data, "total", &json!(0))?;
    expect_field(data, "items", &json!([]))
}

fn error(body: &Value, code: &str, field: Option<&str>) -> Result<()> {
    expect_field(body, "code", &json!(code))?;
    if let Some(field) = field {
        text(&body["fieldErrors"], field)?;
    }
    Ok(())
}

fn message_contains(body: &Value, fragment: &str) -> Result<()> {
    let message = text(body, "errorMessage")?;
    if message.contains(fragment) {
        Ok(())
    } else {
        Err(format!("expected error message to contain {fragment:?}, got {message:?}").into())
    }
}

fn changed(before: &Value, after: &Value) -> Result<()> {
    let previous_version = number(before, "version")?;
    let version = number(after, "version")?;
    if version > previous_version {
        Ok(())
    } else {
        Err(format!("expected version to advance beyond {previous_version}, received {version}").into())
    }
}
