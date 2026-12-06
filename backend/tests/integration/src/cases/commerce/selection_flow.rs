use serde_json::{Value, json};

use crate::catalog::Case;
use crate::client::{HttpResponse, TestSession};
use crate::fixture::Result;
use crate::spec::{ABSENT_FIXTURE_ID, bind_template, expect_field};

use super::fixtures::{CommerceFixture, Multipart};
use super::selection::SELECTION_PASSWORD;
use super::{array, documented_request, request, text, version};

const BOOKS: &str = "/admin/sales-selection-books";
const PROPOSALS: &str = "/admin/sales-selection-proposals";
const PUBLIC: &str = "/public/selection";
const PUBLIC_ACCESS: &str = "X-Selection-Access";
const SAVE_KEY: &str = "it-public-selection-save";
const SUBMIT_KEY: &str = "it-public-selection-submit";
const JPEG: &[u8] =
    include_bytes!("../../../../../bin/http/supply/src/supplier_portal/fixtures/black-2x2.jpg");
const JPEG_MIME: &str = "image/jpeg";

pub(super) fn public(case: &Case, session: &TestSession) -> Result<()> {
    if case.id == "TC_1234" {
        let response =
            send_documented(session, case, &[("missing_selection_link_token", ABSENT_FIXTURE_ID)], None)?;
        return rejection(&response, "NOT_FOUND", "选品链接");
    }
    let book = Book::new(session)?;
    let link = book.publish()?;
    if matches!(case.id.as_str(), "TC_1235" | "TC_2992" | "TC_3030") {
        return public_lifecycle(case, &book, &link);
    }
    let (access, initial) = book.unlock(&link, SELECTION_PASSWORD)?;
    let item = single(&initial, "items")?;
    let item_id = text(item, "item_id")?;
    let base_version = session_version(&initial)?;
    let variables = [("selection_link_token", link.as_str()), ("selection_access_token", access.as_str())];
    match case.id.as_str() {
        "TC_1232" | "TC_1251" => {
            let unlocked = send_documented(session, case, &variables, Some(&access))?;
            expect_field(&unlocked, "data", &initial)
        },
        "TC_1238" => {
            let response = send_documented(session, case, &variables, None)?;
            field_error(&response, "password")
        },
        "TC_1248" | "TC_3031" => {
            let response = send_documented(session, case, &variables, None)?;
            rejection(&response, "QUERY_INVALID", "查询条件")
        },
        "TC_1250" | "TC_1259" => {
            let response = send_documented(session, case, &variables, Some(&access))?;
            rejection(&response, "BUSINESS_RULE_BLOCKED", "仅支持整套选择")?;
            check_current(&book, &link, &access, &initial)
        },
        _ => {
            let flow = PublicFlow { book: &book, link: &link, access: &access, item_id };
            if matches!(
                case.id.as_str(),
                "TC_1243"
                    | "TC_1244"
                    | "TC_1245"
                    | "TC_1246"
                    | "TC_1255"
                    | "TC_1256"
                    | "TC_3003"
                    | "TC_3004"
                    | "TC_3005"
                    | "TC_3006"
                    | "TC_3032"
            ) {
                flow.submit_case(case, base_version)
            } else {
                flow.save_case(case, &initial)
            }
        },
    }
}

fn public_lifecycle(case: &Case, book: &Book<'_>, link: &str) -> Result<()> {
    if case.id == "TC_1235" {
        book.command("close", "it-selection-close-before-public-page")?;
        let response =
            send_documented(book.base.session, case, &[("closed_selection_link_token", link)], None)?;
        return ended(&response["data"]);
    }
    let rotated = book.command("rotate-link", "it-selection-rotate-before-old-page")?;
    let fresh = book.link()?;
    expect_field(&rotated, "public_path", &Value::Null)?;
    if fresh == link {
        return Err("link rotation returned the existing public token".into());
    }
    book.unlock(&fresh, SELECTION_PASSWORD)?;
    let response = send_documented(book.base.session, case, &[("old_selection_link_token", link)], None)?;
    rejection(&response, "NOT_FOUND", "选品链接")
}

struct PublicFlow<'a, 's> {
    book: &'a Book<'s>,
    link: &'a str,
    access: &'a str,
    item_id: &'a str,
}

