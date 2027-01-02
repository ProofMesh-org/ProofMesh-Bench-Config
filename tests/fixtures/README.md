# 固定契约夹具

这些文件是从 workbench-v1 固定版本契约中复制的合成样例，只用于本仓的兼容性测试（只读，不是真实数据）：

- `bench-725.json`、`request-725.json`：`ProofMesh-org/ProofMesh-Bench-LAMPAS`，提交 `86e38ff78014d2fa58d3cff36f1db1d92acf30df` 的 `bench.json` 与 `examples/request.json`；
- `bench-lean4.json`、`request-lean4.json`：`ProofMesh-org/ProofMesh-Bench-Lean4`，提交 `03231ed828957f711d64b8578b6a936b7ca99ab5` 的 `bench.json` 与 `examples/request.json`。

上游来源与固定提交见 ProofMesh 仓 `tests/cross_repo/workbenches-v1.json` 及 `docs/v4-workbench-contracts` 分支的 `contracts/workbench-v1/revisions.txt`。

可使用 `python3 scripts/check_fixture_parity.py --workbenches-v1 <ProofMesh>/tests/cross_repo/workbenches-v1.json` 校验本目录夹具与上游 `workbenches-v1.json` 摘要及 `verifier-lanes-v1.json` 能力集合保持一致。
