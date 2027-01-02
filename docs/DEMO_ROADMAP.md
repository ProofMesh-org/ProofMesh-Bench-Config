# Demo Roadmap：配置研究台端到端离线演示

面向本机操作者的可复制粘贴脚本与验收说明。目标：从固定版本的参考仓出发，在本机跑通 workbench-v1 跨仓离线契约检查、Verifier 与 Adapter 的离线预览，再用本仓的配置研究台组件完成「读 `bench.json` → 校验 request → capability 匹配」，并演示不改 Rust 代码接入第三台合成研究台。

全流程只读：不执行真实验证、不写 PM、不产生通过结论。所有克隆与运行产物放在一个新建的临时目录里，不修改既有工作区目录。

> 约定：以下命令在 Git Bash / MSYS bash 中执行，建议在**同一个会话**里连续执行（多处依赖 `export` 的变量）。Windows 下 `/tmp` 映射到当前用户的临时目录。

## 0. 结论先行

跑完本 roadmap 可以确认：

- 四个组件仓在 `contracts/workbench-v1/revisions.txt` 的固定 revisions 上通过上游 `check.sh`；
- Verifier 对 LAMPAS / Lean 4 合成请求只回显并返回 `execution=not_run`、`verdict=null`，拒绝 `work_version=0`；
- Adapter 对合成事件返回 `needs_recheck` / `ignore`，且 `submitted=false`；
- 本仓组件由 `bench.json` 驱动允许集合，不改 Rust 代码即可接入新的工作种类、交付种类与额外 capability；坏清单、未知字段、版本 0、未声明 capability 均被拒绝。

不能据此声称：任何数学结果被证明、任何交付被接受、任何任务被真实执行、任何 PM 状态被写入。

## 1. 环境准备

需要：Git Bash（或 MSYS bash）、`git`、Rust 1.88+（`cargo`、`rustc`、`rustfmt`、`clippy`）、`gh`（仅在本机没有可用 `jq` 时用于下载 jq）、Python 3（仅用于把清单与请求拼成默认信封）。

实测环境（2026-12-20）：Windows；`cargo 1.98.1` / `rustc 1.98.1`；Python 3.14.7；`jq 1.7.1`（由 `gh release download` 下载到临时目录）。

```bash
# 建议在同一个 Git Bash 会话中执行本 roadmap 的全部命令。
DEMO_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/pm-bench-config-demo.XXXXXX")"
export DEMO_ROOT
CONFIG_REPO="${CONFIG_REPO:-G:/ProofMesh项目工作区/ProofMesh-Bench-Config}"
export CONFIG_REPO
if [ -d "G:/ProofMesh项目工作区/ProofMesh/rust/target" ]; then
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-G:/ProofMesh项目工作区/ProofMesh/rust/target}"
fi
export TARGET_ROOT="${CARGO_TARGET_DIR:-$CONFIG_REPO/target}"
echo "DEMO_ROOT=$DEMO_ROOT"
echo "TARGET_ROOT=$TARGET_ROOT"

# jq：本机 MSYS 的 jq 可能是不可用的存根（报 "winuxcmd: command not found: jq"）。
# 若 `jq --version` 失败，用 gh 把官方 jq 1.7.1 下载到临时目录，不改系统。
if ! jq --version >/dev/null 2>&1; then
  mkdir -p "$DEMO_ROOT/bin"
  gh release download jq-1.7.1 -R jqlang/jq -p jq-windows-amd64.exe -D "$DEMO_ROOT/bin" --clobber
  mv "$DEMO_ROOT/bin/jq-windows-amd64.exe" "$DEMO_ROOT/bin/jq.exe"
fi
export PATH="$DEMO_ROOT/bin:$PATH"
jq --version
# 预期：jq-1.7.1（或本机已有的可用 jq 版本）

# 本机若 `bash` 是 winuxcmd 包装器，子 bash 会把不可用的 jq 存根排在 PATH 前面。
# 跑 check.sh 时用 Git 自带的 bash（不存在则回退到当前 bash）。
GIT_BASH="/c/Program Files/Git/bin/bash.exe"
[ -x "$GIT_BASH" ] || GIT_BASH="$(command -v bash)"
```

## 2. 克隆固定版本参考仓与契约