impl PublicFlow<'_, '_> {
    fn save_case(&self, case: &Case, initial: &Value) -> Result<()> {
        let session = self.book.base.session;
        let initial_version = session_version(initial)?;
        let before = if matches!(
            case.id.as_str(),
            "TC_2994" | "TC_2995" | "TC_2996" | "TC_3002" | "TC_3028" | "TC_3029"
        ) {
            self.save(initial_version, if case.id == "TC_2994" { 2 } else { 1 })?
        } else {
            initial.clone()
        };
        let saved_version = session_version(&before)?;
        let expected = if case.id == "TC_2994" { initial_version } else { saved_version };
        let key = if case.id == "TC_2994" { SAVE_KEY } else { "it-test-save" };
        let (path, payload) = self.documented(case, key, expected, initial_version)?;
        let result = public_json(
            session,
            &case.method,
            &path,
            Some(self.access),
            Some(&payload),
            case.expected_status,
        )?;
        match case.id.as_str() {
            "TC_1240" | "TC_1242" => field_error(&result, "idempotency_key")?,
            "TC_2995" | "TC_3028" | "TC_3029" => expect_field(&result, "code", &json!("CONFLICT"))?,
            "TC_2996" => expect_field(&result, "code", &json!("INVALID_REQUEST"))?,
            "TC_2997" | "TC_2998" | "TC_2999" => rejection(&result, "INVALID_REQUEST", "100000")?,
            _ => {},
        }
        if case.expected_status >= 400 {
            return check_current(self.book, self.link, self.access, &before);
        }
        let data = &result["data"];
        if case.id == "TC_2994" {
            expect_field(&result, "data", &before)?;
        } else {
            expect_field(data, "kind", &json!("SELECTING"))?;
            if session_version(data)? <= saved_version {
                return Err("saved selection session did not advance".into());
            }
            if case.id == "TC_3002" {
                expect_field(data, "choices", &json!([]))?;
                expect_field(data, "total_amount", &json!("0.00"))?;
            } else {
                let quantity =
                    payload["choices"][0]["quantity"].as_u64().ok_or("missing selection quantity")?;
                check_choice(data, "choices", self.item_id, quantity, &initial["items"][0]["price"])?;
            }
        }
        check_current(self.book, self.link, self.access, data)
    }

    fn submit_case(&self, case: &Case, initial_version: u64) -> Result<()> {
        let saved = self.save(initial_version, 2)?;
        let saved_version = session_version(&saved)?;
        let (path, payload) = self.documented(case, SUBMIT_KEY, saved_version, initial_version)?;
        let prior = if matches!(
            case.id.as_str(),
            "TC_1246" | "TC_1256" | "TC_3003" | "TC_3004" | "TC_3005" | "TC_3006"
        ) {
            let submitted = self.submit(saved_version)?;
            if matches!(case.id.as_str(), "TC_3005" | "TC_3006") {
                self.book.command("revoke-link", "it-revoke-before-public-replay")?;
            }
            Some(submitted)
        } else {
            None
        };
        let supply_access = !matches!(case.id.as_str(), "TC_1244" | "TC_3032");
        let body = (!case.payload.is_empty()).then_some(&payload);
        let result = public_json(
            self.book.base.session,
            &case.method,
            &path,
            supply_access.then_some(self.access),
            body,
            case.expected_status,
        )?;
        if case.expected_status >= 400 {
            if supply_access {
                field_error(&result, "idempotency_key")?;
            } else {
                expect_field(&result, "code", &json!("PERMISSION_DENIED"))?;
            }
            check_current(self.book, self.link, self.access, &saved)?;
            return self.book.proposal_count(0);
        }
        let data = &result["data"];
        if matches!(case.id.as_str(), "TC_3005" | "TC_3006") {
            ended(data)?;
            return self.assert_one_proposal(&prior.ok_or("missing prior submitted receipt")?, &saved);
        }
        if let Some(prior) = prior {
            expect_field(data, "receipt", &prior["receipt"])?;
        }
        expect_field(data, "kind", &json!("RECEIPT"))?;
        self.assert_one_proposal(data, &saved)
    }

    fn assert_one_proposal(&self, data: &Value, saved: &Value) -> Result<()> {
        let receipt = &data["receipt"];
        expect_field(receipt, "items", &saved["choices"])?;
        expect_field(receipt, "total_amount", &saved["total_amount"])?;
        let number = text(receipt, "proposal_no")?;
        let detail = self.book.detail()?;
        let proposal_id = text(&detail, "proposal_id")?;
        let stored = self.book.base.request("GET", &format!("{PROPOSALS}/{proposal_id}"), None)?;
        expect_field(&stored, "proposal_no", &json!(number))?;
        expect_field(&stored, "booklet_id", &json!(self.book.id))?;
        expect_field(&stored, "total_amount", &receipt["total_amount"])?;
        self.book.proposal_count(1)
    }

