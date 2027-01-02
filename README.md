# ProofMesh-Bench-Config

ProofMesh 的**独立入门参考模板仓**（standalone starter / reference template），展示配置驱动的离线研究台组件：用 `bench.json` 声明工作种类、交付种类与验证能力，按清单校验合成请求并匹配 capability；新增研究台、工作种类、交付种类或能力只改配置，不改 Rust 代码。

本仓为独立的参考与离线预检模板（不被核心 `ProofMesh` 仓作为 Cargo/运行时依赖消费），不执行任务、不调用 Lean 或验证器、不联网、不读写 ProofMesh 数据库，也不签发通过结论。

## 与 workbench-v1 契约的关系

- 清单字段与请求字段沿用 `workbench-v1` 契约（并对齐全仓规范标识符 `is_valid_protocol_identifier` 与 `verifier-lanes-v1.json` 能力集合）。
- 扩展一个可选字段 `delivery_kinds.<kind>.capabilities`：在必填的 `auto_verify_capability` 之外，为一个交付种类声明更多可匹配的能力。两者合并为该交付种类的允许集合。
- `auto_accept_on_verify_pass` 只允许省略或 `false`；`true` 拒绝。
- 固定契约样例（LAMPAS / Lean 4）在测试中以只读夹具复用，位于 `tests/fixtures/`，并通过 `scripts/check_fixture_parity.py` 与 `ProofMesh/tests/cross_repo/workbenches-v1.json`（及 `verifier-lanes-v1.json`）保持摘要与能力一致性校验。

## 清单格式（`bench.json`）

```json
{
  "schema_version": 1,
  "bench_id": "config-demo",
  "display_name": "配置研究台示例",
  "version": "0.1.0",
  "work_kinds": {
    "config_probe": { "label": "config_probe" },
    "config_audit": { "label": "配置审计" }
  },
  "delivery_kinds": {
    "probe_report": {
      "auto_verify_capability": "config-demo:probe-check",
      "auto_accept_on_verify_pass": false
    },
    "audit_note": {
      "auto_verify_capability": "config-demo:audit-check",
      "capabilities": ["config-demo:audit-recheck"],
      "auto_accept_on_verify_pass": false
    }
  }
}
```

标识符规则（与全仓规范 `is_valid_protocol_identifier` 一致）：1–128 个 ASCII 字节，首字节为 ASCII 字母或数字（`[A-Za-z0-9]`），其余字节为 `[A-Za-z0-9_.:-]`，且不得包含 `..`（显式拒绝空串、`.`、`..`、路径分隔符 `/` `\`、前导标点、空白、控制字符及非 ASCII 字符）。

| 字段 | 规则 |
| --- | --- |
| `schema_version` | 必须为整数 `1`；`0` 或其他值拒绝 |
| `bench_id` | 标识符 |
| `display_name` | 1–128 个字符，不能为空白，不能含控制字符 |
| `version` | 标识符，且不能是纯零/点号版本（`0`、`0.0`、`0.0.0`、`0.`、`.0`、`0..0`、`...` 均拒绝；空串、`.`、`..` 按非法标识符拒绝） |
| `work_kinds` | 对象，1–64 项；键为标识符；值只允许 `label`（1–128 个非控制字符） |
| `delivery_kinds` | 对象，1–64 项；键为标识符；值字段见下 |
| `delivery_kinds.<kind>.auto_verify_capability` | 必填，标识符；主能力 |
| `delivery_kinds.<kind>.capabilities` | 可选，标识符数组；最多 64 项；不得重复，也不得重复主能力 |
| `delivery_kinds.<kind>.auto_accept_on_verify_pass` | 可选布尔；只允许省略或 `false`，`true` 拒绝 |

未知字段在顶层、`work_kinds` 条目和 `delivery_kinds` 条目中一律拒绝。

某个交付种类允许的能力集合 = `auto_verify_capability` ∪ `capabilities`。

## 请求格式

| 字段 | 规则 |
| --- | --- |
| `schema_version` | 必须为 `1` |
| `request_id`、`project_id`、`bench_id`、`manifest_version`、`work_id`、`delivery_id`、`capability`、`environment_id` | 标识符 |
| `work_version` | 正整数，范围为 `1` 至 `18446744073709551615`（Rust `u64`） |
| `content_sha256` | 64 位小写十六进制 |

请求未知字段拒绝。校验通过还需同时满足：

1. `request.bench_id == manifest.bench_id`；
2. `request.manifest_version == manifest.version`；
3. `request.capability` 至少被一个交付种类的允许集合接受；命中的交付种类按名称排序输出为 `matched_delivery_kinds`。

`content_sha256` 只做格式校验，组件不对正文摘要做复算（契约样例中的演示值取 `sha256(bench_id)`）。

## 离线语义

成功输出是一个 JSON 对象，包含：

- `request`：原请求回显（字段值不变）；
- `mode: "offline"`、`execution: "not_run"`、`verdict: null`；
- `bench_id`、`manifest_version`；
- `matched_delivery_kinds`；
- `allowed_work_kinds`、`allowed_delivery_kinds`、`allowed_capabilities`：当前清单声明的允许集合（排序后）。

组件只读，不执行任务、不写文件（`describe`/`preview` 仅向 stdout 打印）、不访问网络。`allowed_*` 只表示清单声明，不构成授权；正式接入时鉴权、环境、执行租约仍由服务端检查。

## CLI

```sh
# 默认模式：stdin 为 {"manifest": ..., "request": ...}，整段不超过 16384 字节
./pm-bench-config < envelope.json

