# ERP Backend

Build ERP HTTP, worker and CLI entrypoints from domain crates, named processes, and read models. Keep business rules and persistence with their owning domain.

## What’s Included

- **Web API (`bin/http`)**: JWT authentication for ERP operators, Casbin RBAC backed by MongoDB, account management, and authenticated image upload to S3-compatible object storage.
- **Ops CLI (`bin/cli`)**: Initialize the super admin or reset an existing admin password. Commands run in an independent CLI runtime.
- **Persistence (`crates/foundation/persistence-core`)**: Generic repositories, executors, transaction support, and Mongo helpers. Domain crates own concrete repositories, collection accessors, and index definitions.
- **Business domains (`crates/domains/erp-*`)** own entities, DTOs, rules, repositories and services. Core domains can use the identity, audit, support and notification domains. Core domains coordinate writes through orchestration crates and compose queries in read models.
- **Shared crates (`crates/`)**: coordination-free UUID generation (`id-generator`), S3-compatible object storage (`storage`), and proc macros for entities and permissions.

## Project Layout

- `bin/http/` – Web API entrypoint, top-level router, shared HTTP infrastructure in `core/`, and business-specific HTTP packages.
- `bin/worker/` – Background task execution, job registration, probes and XXL-JOB protocol.
- `application/` – Shared state, process initialization and wiring for authorization, suppliers, imports, approvals and reverse flows.
- `bin/cli/` – Operator CLI for `init-admin` and `reset-password`.
- `crates/foundation/` – Shared values (`erp-core`), permission values and catalog (`erp-permissions`), application contracts (`application-core`) and persistence mechanisms (`persistence-core`).
- `bin/http/README.md` – Required ownership, process startup and shutdown contracts.
- `crates/read-models/` – Cross-domain queries and projections for business documents, the customer center, the workbench, catalog, returns, supplier operations, reporting and the sales timeline.
- Other `crates/domains/erp-*` – Business domains with independent normal/build/dev dependency boundaries.
- Legacy `database/tests` and `services/tests` – Historical archives only; preserve bytes and exclude them from Cargo targets.
- `config/` – Config loader with CLI args and optional Nacos hot-reload.
- `crates/platform/` – Shared technical libraries (`bpm`, `aliyun-ocr`, `id-generator`, `storage`, `entity-*`).
- `crates/adapters/` – Concrete external protocol and contract recognition adapters.
- `crates/testing/` – Shared test support, restricted to permitted dev-dependencies.
- `tests/integration/` – Rust API integration cases, CSV catalog rules, fixture supervisor, and `libtest-mimic` / `cargo-nextest` harness targeting `erp-server`'s `erp-test-host`.
- `crates/orchestration/` – Business-specific cross-domain coordination; retired `erp-processes` must not be restored.
- `config.toml.example` – Minimal local configuration template.

## API Surface (current)

- **Public**
  - `GET /health`
  - `POST /login` – Back-office login, returns JWT.
- **Admin (JWT + RBAC)**
  - `/admin/admins` – List, create; `/admin/admins/{id}` – update/delete; `/admin/admins/{id}/role` – update role.
  - `/admin/roles` – List/create; `/admin/roles/{id}` – update/delete.
  - `/admin/audit-logs` – Paginated management audit records.
- **Authenticated account**
  - `GET /account/profile` – Current ERP operator profile.
- **Authenticated back-office upload**
  - `POST /upload` – Keeps the existing Multipart and `{ url }` response contract, requires a valid back-office JWT, uploads the validated object to S3, and returns its public URL. JPEG/PNG/WebP/GIF files are limited to 5 MiB and checked by extension, declared MIME, and file header. Admission is limited to 10 uploads/subject/minute, 100 uploads/minute globally, and 4 concurrent requests per process.
- **Response shape**: All handlers return `ApiResponse { status, errorMessage, data, success }`.

## Configuration

1. Copy the sample and fill required fields:
   ```bash
   cp config.toml.example config.toml
   ```
   The sample JWT secret is deliberately invalid. Replace it with at least 32 random bytes before
   starting the API; the process fails fast on short or published placeholder values.
2. Key fields:
   - `[app]` `port`, `secret` (JWT key)
   - `[database]` `uri`, `db_name`
   - Required `[s3]` `bucket`, `region`, `endpoint`, `access_key_id`, `secret_access_key`, `session_token`, `key_prefix`, `force_path_style`, `public_base_url`. `public_base_url` is the public bucket or CDN root; the API appends `key_prefix` and the generated object key.