    fn documented(&self, case: &Case, key: &str, expected: u64, stale: u64) -> Result<(String, Value)> {
        let expected_text = expected.to_string();
        let stale_text = stale.to_string();
        let variables = [
            ("selection_link_token", self.link),
            ("selection_access_token", self.access),
            ("display_item_id", self.item_id),
            ("idempotency_key", key),
            ("expected_session_version", &expected_text),
            ("stale_session_version", &stale_text),
        ];
        let path = bind_template(&case.url, &variables)?;
        let mut payload = if case.payload.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&bind_template(&case.payload, &variables)?)?
        };
        if payload.get("expected_session_version").is_some() {
            payload["expected_session_version"] =
                json!(if case.payload.contains("${stale_session_version}") { stale } else { expected });
        }
        Ok((path, payload))
    }

    fn save(&self, expected: u64, quantity: u64) -> Result<Value> {
        let result = public_json(
            self.book.base.session,
            "POST",
            &format!("{PUBLIC}/{}/session", self.link),
            Some(self.access),
            Some(&json!({
                "idempotency_key": SAVE_KEY, "expected_session_version": expected,
                "choices": [{"item_id": self.item_id, "quantity": quantity}],
            })),
            200,
        )?;
        Ok(result["data"].clone())
    }

    fn submit(&self, expected: u64) -> Result<Value> {
        let result = public_json(
            self.book.base.session,
            "POST",
            &format!("{PUBLIC}/{}/submit", self.link),
            Some(self.access),
            Some(&json!({"idempotency_key": SUBMIT_KEY, "expected_session_version": expected})),
            200,
        )?;
        Ok(result["data"].clone())
    }
}

pub(in crate::cases) struct Book<'s> {
    pub base: CommerceFixture<'s>,
    pub id: String,
    pub sku_id: String,
}

impl<'s> Book<'s> {
    pub fn new(session: &'s TestSession) -> Result<Self> {
        let base = CommerceFixture::new(session)?;
        let sku = base.product()?;
        Self::with_sku(base, text(&sku, "id")?)
    }

    pub fn with_sku(base: CommerceFixture<'s>, sku_id: &str) -> Result<Self> {
        let created = base.request("POST", BOOKS, Some(&create_payload(&base.customer_id, sku_id)))?;
        expect_field(&created, "status", &json!("PREPARING"))?;
        Ok(Self { base, id: text(&created, "id")?.to_owned(), sku_id: sku_id.to_owned() })
    }

    pub fn path(&self) -> String {
        format!("{BOOKS}/{}", self.id)
    }

    pub fn detail(&self) -> Result<Value> {
        self.base.request("GET", &self.path(), None)
    }

    pub fn prepare(&self) -> Result<Value> {
        self.base.session.tick_sales_selection()?;
        let prepared = self.detail()?;
        if prepared["status"] != "PENDING_PUBLISH" {
            return Err(format!(
                "selection worker did not prepare booklet: {}",
                prepared["last_prepare_failure"]
            )
            .into());
        }
        expect_field(&prepared, "status", &json!("PENDING_PUBLISH"))?;
        Ok(prepared)
    }

    pub fn publish(&self) -> Result<String> {
        let prepared = self.prepare()?;
        let published = self.base.request(
            "POST",
            &format!("{}/publish", self.path()),
            Some(&json!({
                "idempotency_key": "it-selection-flow-publish", "expected_version": version(&prepared)?,
                "batch_id": text(&prepared, "batch_id")?,
            })),
        )?;
        expect_field(&published, "status", &json!("PUBLISHED"))?;
        self.link()
    }

    pub fn link(&self) -> Result<String> {
        let link = self.base.request("GET", &format!("{}/link", self.path()), None)?;
        Ok(path_token(text(&link, "public_path")?)?.to_owned())
    }

    pub fn command(&self, action: &str, key: &str) -> Result<Value> {
        self.base.request(
            "POST",
            &format!("{}/{action}", self.path()),
            Some(&json!({
                "idempotency_key": key, "expected_version": version(&self.detail()?)?,
            })),
        )
    }

    pub fn unlock(&self, link: &str, password: &str) -> Result<(String, Value)> {
        let result = public_json(
            self.base.session,
            "POST",
            &format!("{PUBLIC}/{link}/unlock"),
            None,
            Some(&json!({"password": password})),
            200,
        )?;
        let data = &result["data"];
        let page = &data["page"];
        expect_field(page, "kind", &json!("SELECTING"))?;
        Ok((text(data, "access_token")?.to_owned(), page.clone()))
    }

    fn proposal_count(&self, count: u64) -> Result<()> {
        let list = self.base.request(
            "GET",
            &format!("{PROPOSALS}?page=1&page_size=10&customer_id={}", self.base.customer_id),
            None,
        )?;
        expect_field(&list["page"], "total", &json!(count))
    }
}

pub(super) fn create_payload(customer_id: &str, sku_id: &str) -> Value {
    json!({
        "idempotency_key": "it-selection-flow-create", "customer_id": customer_id,
        "form": "SINGLE_SKU", "access_password": SELECTION_PASSWORD,
        "pool_source_kind": "SELECTION", "sku_ids": [sku_id],
    })
}

pub(super) fn path_token(path: &str) -> Result<&str> {
    path.strip_prefix("/s/")
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "invalid public selection path".into())
}

pub(super) fn send_documented(
    session: &TestSession,
    case: &Case,
    vars: &[(&str, &str)],
    access: Option<&str>,
) -> Result<Value> {
    let path = bind_template(&case.url, vars)?;
    let payload = if case.payload.is_empty() {
        None
    } else {
        Some(serde_json::from_str(&bind_template(&case.payload, vars)?)?)
    };
    public_json(session, &case.method, &path, access, payload.as_ref(), case.expected_status)
}