`contracts/workbench-v1` 位于 ProofMesh 仓的 `docs/v4-workbench-contracts` 分支（固定提交 `0cfb48a51b2530fabc98b724879ae20004875bc5`，没有合入 `dev`）。四个组件仓按契约里的 `revisions.txt` 检出固定提交：

| 仓库 | 固定 revision |
| --- | --- |
| ProofMesh-Bench-LAMPAS | `86e38ff78014d2fa58d3cff36f1db1d92acf30df` |
| ProofMesh-Bench-Lean4 | `03231ed828957f711d64b8578b6a936b7ca99ab5` |
| ProofMesh-Verifier | `f59409f8bd82206c6d87f68f3a586021813019f2` |
| ProofMesh-Adapter-Goldbach | `95fed78b1b30a818b839d1c949a743c54c0a45bf` |

```bash
cd "$DEMO_ROOT"

# 契约分支（浅克隆，只取该分支）
git clone --quiet --depth 1 --branch docs/v4-workbench-contracts --single-branch \
  https://github.com/ProofMesh-org/ProofMesh.git ProofMesh

# 四个组件仓：完整克隆后检出固定 revision（detached HEAD）
while read -r revision name; do
  git clone --quiet "https://github.com/ProofMesh-org/$name.git" "$DEMO_ROOT/$name"
  git -C "$DEMO_ROOT/$name" checkout --quiet --detach "$revision"
done < "$DEMO_ROOT/ProofMesh/contracts/workbench-v1/revisions.txt"

cat "$DEMO_ROOT/ProofMesh/contracts/workbench-v1/revisions.txt"
```

预期 `cat` 输出与上表一致：

```text
86e38ff78014d2fa58d3cff36f1db1d92acf30df ProofMesh-Bench-LAMPAS
03231ed828957f711d64b8578b6a936b7ca99ab5 ProofMesh-Bench-Lean4
f59409f8bd82206c6d87f68f3a586021813019f2 ProofMesh-Verifier
95fed78b1b30a818b839d1c949a743c54c0a45bf ProofMesh-Adapter-Goldbach
```

## 3. 核对 revisions

```bash
git -C "$DEMO_ROOT/ProofMesh" rev-parse HEAD
# 预期：0cfb48a51b2530fabc98b724879ae20004875bc5

for pair in \
  "ProofMesh-Bench-LAMPAS 86e38ff78014d2fa58d3cff36f1db1d92acf30df" \
  "ProofMesh-Bench-Lean4 03231ed828957f711d64b8578b6a936b7ca99ab5" \
  "ProofMesh-Verifier f59409f8bd82206c6d87f68f3a586021813019f2" \
  "ProofMesh-Adapter-Goldbach 95fed78b1b30a818b839d1c949a743c54c0a45bf"; do
  set -- $pair
  actual=$(git -C "$DEMO_ROOT/$1" rev-parse HEAD)
  [ "$actual" = "$2" ] && echo "$1 OK" || echo "$1 MISMATCH $actual"
done
```

预期 stdout：

```text
0cfb48a51b2530fabc98b724879ae20004875bc5
ProofMesh-Bench-LAMPAS OK
ProofMesh-Bench-Lean4 OK
ProofMesh-Verifier OK
ProofMesh-Adapter-Goldbach OK
```

## 4. 跑上游 `check.sh`

```bash
"$GIT_BASH" "$DEMO_ROOT/ProofMesh/contracts/workbench-v1/check.sh" "$DEMO_ROOT"
echo "check_exit=$?"
```

预期 stdout（首次 `cargo run` 可能先编译锁定依赖，`CARGO_TARGET_DIR` 指向共享 target 时通常很快）：

```text
parity-725 request OK
lean4-proof request OK
Adapter preview OK
check_exit=0
```

`check.sh` 检查的内容：

- 四个组件仓 HEAD 与 `revisions.txt` 一致；
- 两台研究台的 `bench.json` 与 `examples/request.json`：`project_id=demo`、`schema_version=1`、`bench_id` / `manifest_version` 对齐、`capability` 命中 `delivery_kinds[].auto_verify_capability` 且 `auto_accept_on_verify_pass=false`；
- 请求与 Verifier 的 `examples/<bench_id>.json` 逐字节相同，`content_sha256 == sha256(bench_id)`；
- Verifier 离线预览回显请求并返回 `mode=offline`、`execution=not_run`、`verdict=null`，并拒绝 `work_version=0`；
- Adapter 对合成事件输出 `needs_recheck`，`root=false` 时输出 `ignore`，两者 `submitted=false`。

