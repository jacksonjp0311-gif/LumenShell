# H1 Mind Lab — dual critic · budgets · richer eval

**Status:** live (post-M4)  
**Slice:** Reliable multi-mind foundation toward AGI-adjacent mesh (not AGI itself)

## Features

| Flag / command | Purpose |
|----------------|---------|
| `flow --dual-critic <goal>` | Deterministic critic + full-mind review (read-only) |
| `flow --budget-secs N` | Soft wall-clock budget; skip smith if exceeded |
| `flow --budget-rounds N` | Hint to smith in forge prompt |
| `flow eval` | 10-probe harness |
| `flow metrics` | forge_rate · teach_confirm_rate · dual_critic_runs · budget_hits · eval_last_pct |

## Dual critic rules

1. Deterministic layer always runs (snapshot, git, cargo, secrets, forge expectation).
2. LLM layer is optional and **advisory**.
3. Deterministic **fail is sticky** — mind cannot upgrade fail→pass.
4. LLM fail elevates final verdict to fail; warn elevates pass→warn.

## Example

```text
flow --dual-critic --budget-secs 180 --skip-forge review keystore safety
flow eval
flow metrics
```