fn public_json(
    session: &TestSession,
    method: &str,
    path: &str,
    access: Option<&str>,
    payload: Option<&Value>,
    status: u16,
) -> Result<Value> {
    let body = payload.map(serde_json::to_vec).transpose()?;
    let response = public_bytes(session, method, path, access, body.as_deref())?;
    response.expect_status(method, path, status)?;
    let result = response.json()?;
    expect_field(&result, "success", &json!(status < 400))?;
    Ok(result)
}

fn public_bytes(
    session: &TestSession,
    method: &str,
    path: &str,
    access: Option<&str>,
    body: Option<&[u8]>,
) -> Result<HttpResponse> {
    let mut headers = Vec::new();
    if let Some(access) = access {
        headers.push((PUBLIC_ACCESS, access));
    }
    if body.is_some() {
        headers.push(("content-type", "application/json"));
    }
    session.send(method, path, &headers, body)
}

pub(super) fn rejection(body: &Value, code: &str, message: &str) -> Result<()> {
    expect_field(body, "code", &json!(code))?;
    expect_field(body, "data", &Value::Null)?;
    if !text(body, "errorMessage")?.contains(message) {
        return Err(format!("expected {message:?} in rejection, got {body}").into());
    }
    Ok(())
}

pub(super) fn field_error(body: &Value, field: &str) -> Result<()> {
    expect_field(body, "code", &json!("REQUEST_FIELD_INVALID"))?;
    text(&body["fieldErrors"], field)?;
    Ok(())
}

pub(super) fn ended(page: &Value) -> Result<()> {
    expect_field(page, "kind", &json!("ENDED"))?;
    expect_field(page, "items", &json!([]))?;
    expect_field(page, "choices", &json!([]))?;
    expect_field(page, "receipt", &Value::Null)
}

pub(super) fn single<'a>(body: &'a Value, field: &str) -> Result<&'a Value> {
    let [item] = array(body, field)? else {
        return Err(format!("expected one {field} item, got {body}").into());
    };
    Ok(item)
}

pub(super) fn session_version(page: &Value) -> Result<u64> {
    page["session_version"].as_u64().ok_or_else(|| format!("missing public session version in {page}").into())
}

fn check_current(book: &Book<'_>, link: &str, access: &str, before: &Value) -> Result<()> {
    let read = public_json(book.base.session, "GET", &format!("{PUBLIC}/{link}"), Some(access), None, 200)?;
    for field in ["kind", "session_version", "choices", "total_amount", "receipt"] {
        expect_field(&read["data"], field, &before[field])?;
    }
    Ok(())
}

fn check_choice(data: &Value, field: &str, item_id: &str, quantity: u64, price: &Value) -> Result<()> {
    let choice = single(data, field)?;
    expect_field(choice, "item_id", &json!(item_id))?;
    expect_field(choice, "quantity", &json!(quantity))?;
    let unit_price = price.as_str().ok_or("missing server display price")?;
    let (whole, cents) = unit_price.split_once('.').ok_or("price is missing its decimal scale")?;
    let amount = (whole.parse::<u64>()? * 100 + cents.parse::<u64>()?) * quantity;
    let total = json!(format!("{}.{:02}", amount / 100, amount % 100));
    expect_field(choice, "line_amount", &total)?;
    expect_field(data, "total_amount", &total)
}