## 5. 逐组件离线输出

### 5.1 Verifier：预览 LAMPAS 请求

```bash
cargo run --quiet --locked --manifest-path "$DEMO_ROOT/ProofMesh-Verifier/Cargo.toml" \
  < "$DEMO_ROOT/ProofMesh-Bench-LAMPAS/examples/request.json"
```

预期 stdout：

```json
{"execution":"not_run","mode":"offline","request":{"bench_id":"parity-725","capability":"lab725:holdout-check","content_sha256":"3b331a2ce74ad62db808c55e343483f2f41e2643c4d047b55993a9213efab5eb","delivery_id":"delivery-parity-725","environment_id":"fixture-v1","manifest_version":"0.1.0","project_id":"demo","request_id":"demo-parity-725","schema_version":1,"work_id":"work-parity-725","work_version":1},"verdict":null}
```

### 5.2 Verifier：预览 Lean 4 请求

```bash
cargo run --quiet --locked --manifest-path "$DEMO_ROOT/ProofMesh-Verifier/Cargo.toml" \
  < "$DEMO_ROOT/ProofMesh-Bench-Lean4/examples/request.json"
```

预期 stdout：

```json
{"execution":"not_run","mode":"offline","request":{"bench_id":"lean4-proof","capability":"lean4:l1","content_sha256":"5d662fe352e21e04c5597d608de7350a8ebfa1df9f52a397cc70d04c8daa10d6","delivery_id":"delivery-lean4-proof","environment_id":"fixture-v1","manifest_version":"0.1.0","project_id":"demo","request_id":"demo-lean4-proof","schema_version":1,"work_id":"work-lean4-proof","work_version":1},"verdict":null}
```

### 5.3 Verifier：拒绝 `work_version=0`

```bash
jq '.work_version = 0' "$DEMO_ROOT/ProofMesh-Bench-LAMPAS/examples/request.json" \
  | cargo run --quiet --locked --manifest-path "$DEMO_ROOT/ProofMesh-Verifier/Cargo.toml" >/dev/null 2>&1
echo "work_version=0 exit=$?"
```

预期 stdout：`work_version=0 exit=1`。

### 5.4 Adapter：根事件 → `needs_recheck`

```bash
cargo run --quiet --locked --manifest-path "$DEMO_ROOT/ProofMesh-Adapter-Goldbach/Cargo.toml" \
  < "$DEMO_ROOT/ProofMesh-Adapter-Goldbach/examples/event.json"
```

预期 stdout：

```json
{"action":"needs_recheck","event_id":"fixture-event","mode":"offline","submitted":false}
```

### 5.5 Adapter：非根事件 → `ignore`

```bash
jq '.root = false' "$DEMO_ROOT/ProofMesh-Adapter-Goldbach/examples/event.json" \
  | cargo run --quiet --locked --manifest-path "$DEMO_ROOT/ProofMesh-Adapter-Goldbach/Cargo.toml"
```

预期 stdout：

```json
{"action":"ignore","event_id":"fixture-event","mode":"offline","submitted":false}
```

### 5.6 本仓 CLI：构建与 `describe`

```bash
cargo build --locked --manifest-path "$CONFIG_REPO/Cargo.toml"
CONFIG_BIN="$TARGET_ROOT/debug/pm-bench-config.exe"
[ -x "$CONFIG_BIN" ] || CONFIG_BIN="$TARGET_ROOT/debug/pm-bench-config"
export CONFIG_BIN

# 切到本仓目录，后面的示例使用相对路径。
# 本机 jq 在 Windows 上可能打不开含中文的绝对路径（报 Could not open ... Unknown error）。
cd "$CONFIG_REPO"

"$CONFIG_BIN" help | head -n 3
```

预期 stdout：

```text
pm-bench-config — offline, configuration-driven research bench preview

USAGE:
```

校验示例清单并列出允许集合：

```bash
"$CONFIG_BIN" describe --manifest examples/bench.json
```

