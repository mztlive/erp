# 后端容器运行与发布

## 本地 Compose

在 `backend/` 下执行。Compose 使用 `../deploy/jenkins/Dockerfile.web-api` 构建 `web-api`，容器端口为 `10001`。

```bash
cp config.toml.example config.toml
```

示例中的 JWT secret 会被启动校验故意拒绝；必须改为至少 32 个随机字节。真实
`config.toml` 不得提交到仓库。

`config.toml` 中的 MongoDB 地址必须能从容器访问，且必须指向副本集或支持事务的分片集群。
连接宿主机 MongoDB 时使用容器可路由的地址。Docker Desktop 可使用 `host.docker.internal`。
首次启用唯一索引前按[索引执行要求](docs/mongodb-indexes.md)查重。索引冲突会阻止 Web API 启动。

日志默认输出到容器 stdout/stderr 并由 Docker 限额轮转。直接执行 `docker compose` 时，可通过
`ERP_LOCAL_UID` 和 `ERP_LOCAL_GID` 显式指定运行用户。

检查配置，启动容器，再验证运行状态和健康端点。

```bash
docker compose config --quiet
docker compose up -d --build
docker compose ps
curl --fail --silent --show-error http://127.0.0.1:10001/health
```

## 日志定位与过滤合同

`web-api` 与 `erp-worker` 使用当前 crate 的 tracing target 和真实源码 `file`、
`line`。这些字段用于定位当前实现，不作为跨版本固定值；不得伪造旧 crate 名、旧路径
或旧行号。业务事件的级别、消息及结构化字段保持各事件合同，HTTP 访问日志继续使用
显式 `target=http`，保留 `trace_id`、`status`、`latency_ms` 等关联字段。

默认 `RUST_LOG=info` 继续适用于拆分后的全部 crate。需要定向排查时，按当前责任库配置，
例如供应商目录、订单和通用调度：

```text
RUST_LOG=info,erp_supplier_catalog=debug,erp_supplier_orders=debug,background_runtime=debug
```

其他业务前缀包括 `erp_data_import`、`erp_fulfillment_execution`、`erp_order_to_cash`、
`erp_support` 和 `erp_audit`。过滤表达式中的 crate 名使用下划线。外部采集、检索或告警
若匹配旧 `erp_processes` target 或源码路径，发布前必须改为当前责任库或既有业务字段；
通用 `info` 规则无需修改。凭据保护过滤保持生效，`RUST_LOG` 不得重新开启 `nacos_sdk`
日志。

## Kubernetes

生产和测试环境统一通过 `Jenkinsfile.k8s` 和 `deploy/helm/erp` Chart 发布。
按 [Kubernetes 部署合同](../deploy/README.md)准备环境，按 [Jenkins 发布执行规范](../deploy/jenkins/README.md)发布和回滚。两个环境均使用独立配置的
外部 MongoDB 副本集，应用发布不安装数据库。后端配置参考
[配置模板](../deploy/examples/web-api-config.example.toml)，真实配置仅存放于已忽略的
`deploy/secrets/` 或受控配置系统。应用 `app.port` 保持 `10001`，与 Service 和探针一致。