pub(super) fn admin(case: &Case, session: &TestSession) -> Result<()> {
    if matches!(case.id.as_str(), "TC_1181" | "TC_1184" | "TC_3008") {
        let base = CommerceFixture::new(session)?;
        let response = documented_request(session, case, &base.token, &[("customer_id", &base.customer_id)])?;
        return rejection(&response, "QUERY_INVALID", "查询条件");
    }
    if matches!(case.id.as_str(), "TC_1186" | "TC_3009") {
        let base = CommerceFixture::new(session)?;
        let sku = base.product()?;
        let response = documented_request(
            session,
            case,
            &base.token,
            &[("customer_id", &base.customer_id), ("sellable_sku_id", text(&sku, "id")?)],
        )?;
        field_error(&response, "idempotency_key")?;
        let list = base.request("GET", &format!("{BOOKS}?customer_id={}", base.customer_id), None)?;
        return expect_field(&list["page"], "total", &json!(0));
    }
    let book = Book::new(session)?;
    if matches!(case.id.as_str(), "TC_1182" | "TC_3007") {
        return proposal_detail(case, &book);
    }
    if matches!(
        case.id.as_str(),
        "TC_1207"
            | "TC_1208"
            | "TC_1210"
            | "TC_1212"
            | "TC_1213"
            | "TC_1225"
            | "TC_1226"
            | "TC_1227"
            | "TC_1228"
            | "TC_1229"
            | "TC_1260"
            | "TC_1262"
            | "TC_2984"
    ) {
        return link_command(case, &book);
    }

    let prepared = if matches!(
        case.id.as_str(),
        "TC_1192"
            | "TC_1193"
            | "TC_1194"
            | "TC_1198"
            | "TC_1199"
            | "TC_1200"
            | "TC_1201"
            | "TC_1204"
            | "TC_1220"
            | "TC_1221"
            | "TC_2983"
            | "TC_2986"
            | "TC_2987"
            | "TC_2989"
            | "TC_3011"
            | "TC_3014"
            | "TC_3016"
            | "TC_3017"
    ) {
        book.prepare()?
    } else if matches!(case.id.as_str(), "TC_2988" | "TC_3015") {
        book.publish()?;
        book.detail()?
    } else {
        book.detail()?
    };
    let old_batch = prepared["batch_id"].as_str().unwrap_or_default();
    let before = if matches!(case.id.as_str(), "TC_2986" | "TC_3016") {
        book.base.request("POST", &format!("{}/prepare", book.path()), Some(&json!({
            "idempotency_key": "it-selection-regenerate-before-stale-batch", "expected_version": version(&prepared)?,
            "kind": "RE_PREPARE",
        })))?;
        let new_batch = book.prepare()?;
        if new_batch["batch_id"] == old_batch {
            return Err("regenerating the prepared booklet did not produce a new batch".into());
        }
        new_batch
    } else {
        prepared.clone()
    };
    let outsider = if matches!(case.id.as_str(), "TC_2981" | "TC_3012") {
        Some(
            book.base
                .provision("it-other-selection-sales", &["sales_selection_booklet:get", "customer:detail"])?
                .1,
        )
    } else {
        None
    };
    let result = book.documented(case, &before, old_batch, outsider.as_deref())?;
    let after = book.detail()?;

    if case.expected_status >= 400 {
        match case.id.as_str() {
            "TC_1179" | "TC_1199" => rejection(&result, "QUERY_INVALID", "查询条件")?,
            "TC_1190" | "TC_1193" | "TC_1201" | "TC_1261" | "TC_3010" | "TC_3011" | "TC_3027" => {
                field_error(&result, "expected_version")?
            },
            "TC_1197" | "TC_1204" | "TC_1209" | "TC_1211" | "TC_1214" | "TC_1216" | "TC_3013" | "TC_3018"
            | "TC_3019" | "TC_3020" | "TC_3021" | "TC_3022" | "TC_3023" | "TC_3024" | "TC_3025" => {
                field_error(&result, "idempotency_key")?
            },
            "TC_2981" | "TC_2989" | "TC_3012" | "TC_3014" => {
                expect_field(&result, "code", &json!("NOT_FOUND"))?;
                expect_field(&result, "data", &Value::Null)?;
            },
            "TC_3026" => rejection(&result, "NOT_FOUND", "会话")?,
            "TC_2983" | "TC_3017" => rejection(&result, "INVALID_REQUEST", "可复制")?,
            "TC_2986" | "TC_3016" => rejection(&result, "INVALID_REQUEST", "重新预览")?,
            "TC_2988" | "TC_3015" => rejection(&result, "INVALID_REQUEST", "待发布")?,
            _ => return Err(format!("unexpected invalid selection admin case {}", case.id).into()),
        }
        return expect_unchanged(&before, &after);
    }

    let data = &result["data"];
    expect_field(data, "id", &json!(book.id))?;
    expect_field(data, "version", &after["version"])?;
    if version(data)? <= version(&before)? {
        return Err("maintaining the current prepared booklet did not advance its version".into());
    }
    let item = single(data, "items")?;
    let stored = single(&after, "items")?;
    for field in ["item_id", "removed", "price"] {
        expect_field(stored, field, &item[field])?;
    }
    match case.id.as_str() {
        "TC_1192" | "TC_1194" => {
            expect_field(single(&before, "items")?, "price", &json!("20.00"))?;
            expect_field(item, "price", &json!("22.00"))
        },
        "TC_2987" => {
            expect_field(item, "sku_id", &json!(book.sku_id))?;
            expect_field(item, "price", &json!("25.00"))?;
            expect_field(item, "reference_prices", &single(&before, "items")?["reference_prices"])?;
            let revisions =
                book.base.request("GET", &format!("/admin/sku-revisions?sku_id={}", book.sku_id), None)?;
            expect_field(single(&revisions, "items")?, "sales_visible_price_gross", &json!("20.00"))
        },
        "TC_1198" | "TC_1200" | "TC_1220" | "TC_1221" => {
            expect_field(item, "item_id", &single(&before, "items")?["item_id"])?;
            expect_field(item, "removed", &json!(true))?;
            expect_field(data, "removed_count", &json!(1))?;
            expect_field(data, "display_count", &json!(0))
        },
        _ => Err(format!("unexpected selection maintenance case {}", case.id).into()),
    }
}