预期 stdout：

```json
{"auto_accept":false,"bench_id":"config-demo","capabilities":["config-demo:audit-check","config-demo:audit-recheck","config-demo:probe-check"],"delivery_kinds":[{"auto_accept_on_verify_pass":false,"auto_verify_capability":"config-demo:audit-check","capabilities":["config-demo:audit-check","config-demo:audit-recheck"],"kind":"audit_note"},{"auto_accept_on_verify_pass":false,"auto_verify_capability":"config-demo:probe-check","capabilities":["config-demo:probe-check"],"kind":"probe_report"}],"display_name":"配置研究台示例","mode":"offline","version":"0.1.0","work_kinds":["config_audit","config_probe"]}
```

### 5.7 本仓 CLI：校验主示例请求

```bash
"$CONFIG_BIN" preview --manifest examples/bench.json \
  < examples/request.json
```

预期 stdout：

```json
{"allowed_capabilities":["config-demo:audit-check","config-demo:audit-recheck","config-demo:probe-check"],"allowed_delivery_kinds":["audit_note","probe_report"],"allowed_work_kinds":["config_audit","config_probe"],"bench_id":"config-demo","execution":"not_run","manifest_version":"0.1.0","matched_delivery_kinds":["probe_report"],"mode":"offline","request":{"bench_id":"config-demo","capability":"config-demo:probe-check","content_sha256":"7fe150948ba31a1512f6f35f583a8ae0d80630389dee4d2f416edb4fb8dc86dd","delivery_id":"delivery-config-probe","environment_id":"fixture-v1","manifest_version":"0.1.0","project_id":"demo","request_id":"demo-config-probe","schema_version":1,"work_id":"work-config-probe","work_version":1},"verdict":null}
```

只检查关键字段（预期输出 `true`）：

```bash
"$CONFIG_BIN" preview --manifest examples/bench.json \
  < examples/request.json \
  | jq -e '.mode == "offline" and .execution == "not_run" and .verdict == null and .matched_delivery_kinds == ["probe_report"] and .request == $r[0]' \
    --slurpfile r examples/request.json
```

### 5.8 本仓 CLI：额外 capability 命中另一个交付种类

`examples/request-audit-recheck.json` 的 `capability` 是清单 `capabilities` 里声明的 `config-demo:audit-recheck`：

```bash
"$CONFIG_BIN" preview --manifest examples/bench.json \
  < examples/request-audit-recheck.json \
  | jq -e '.matched_delivery_kinds == ["audit_note"] and .execution == "not_run" and .verdict == null'
```

预期 stdout：`true`。

### 5.9 本仓 CLI：另一份配置 → 另一组允许集合

```bash
"$CONFIG_BIN" preview --manifest examples/bench-alt.json \
  < examples/request-alt.json
```

预期 stdout：

```json
{"allowed_capabilities":["config-alt:batch-check"],"allowed_delivery_kinds":["batch_summary"],"allowed_work_kinds":["config_batch"],"bench_id":"config-alt","execution":"not_run","manifest_version":"0.2.0","matched_delivery_kinds":["batch_summary"],"mode":"offline","request":{"bench_id":"config-alt","capability":"config-alt:batch-check","content_sha256":"5ef26996b8e485c88adf43e27b2c75905fca514dbe0e14e66b2eb69e757721e7","delivery_id":"delivery-config-batch","environment_id":"fixture-v1","manifest_version":"0.2.0","project_id":"demo","request_id":"demo-config-batch","schema_version":1,"work_id":"work-config-batch","work_version":1},"verdict":null}
```

### 5.10 本仓 CLI：默认 stdin 信封模式（≤16 KiB）

```bash
python -X utf8 -c "import json,sys; m=json.load(open(sys.argv[1],encoding='utf-8')); r=json.load(open(sys.argv[2],encoding='utf-8')); sys.stdout.write(json.dumps({'manifest':m,'request':r}))" \
  examples/bench.json examples/request.json \
  | "$CONFIG_BIN" \
  | jq -e '.mode == "offline" and .execution == "not_run" and .verdict == null and .matched_delivery_kinds == ["probe_report"]'
```

预期 stdout：`true`。

### 5.11 本仓 CLI：拒绝路径

