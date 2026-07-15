# H3 Quests — multi-day research loops

**Status:** live (v0.9.1)  
**Not AGI** — long-horizon lab work under budgets, evidence, and human decisions.

## Loop

```text
goal + success criteria
   → hypothesis (falsifiable)
   → experiment cycle (snap → scout/flow → measure → critic)
   → decide: keep | revert
   → curriculum distill
```

## Commands

```text
quest start <goal> [--days 3] [--max-exp 10] [--success cargo_check]
quest start "green check" --success cargo_check --success eval_80
quest hypothesis "Dual critic catches broken builds before merge"
quest cycle
quest measure
quest keep | quest revert
quest curriculum
quest status | list | close
```

### Success specs (`--success`)

| Spec | Meaning |
|------|---------|
| `cargo_check` | `cargo check` exit 0 |
| `cargo_test` | `cargo test` exit 0 |
| `eval_80` | `flow metrics` eval_last_pct ≥ 80 |
| `file:path` | path exists |
| `shell:cargo test -q` | limited allowlist (cargo/git/rustc) |

Defaults if omitted: `cargo_check` (if Rust) + `eval_80`.

## Budgets

- `max_days` — hard deadline  
- `max_experiments` — cycle count  
- `max_secs_per_experiment` / `max_total_secs` — wall clock  

## Storage

`.lumen/quests/items/*.json` · `registry.json` · `*-curriculum.md`

## Relation to Flow

| Layer | Role |
|-------|------|
| **quest** | multi-day scientific loop |
| **flow** | single conductor mission (Scout→Smith→Critic→Archivist) |
| **drive** | daily board |

`quest cycle` uses flow under the hood (skip-forge by default for safety).