fn proposal_detail(case: &Case, book: &Book<'_>) -> Result<()> {
    let link = book.publish()?;
    let submitted = book.submit_saved(&link)?;
    let detail = book.detail()?;
    let proposal = text(&detail, "proposal_id")?;
    let (token, expected) = if case.id == "TC_3007" {
        let (_, token) = book.base.provision(
            "it-other-selection-proposal-user",
            &["sales_selection_proposal:get", "customer:detail"],
        )?;
        (token, false)
    } else {
        (book.base.token.clone(), true)
    };
    let result = documented_request(book.base.session, case, &token, &[("selection_proposal_id", proposal)])?;
    if !expected {
        return rejection(&result, "NOT_FOUND", "方案");
    }
    let stored = &result["data"];
    expect_field(stored, "id", &json!(proposal))?;
    expect_field(stored, "booklet_id", &json!(book.id))?;
    expect_field(stored, "proposal_no", &submitted["receipt"]["proposal_no"])?;
    let saved = single(&submitted["receipt"], "items")?;
    let frozen = single(stored, "display_lines")?;
    expect_field(frozen, "display_item_id", &saved["item_id"])?;
    expect_field(frozen, "quantity", &saved["quantity"])?;
    expect_field(frozen, "line_amount", &saved["line_amount"])?;
    expect_field(stored, "total_amount", &submitted["receipt"]["total_amount"])
}

fn link_command(case: &Case, book: &Book<'_>) -> Result<()> {
    let link = book.publish()?;
    let (access, page) = book.unlock(&link, SELECTION_PASSWORD)?;
    if matches!(case.id.as_str(), "TC_1212" | "TC_1213" | "TC_1228" | "TC_1229" | "TC_2984") {
        book.submit_saved(&link)?;
    }
    if case.id == "TC_2984" {
        book.command("revoke-link", "it-selection-revoke-before-link-read")?;
    }
    let before = book.detail()?;
    let result = book.documented(case, &before, "", None)?;
    let after = book.detail()?;
    if case.id == "TC_2984" {
        rejection(&result, "INVALID_REQUEST", "可复制")?;
        return expect_unchanged(&before, &after);
    }
    let data = &result["data"];
    expect_field(data, "id", &json!(book.id))?;
    expect_field(data, "version", &after["version"])?;
    if version(data)? <= version(&before)? {
        return Err("selection link command did not advance booklet version".into());
    }
    let public_path = format!("{PUBLIC}/{link}");
    match case.id.as_str() {
        "TC_1207" | "TC_1208" | "TC_1225" | "TC_1226" => {
            expect_field(data, "public_path", &Value::Null)?;
            expect_field(data, "public_url", &Value::Null)?;
            let copied = book.link()?;
            if copied == link {
                return Err("selection link rotation did not issue a distinct token".into());
            }
            book.unlock(&copied, SELECTION_PASSWORD)?;
            let old = public_json(book.base.session, "GET", &public_path, Some(&access), None, 404)?;
            expect_field(&old, "code", &json!("NOT_FOUND"))
        },
        "TC_1210" | "TC_1227" => {
            expect_field(data, "status", &json!("CLOSED"))?;
            let result = public_json(
                book.base.session,
                "POST",
                &format!("{public_path}/submit"),
                Some(&access),
                Some(&json!({
                    "idempotency_key": "it-closed-selection-retry", "expected_session_version": session_version(&page)?,
                })),
                200,
            )?;
            ended(&result["data"])?;
            book.proposal_count(0)
        },
        "TC_1212" | "TC_1213" | "TC_1228" | "TC_1229" => {
            expect_field(data, "status", &json!("SUBMITTED"))?;
            expect_field(data, "link_revoked", &json!(true))?;
            expect_field(&after, "proposal_id", &before["proposal_id"])?;
            let page = public_json(book.base.session, "GET", &public_path, Some(&access), None, 200)?;
            ended(&page["data"])?;
            book.proposal_count(1)
        },
        "TC_1260" | "TC_1262" => {
            expect_field(data, "access_password_set", &json!(true))?;
            if data.as_object().is_some_and(|fields| {
                fields.keys().any(|key| key.contains("password") && key != "access_password_set")
            }) {
                return Err("updating the public link password exposed private password fields".into());
            }
            let locked = public_json(book.base.session, "GET", &public_path, Some(&access), None, 200)?;
            expect_field(&locked["data"], "kind", &json!("LOCKED"))?;
            expect_field(&locked["data"], "items", &json!([]))?;
            book.unlock(&link, SELECTION_PASSWORD)?;
            Ok(())
        },
        _ => Err(format!("unexpected selection link command {}", case.id).into()),
    }
}