未知 capability：

```bash
jq '.capability = "config-demo:missing"' examples/request.json \
  | "$CONFIG_BIN" preview --manifest examples/bench.json
echo "unsupported capability exit=$?"
```

预期 stdout：

```text
{"error":"unsupported capability config-demo:missing","schema_version":1}
unsupported capability exit=1
```

纯零版本清单：

```bash
jq '.version = "0.0.0"' examples/bench.json > "$DEMO_ROOT/bench-zero.json"
"$CONFIG_BIN" describe --manifest "$DEMO_ROOT/bench-zero.json"
echo "zero version exit=$?"
```

预期 stdout：

```text
{"error":"version must not be zero","schema_version":1}
zero version exit=1
```

未知字段：

```bash
jq '.auto_accept = true' examples/bench.json > "$DEMO_ROOT/bench-unknown.json"
"$CONFIG_BIN" describe --manifest "$DEMO_ROOT/bench-unknown.json"
echo "unknown field exit=$?"
```

预期 stdout 是单行 JSON 错误：`error` 以 `invalid json: unknown field` 开头（字段名 `auto_accept`），`schema_version` 为 1；随后一行 `unknown field exit=1`。

自动接受被开启：

```bash
jq '.delivery_kinds.probe_report.auto_accept_on_verify_pass = true' examples/bench.json \
  > "$DEMO_ROOT/bench-autoaccept.json"
"$CONFIG_BIN" describe --manifest "$DEMO_ROOT/bench-autoaccept.json"
echo "auto accept exit=$?"
```

预期 stdout：

```text
{"error":"auto_accept_on_verify_pass must be false or omitted","schema_version":1}
auto accept exit=1
```

默认信封超过 16 KiB：

```bash
python -X utf8 -c "import sys; sys.stdout.write(' ' * 16385)" | "$CONFIG_BIN" >/dev/null
echo "oversize exit=$?"
```

预期终端显示（第一行来自被测二进制的 stderr，第二行来自 echo）：

```text
invalid input: input exceeds 16384 bytes
oversize exit=1
```

## 6. 配置研究台组件如何接入

### 6.1 对应关系

| 平台概念 | 本组件的离线等价物 | 说明 |
| --- | --- | --- |
| 研究台清单 `bench.json` | `Manifest`（`describe --manifest`） | 声明 `bench_id`、`version`、`work_kinds`、`delivery_kinds` 与能力 |
| 项目绑定/注册 | 清单通过 `Manifest::parse` 校验 | 真实注册走 ProofMesh Host 的 `PUT /api/v4/projects/{project_id}/benches/{bench_id}`；本 demo 不连 PM、不写数据库 |
| 请求 | `Request`（`preview --manifest` 的 stdin） | 字段与 workbench-v1 契约一致；未知字段拒绝 |
| 工作种类 / 交付种类 | `work_kinds` / `delivery_kinds` | 新增只需改清单，不改 Rust 代码 |
| capability 匹配 | `matched_delivery_kinds` | 请求 `capability` 落在某个交付种类的 `auto_verify_capability` 或 `capabilities` 中才算允许 |
| 离线回执 | `preview` 输出 | 回显请求 + `mode=offline`、`execution=not_run`、`verdict=null` |

匹配规则（缺一即拒绝）：请求字段全部合法（标识符、`schema_version=1`、`work_version>0`、`content_sha256` 为 64 位小写十六进制）→ `request.bench_id == manifest.bench_id` → `request.manifest_version == manifest.version` → `request.capability` 属于至少一个交付种类的允许集合。`content_sha256` 只校验格式，组件不复算正文摘要。

### 6.2 用固定契约的两台清单直接对拍

```bash
"$CONFIG_BIN" preview --manifest "$DEMO_ROOT/ProofMesh-Bench-LAMPAS/bench.json" \
  < "$DEMO_ROOT/ProofMesh-Bench-LAMPAS/examples/request.json" \
  | jq -e '.bench_id == "parity-725" and .matched_delivery_kinds == ["probe_report"] and .execution == "not_run" and .verdict == null and .request == $r[0]' \
    --slurpfile r "$DEMO_ROOT/ProofMesh-Bench-LAMPAS/examples/request.json"

"$CONFIG_BIN" preview --manifest "$DEMO_ROOT/ProofMesh-Bench-Lean4/bench.json" \
  < "$DEMO_ROOT/ProofMesh-Bench-Lean4/examples/request.json" \
  | jq -e '.bench_id == "lean4-proof" and .matched_delivery_kinds == ["leaf_proof"] and .execution == "not_run" and .verdict == null and .request == $r[0]' \
    --slurpfile r "$DEMO_ROOT/ProofMesh-Bench-Lean4/examples/request.json"
```