3. TKE uses Nacos; local development may retain the file above. Inject non-empty `NACOS_CLIENT_USERNAME` and `NACOS_CLIENT_PASSWORD` through a controlled environment. For local Nacos debugging, forward ports 8848 and 9848 first. Database and S3 changes require a restart:
   ```bash
   cargo run -p erp-server -- \
     --enable-nacos \
     --nacos-addr "127.0.0.1:8848" \
     --nacos-namespace "ccf7ec38-1d60-407e-bf2c-7c4654c481d0" \
     --nacos-group "DEFAULT_GROUP" \
     --nacos-data-id "erp"
   ```

## Run Locally

1. Prerequisites: Rust toolchain (edition 2021, rustfmt/clippy), MongoDB instance.
2. Start the API:
   ```bash
   RUST_LOG=info cargo run -p erp-server -- --config-path ./config.toml
   # LOG_FORMAT=json to emit JSON tracing
   ```
   OTLP trace export is opt-in. Set a non-empty `OTEL_EXPORTER_OTLP_ENDPOINT` and
   `OTEL_SDK_DISABLED=false` to send the existing `tracing` spans to an OpenTelemetry Collector.
   The required environment variables, sampling rules, and method instrumentation contract are in
   [`docs/opentelemetry.md`](docs/opentelemetry.md).
3. 首次启动也可在 `config.toml` 的 `[bootstrap]` 里填写 `initial_admin_password`。库中还没有 `admin` 时，Web API 会用它创建超级管理员；已有账号则忽略，不改密码。之后仍可用 CLI 初始化或轮换超级管理员（密码来自 `--password`、`ERP_ADMIN_PASSWORD` 或交互输入）：
   ```bash
   cargo run -p cli -- init-admin --account admin --name "System Admin"
   cargo run -p cli -- reset-password --account admin
   ```

## Development Checklist

- Build with `cargo build --locked`. Use `cargo build --locked --profile debugging` for source-level debugging.
- Build release artifacts with `cargo build --locked --release`. The release profile uses LLVM optimization level 1 by default and retains level 3 for the listed authentication, BSON, Serde, and Tokio packages.
- Format and lint: `cargo fmt --all` and `cargo clippy --workspace --all-targets --all-features`.
- Library tests use `env -u ERP_TEST_MONGO_URI cargo test --workspace --lib --locked`. The [Rust API integration pilot](tests/integration/README.md) manages its own local MongoDB fixture. Historical integration targets and ignored acceptance routines remain outside the validation entry points.
- Boundaries: run `./scripts/check-bpm-boundaries.sh`, `./scripts/check-domain-boundaries.sh` and `./scripts/check-permissions-drift.sh`. Legacy crate sources, manifests, and dependency edges must remain absent.
- Containers: follow the [local Compose instructions](DEPLOY.md#本地-compose) to build and run the Web API locally.
  Deploy test and production through [Jenkins and Helm](../deploy/jenkins/README.md).

## Implementation Contract

- Extend the owning domain under `crates/domains/erp-<domain>/src/`; use only modules required by real use cases. Place mixed writes in a named Process, mixed reads in a ReadModel, and protocol adapters in the existing HTTP handler tree.
- Reuse service-layer DTOs in handlers instead of duplicating request structs; prefer thin wrappers only when HTTP validation differs.
- Use domain-owned repositories through their collection accessors and `persistence_core::Executor` for all persistence, and keep business rules inside entities/value objects.
- Add external-provider abstractions only when a real integration has at least one caller.

## Notes

- Tracing writes to stdout/stderr by default so the container runtime can rotate it. Set
  `LOG_TO_FILE=true` only when file retention and rotation are managed externally.
- Back-office JWTs include the account persistence version. Deploying this contract invalidates
  older back-office tokens, so operators must sign in again.
- MongoDB transactions require a replica set or transaction-capable sharded cluster. Startup probes
  the deployment and rejects standalone MongoDB before reporting the API ready.
- Login and upload rate limits are process-local safeguards, not cluster-wide quotas. Login keys use Axum's TCP peer address; deployments behind a reverse proxy must preserve the real peer through a trusted network topology instead of blindly trusting forwarded headers. S3 credentials must be scoped to the configured bucket and prefix. Object retention, lifecycle cleanup, public access, and CDN cache policy are deployment responsibilities.