impl Book<'_> {
    pub(super) fn submit_saved(&self, link: &str) -> Result<Value> {
        let (access, page) = self.unlock(link, SELECTION_PASSWORD)?;
        let item = text(single(&page, "items")?, "item_id")?;
        let flow = PublicFlow { book: self, link, access: &access, item_id: item };
        let saved = flow.save(session_version(&page)?, 2)?;
        let submitted = flow.submit(session_version(&saved)?)?;
        flow.assert_one_proposal(&submitted, &saved)?;
        Ok(submitted)
    }

    fn documented(&self, case: &Case, before: &Value, old_batch: &str, token: Option<&str>) -> Result<Value> {
        let expected = version(before)?;
        let version_text = expected.to_string();
        let item = before["items"][0]["item_id"].as_str().unwrap_or(ABSENT_FIXTURE_ID);
        let vars = [
            ("customer_id", self.base.customer_id.as_str()),
            ("selection_booklet_id", self.id.as_str()),
            ("sellable_sku_id", self.sku_id.as_str()),
            ("expected_version", version_text.as_str()),
            ("selection_prepare_batch_id", before["batch_id"].as_str().unwrap_or(ABSENT_FIXTURE_ID)),
            ("old_selection_prepare_batch_id", old_batch),
            ("idempotency_key", "it-selection-admin-command"),
            ("display_item_id", item),
            ("missing_display_item_id", ABSENT_FIXTURE_ID),
        ];
        let path = bind_template(&case.url, &vars)?;
        let payload = if case.payload.is_empty() {
            None
        } else {
            let mut payload: Value = serde_json::from_str(&bind_template(&case.payload, &vars)?)?;
            if payload.get("expected_version").is_some() {
                payload["expected_version"] = json!(expected);
            }
            Some(payload)
        };
        request(
            self.base.session,
            &case.method,
            &path,
            token.unwrap_or(&self.base.token),
            payload.as_ref(),
            case.expected_status,
        )
    }
}

fn expect_unchanged(before: &Value, after: &Value) -> Result<()> {
    for field in ["id", "version", "status", "batch_id", "items", "link_revoked", "proposal_id"] {
        expect_field(after, field, &before[field])?;
    }
    Ok(())
}

pub(super) fn image(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let uploaded = upload_cover(&base)?;
    let asset = uploaded.as_str();
    let sku = base.product_with_image(Some(asset))?;
    let book = Book::with_sku(base, text(&sku, "id")?)?;
    let admin = case.id == "TC_1178";
    let (access, link) = if admin {
        book.prepare()?;
        (String::new(), String::new())
    } else {
        let link = book.publish()?;
        let (access, public) = book.unlock(&link, SELECTION_PASSWORD)?;
        text(single(&public, "items")?, "cover_path")?;
        (access, link)
    };
    let detail = book.detail()?;
    let item = single(&detail, "items")?;
    expect_field(item, "cover_asset_id", &json!(asset))?;
    expect_field(item, "missing_image", &json!(false))?;
    let path = bind_template(
        &case.url,
        &[
            ("selection_booklet_id", &book.id),
            ("selection_link_token", &link),
            ("selection_access_token", &access),
            ("image_ref", asset),
            ("selection_image_asset_id", asset),
        ],
    )?;
    let bearer = format!("Bearer {}", book.base.token);
    let authorization = [("authorization", bearer.as_str())];
    let headers = if admin { authorization.as_slice() } else { &[] };
    let response = session.send("GET", &path, headers, None)?;
    response.expect_status("GET", &path, case.expected_status)?;
    let header = |key: &str| response.headers.get(key).and_then(|value| value.to_str().ok());
    if response.body != JPEG
        || header("content-type") != Some(JPEG_MIME)
        || header("cache-control") != Some("private, no-store")
    {
        return Err(format!(
            "selection image differs from snapshot bytes, MIME or cache policy (HTTP {})",
            response.status
        )
        .into());
    }
    if !admin && header("referrer-policy") != Some("no-referrer") {
        return Err("public selection image is missing no-referrer policy".into());
    }
    Ok(())
}