预期 stdout：两行 `true`。

### 6.3 不改代码接入第三台合成研究台

下面的清单只在 `examples/bench.json` 的基础上改字段：新 `bench_id`、新版本、新工作种类 `third_probe`、新交付种类 `third_report`，并在 `capabilities` 中声明第二个能力。Rust 代码不变。

```bash
jq '
  .bench_id = "config-third" |
  .display_name = "第三台合成研究台" |
  .version = "0.3.0" |
  .work_kinds = {"third_probe": {"label": "third_probe"}} |
  .delivery_kinds = {"third_report": {
    "auto_verify_capability": "config-third:check",
    "capabilities": ["config-third:recheck"],
    "auto_accept_on_verify_pass": false
  }}
' examples/bench.json > "$DEMO_ROOT/bench-third.json"

digest=$(printf %s config-third | sha256sum | cut -d' ' -f1)
jq --arg digest "$digest" '
  .request_id = "demo-config-third" |
  .bench_id = "config-third" |
  .manifest_version = "0.3.0" |
  .work_id = "work-config-third" |
  .delivery_id = "delivery-config-third" |
  .capability = "config-third:recheck" |
  .content_sha256 = $digest
' examples/request.json > "$DEMO_ROOT/request-third.json"

"$CONFIG_BIN" preview --manifest "$DEMO_ROOT/bench-third.json" \
  < "$DEMO_ROOT/request-third.json" \
  | jq -e '.matched_delivery_kinds == ["third_report"] and .allowed_work_kinds == ["third_probe"] and .execution == "not_run" and .verdict == null'
```

预期 stdout：`true`。

说明：`content_sha256` 按契约样例的演示约定取 `sha256(bench_id)` 的十六进制；本组件只校验格式。真实平台里的注册、权限、项目绑定、租约与跨台来源回查属于 PM Host 侧（见 `docs/PROJECT_WORKBENCHES.md` 与 #910 的验收范围），不在本 demo 内。

## 7. 本仓自测

```bash
(cd "$CONFIG_REPO" && cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked)
```

预期：`cargo fmt --check` 无输出；clippy 以 `Finished ...` 结束；测试输出三组 `test result: ok.`，分别为 7 / 8 / 8 条，共 23 passed，退出码 0。

## 8. 验收判据

全部满足才算通过：

1. revisions 核对输出 4 行 `OK`，且 ProofMesh 契约分支 HEAD 为 `0cfb48a51b2530fabc98b724879ae20004875bc5`；
2. 上游 `check.sh` 退出 0，stdout 三行：`parity-725 request OK`、`lean4-proof request OK`、`Adapter preview OK`；
3. Verifier 两条预览均为 `execution=not_run`、`verdict=null`，请求原样回显；`work_version=0` 退出码 1；
4. Adapter 两条输出为 `needs_recheck` 与 `ignore`，均 `mode=offline`、`submitted=false`；
5. 本仓 `describe`、主示例 `preview`、额外 capability、另一份配置、默认信封五类输出与上文一致；未知 capability、零版本、未知字段、`auto_accept_on_verify_pass=true`、超过 16 KiB 的输入均被拒绝；
6. 本仓 `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 全绿（23 passed）；
7. 全部成功输出里 `verdict` 为 `null`、`execution` 为 `not_run`，没有出现 `passed` 之类的结论字段；
8. 既有工作区目录无改动；参考仓在临时目录里是固定 revision 的 detached HEAD。

## 9. 边界

- 不真实执行：不调用 Lean、不运行验证器队列、不启动 PM Host、不连数据库、不提交网关；预览本身不访问网络（首次克隆与 Cargo 依赖下载除外）。
- 不写 PM：不创建/修改项目、工单、交付、复核或事件；不携带凭据；清单不授予操作权限。
- 不产生通过结论：`execution=not_run`、`verdict=null`；`auto_accept_on_verify_pass` 只允许省略或 `false`。匹配成功只表示格式、版本与清单声明的 capability 一致，不表示命题成立或交付被接受。
- 不是第三台研究台的生产实现：不新增领域表、迁移、路由或研究台依赖；#910 要求的 Host 运行中注册未知工作种类与跨台来源回查仍需在 PM 侧集成验收。
- 参考材料均为公开合成样例；不引入真实待验证材料。

## 10. 回滚与清理

所有本轮新增产物都在 `$DEMO_ROOT`（`mktemp -d` 创建的临时目录）与本仓构建目录里；没有修改 `pm507ledger`、`ProofMesh-Verifier`、`ProofMesh-Adapter-Goldbach` 等既有目录。

```bash
# 先确认变量指向本次 mktemp 创建的临时目录
echo "将删除临时目录：$DEMO_ROOT"
ls "$DEMO_ROOT"