# 指定清单：stdin 为单个 request（不超过 16384 字节），清单文件不超过 64 KiB
./pm-bench-config preview --manifest examples/bench.json < examples/request.json

# 只校验清单并列出它声明的允许集合
./pm-bench-config describe --manifest examples/bench.json

# 用法
./pm-bench-config help
```

退出码与错误输出：

- 默认模式失败：stderr 输出 `invalid input: <原因>`，退出码 1。
- `preview` / `describe` 失败：stdout 输出 `{"error":"<原因>","schema_version":1}`，退出码 1。
- 成功：stdout 输出一个 JSON 对象，退出码 0。

示例（`examples/bench.json` 与 `examples/request.json`）：

```json
{
  "allowed_capabilities": [
    "config-demo:audit-check",
    "config-demo:audit-recheck",
    "config-demo:probe-check"
  ],
  "allowed_delivery_kinds": ["audit_note", "probe_report"],
  "allowed_work_kinds": ["config_audit", "config_probe"],
  "bench_id": "config-demo",
  "execution": "not_run",
  "manifest_version": "0.1.0",
  "matched_delivery_kinds": ["probe_report"],
  "mode": "offline",
  "request": {
    "bench_id": "config-demo",
    "capability": "config-demo:probe-check",
    "content_sha256": "7fe150948ba31a1512f6f35f583a8ae0d80630389dee4d2f416edb4fb8dc86dd",
    "delivery_id": "delivery-config-probe",
    "environment_id": "fixture-v1",
    "manifest_version": "0.1.0",
    "project_id": "demo",
    "request_id": "demo-config-probe",
    "schema_version": 1,
    "work_id": "work-config-probe",
    "work_version": 1
  },
  "verdict": null
}
```

## 配置新的研究台或种类

1. 新工作种类：在 `work_kinds` 下加一项（键为种类名，`label` 为显示文本）。
2. 新交付种类：在 `delivery_kinds` 下加一项，给出主能力 `auto_verify_capability`，需要时在 `capabilities` 中追加额外能力。
3. 新研究台：设置新的 `bench_id`、`display_name`、非零 `version`，并替换两张表。
4. 请求里的 `manifest_version` 必须等于清单 `version`，`bench_id` 必须等于清单 `bench_id`，`capability` 必须落在允许集合内。

以上都不需要修改 Rust 代码。示例文件：

- `examples/bench.json`、`examples/request.json`：主示例（清单版本 `0.1.0`）；
- `examples/request-audit-recheck.json`：使用 `capabilities` 中声明的额外能力 `config-demo:audit-recheck`，命中 `audit_note`；
- `examples/bench-alt.json`、`examples/request-alt.json`：另一份独立清单（`bench_id`、`version`、工作种类、交付种类、能力均不同），用于验证不同配置产出不同允许集合。

## 测试与演示

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 scripts/check_fixture_parity.py --self-test
python3 -m unittest discover -s scripts -p 'test_*.py' -v
```

- `tests/manifest.rs`（11 条）：清单校验、规范标识符与路径穿越拒绝、纯零版本、未知字段、能力表限制、声明式扩展、`verifier-lanes-v1.json` 规范能力集合、不同清单的允许集合；
- `tests/preview.rs`（9 条）：请求校验、路径穿越与非法协议标识符拒绝、capability 匹配（主能力/额外能力/固定契约样例）、版本与清单不匹配、信封模式、16 KiB 边界、只读状态；
- `tests/cli.rs`（7 条）：默认 stdin 信封模式、`preview`、`describe`、JSON 错误、超限输入、帮助；
- `scripts/check_fixture_parity.py`：离线与跨仓夹具一致性校验（支持 `--workbenches-v1 <ProofMesh/tests/cross_repo/workbenches-v1.json>` 与 `--verifier-lanes <ProofMesh/contracts/verifier-lanes-v1.json>`）。

CI 配置见 `.github/workflows/ci.yml`，运行 Rust 三条命令及本地/跨仓夹具一致性检查。

端到端演示步骤（克隆固定版本参考仓、运行 workbench-v1 的 `check.sh`、逐组件预览、接入配置清单与回滚）见 [docs/DEMO_ROADMAP.md](docs/DEMO_ROADMAP.md)。

## 回滚

本仓没有持久状态、后台进程或 PM 侧改动。删除 Cargo 构建产物或本轮临时目录即可回滚；不涉及数据库、迁移或外部提交。

## 许可证

MIT，见 [LICENSE](LICENSE)。