pub(super) fn package(case: &Case, session: &TestSession) -> Result<()> {
    let base = CommerceFixture::new(session)?;
    let cover = upload_cover(&base)?;
    let [first, second] = base.product_pair(Some(&cover))?;
    let first_id = text(&first, "id")?;
    let second_id = text(&second, "id")?;
    let tier = |name: &str| {
        json!({
            "name": name, "target_amount": "50.00", "tolerance": "10.00", "expected_count": 1, "sku_count": 2,
        })
    };
    let created = if case.id == "TC_2979" {
        documented_request(
            session,
            case,
            &base.token,
            &[
                ("idempotency_key", "it-selection-package"),
                ("customer_id", &base.customer_id),
                ("sellable_sku_id", first_id),
                ("second_sellable_sku_id", second_id),
            ],
        )?["data"]
            .clone()
    } else {
        base.request(
            "POST",
            BOOKS,
            Some(&json!({
                "idempotency_key":"it-selection-package-price", "customer_id":base.customer_id,
                "form":"PACKAGE", "access_password":SELECTION_PASSWORD,
                "pool_source_kind":"SELECTION", "sku_ids":[first_id,second_id],
                "tiers":[tier("测试套餐甲")],
            })),
        )?
    };
    expect_field(&created, "form", &json!("PACKAGE"))?;
    expect_field(&created, "status", &json!("PREPARING"))?;
    let book = Book { base, id: text(&created, "id")?.to_owned(), sku_id: first_id.to_owned() };
    let prepared = book.prepare()?;
    let items = array(&prepared, "items")?;
    let count = 1;
    if items.len() != count {
        return Err(format!("expected {count} prepared package items, got {items:?}").into());
    }
    for item in items {
        check_package(item, first_id, second_id, "20.00", "45.00")?;
    }
    for report in array(&prepared, "tier_reports")? {
        expect_field(report, "expected_count", &json!(1))?;
        expect_field(report, "actual_count", &json!(1))?;
    }
    if case.id == "TC_2979" {
        return Ok(());
    }
    let result = book.documented(case, &prepared, "", None)?;
    let adjusted = &result["data"];
    let stored = book.detail()?;
    expect_field(adjusted, "version", &stored["version"])?;
    let items = array(adjusted, "items")?;
    if items.len() != count {
        return Err("price adjustment changed the number of package items".into());
    }
    for (updated, before) in items.iter().zip(array(&prepared, "items")?) {
        expect_field(updated, "item_id", &before["item_id"])?;
        check_package(updated, first_id, second_id, "25.00", "50.00")?;
    }
    for current in array(&stored, "items")? {
        check_package(current, first_id, second_id, "25.00", "50.00")?;
    }
    let revisions = book.base.request("GET", &format!("/admin/sku-revisions?sku_id={first_id}"), None)?;
    expect_field(single(&revisions, "items")?, "sales_visible_price_gross", &json!("20.00"))
}

fn upload_cover(base: &CommerceFixture<'_>) -> Result<String> {
    let mut form = Multipart::default();
    form.file("file", "selection-cover.jpg", JPEG_MIME, JPEG);
    let path = "/admin/file-assets/upload";
    let uploaded = form.send(base.session, "POST", path, &base.token)?;
    uploaded.expect_status("POST", path, 200)?;
    Ok(text(&uploaded.json()?["data"], "id")?.to_owned())
}

fn check_package(item: &Value, first: &str, second: &str, first_price: &str, total: &str) -> Result<()> {
    expect_field(item, "kind", &json!("PACKAGE"))?;
    expect_field(item, "price", &json!(total))?;
    let members = array(item, "members")?;
    if members.len() != 2 {
        return Err(format!("expected two package members, got {members:?}").into());
    }
    for (id, price) in [(first, first_price), (second, "25.00")] {
        let member =
            members.iter().find(|member| member["sku_id"] == id).ok_or("package omitted selected SKU")?;
        expect_field(member, "price", &json!(price))?;
    }
    Ok(())
}

pub(super) fn historical(case: &Case, session: &TestSession) -> Result<()> {
    let book = Book::new(session)?;
    let link = book.publish()?;
    match case.id.as_str() {
        "TC_2990" => {
            use std::time::{Duration, SystemTime, UNIX_EPOCH};
            let original =
                book.detail()?["link_expires_at"].as_u64().ok_or("published link has no expiry")?;
            let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let expires = now + 7;
            session.seed_commerce_history("selection_link_expiry", &book.id, Some(expires))?;
            let (access, _) = book.unlock(&link, SELECTION_PASSWORD)?;
            session.seed_commerce_history("selection_link_expiry", &book.id, Some(original))?;
            let before = send_documented(session, case, &[("selection_link_token", &link)], Some(&access))?;
            expect_field(&before["data"], "kind", &json!("SELECTING"))?;
            let until = (UNIX_EPOCH + Duration::from_secs(expires + 1)).duration_since(SystemTime::now());
            if let Ok(wait) = until {
                std::thread::sleep(wait);
            }
            let after = send_documented(session, case, &[("selection_link_token", &link)], Some(&access))?;
            expect_field(&after["data"], "kind", &json!("LOCKED"))?;
            expect_field(&after["data"], "items", &json!([]))?;
            expect_field(&after["data"], "choices", &json!([]))?;
            book.unlock(&link, SELECTION_PASSWORD)?;
            Ok(())
        },
        "TC_2991" => {
            session.seed_commerce_history("selection_expired", &book.id, None)?;
            let response = send_documented(session, case, &[("expired_selection_link_token", &link)], None)?;
            ended(&response["data"])
        },
        "TC_2993" | "TC_3033" => {
            session.seed_commerce_history("selection_legacy", &book.id, None)?;
            let read = book.detail()?;
            expect_field(&read, "status", &json!("PUBLISHED"))?;
            expect_field(&read, "access_password_set", &json!(false))?;
            let response =
                send_documented(session, case, &[("legacy_unprotected_selection_token", &link)], None)?;
            rejection(&response, "PERMISSION_DENIED", "联系业务员")
        },
        _ => Err(format!("unexpected historical selection case {}", case.id).into()),
    }
}