# 确认无误后再执行
rm -rf "$DEMO_ROOT"
```

- 本仓：`git -C "$CONFIG_REPO" status --short` 应为空；提交保留在本地 git 历史中。需要撤销本次提交时用 `git -C "$CONFIG_REPO" revert <commit>`；本仓没有持久状态、迁移或外部提交。
- 若为本仓单独构建了 target（没有使用共享 `CARGO_TARGET_DIR`），删除 `$CONFIG_REPO/target` 即可；共享 `CARGO_TARGET_DIR` 不要删除。
- 本仓没有设置远端、没有推送、没有开 PR、没有评论 issue。

## 11. 本次实测记录（2026-12-20）

按本 roadmap 在本机完整跑过一遍，结果如下：

- 四个参考仓按上表 revision 检出；ProofMesh 契约分支 HEAD `0cfb48a51b2530fabc98b724879ae20004875bc5`；
- `check.sh "$DEMO_ROOT"` 输出：

```text
parity-725 request OK
lean4-proof request OK
Adapter preview OK
```

- Verifier 两条预览与 Adapter 两条预览输出与第 5 节一致；`work_version=0` 退出 1；
- 本仓五类成功路径与五类拒绝路径输出与第 5 节一致；固定契约 LAMPAS / Lean 4 清单经本仓 CLI 预览均输出 `true`；第三台合成清单在未改代码的情况下匹配 `third_report`；
- 本仓三条检查命令全绿：`cargo test --locked` 为 `7 passed`（cli）+ `8 passed`（manifest）+ `8 passed`（preview）= 23 passed，0 failed。

## 12. 故障排查

| 现象 | 原因 | 处理 |
| --- | --- | --- |
| `winuxcmd: command not found: jq` | MSYS 的 `jq` 是不可用存根；子 bash 又把它排在 PATH 前面 | 按第 1 节用 `gh release download` 下载 jq 到 `$DEMO_ROOT/bin` 并前置 PATH；跑 `check.sh` 使用 `$GIT_BASH`（Git 自带 bash） |
| `UnicodeDecodeError: 'gbk' codec ...` | Windows 下 Python 默认按 GBK 打开文件 | 使用 `python -X utf8`，并在 `open(..., encoding='utf-8')` 中显式指定编码 |
| `cargo run --locked` 报依赖找不到 | 首次运行需要 Cargo 下载锁定依赖 | 确认网络与 Cargo 缓存；使用共享 `CARGO_TARGET_DIR` 可复用已有构建 |
| `check.sh` 报 `Unexpected revision for ...` | 参考仓 HEAD 不在固定提交 | 回到第 2 节重新 `git -C "$DEMO_ROOT/<name>" checkout --detach <revision>` |
| `jq` 报 `Could not open ...: Unknown error`（路径含中文） | Windows 原生 jq 打不开含中文的绝对路径 | 按第 5.6 节先 `cd "$CONFIG_REPO"`，用相对路径 `examples/...`；或把文件复制到 `$DEMO_ROOT`（ASCII 路径）再传给 jq |
| `git clone` 目标已存在 | 上一次运行留下的目录 | 重新执行第 1 节的 `mktemp -d` 获得新目录，或手工删除本次 `$DEMO_ROOT` 后重来 |
