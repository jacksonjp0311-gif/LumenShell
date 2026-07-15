# AGENTS.md — Lumen

**Iteration contract for humans and AIs working on this codebase.**  
Prefer `ctx`, `pulse`, `snapshot`, `mind` over re-exploring the tree.

---

## Identity

| | |
|--|--|
| **Product** | Lumen (binary: `lumen`) |
| **Prompt** | `◈ ✦ Lumen · PHI · dir [branch ✓] ▸` — face · star+**Lumen** · voice · cwd · git · triangle |
| **Tagline** | Light through the geometry |
| **Mission** | Human + AI shell that interconnects systems under permission |
| **Not** | Bash · PowerShell · a chat app |
| **Version** | `0.9.2` (H4 selfmod) — see `Cargo.toml` |

---

## Locked design system (do not drift)

### Brand marks

| Element | Spec |
|---------|------|
| Display name | **`Lumen`** (capital L always) |
| Prompt | `◈ ✦ Lumen · PHI · dir [branch ✓/*] ▸` (mind on) · `◌ ✦ Lumen · dir … ▸` (mind off) |
| Star + name color | **Same** — Role **Cyan** / `prompt_name()` |
| Mind face / voice | **Aloe** — `◈` + PHI/GROK/… via `mind_name()` |
| Triangle `▸` | Success green when ok · error red hollow `▹` when last exit ≠ 0 |
| Path in prompt | **Never** — use `pwd` / `status` |
| Banner title | `*  Lumen` in brand cyan |
| Box borders | Cyan bold, width-perfect via `unicode-width` |

### Philosophy

1. **Dark field** — calm, cybernetic, no visual noise  
2. **Luminous cyan primary** — brand, borders, keywords, prompt  
3. **Gold secondary** — accents only (tables, emphasis), **not** the prompt star  
4. **Perfect geometry** — never hand-pad box ends  
5. **Fluid input** — Enter always works; Windows paths keep `\`  
6. **Dual mind** (optional) — humans see tables; AIs parse `LUMEN_MIND`  

### Canonical palette (`theme lumen` — default, locked)

| Role | RGB | Hex-ish | Use |
|------|-----|---------|-----|
| **Cyan** | `0, 220, 255` | `#00DCFF` | Brand, star, Lumen, headings, borders, keywords |
| **Blue** | `80, 140, 255` | `#508CFF` | Paths (when shown), secondary structure |
| **Gold** | `255, 200, 80` | `#FFC850` | Accents, table highlights — **not** prompt star |
| **Soft white** | `220, 230, 240` | `#DCE6F0` | Body text |
| **Dim** | `100, 110, 130` | `#646E82` | Muted labels, hints |
| **Success** | `80, 220, 140` | `#50DC8C` | OK, allow, `▸` ok |
| **Warn** | `255, 180, 60` | `#FFB43C` | Dry-run, caution |
| **Error** | `255, 90, 100` | `#FF5A64` | Failures, deny, `▹` err |
| **Agent** | `180, 140, 255` | `#B48CFF` | Agent protocol / channels |

### Presets (secondary)

| Name | When |
|------|------|
| `lumen` | **Default — production brand** |
| `aurora` | Cool green-cyan experiment |
| `ember` | Warm amber experiment |
| `mono` | Accessibility / mono demos |

Implement colors only in `src/theme/mod.rs`. UI code calls `LumenTheme::*`, never hardcodes RGB.

### Implementation rules

1. Prompt: star + `Lumen` via `LumenTheme::prompt_name()` only.  
2. Boxes: `pad_cols` / `print_box` / `print_banner` only.  
3. Prefer ASCII inside boxes on Windows (avoid em-dash width bugs).  
4. New commands → `scopes_for_command` + help catalog.  
5. Structured results → `Value` + `render_last` when useful.  
6. Snapshot before risky bulk edits; `revert` to undo.

---

## Directories

```text
LumenShell/
├── AGENTS.md                 ← this contract
├── README.md                 ← product surface
├── run.cmd                   ← double-click launcher
├── Cargo.toml
├── assets/                   ← icons
├── scripts/                  ← install.ps1, launch.cmd
├── perci/                    ← in-tree Bitwork tool (weights · CLI · train)
│   ├── models/*.pwgt         ← 200 MiB associative pack
│   ├── src/                  ← classify · ask · reflex · exact tools
│   └── training/             ← curriculum + from-lumen staging
├── src/
│   ├── theme/                ← palette + perfect boxes (SOURCE OF TRUTH for color)
│   ├── prompt/               ← brand prompt (fancy mode)
│   ├── repl/                 ← basic Enter REPL (default) + optional fancy
│   ├── perci_bridge.rs       ← discover · classify · hybrid first-hop
│   ├── mind.rs · snapshot.rs · value.rs · living.rs
│   ├── memory.rs · context.rs · recipe.rs · permissions.rs
│   ├── protocol/ · agents.rs · jobs.rs · loops.rs · pipeline.rs
│   ├── plugins.rs · power.rs · commands/ · shell.rs · config.rs
│   └── …
├── tests/
└── .lumen/                   ← gitignored snapshots + context
```

### Runtime (`~/.lumenshell/`)

`config.json` · `permissions.json` · `memory.json` · `recipes/` · `pins.json` · `plugins/` · `audit.jsonl` · `history.txt` · icons

---

## UX contract (fluid shell)

1. **Enter** on empty line = no-op.  
2. Permission gate **Enter** = allow all (first time).  
3. **No PATH paste** — ship `run.cmd`.  
4. **Windows paths** — `\` is literal in tokenizer.  
5. **Basic REPL default** — `fancy_repl: false` unless `LUMEN_FANCY=1`.  
6. **Never hang** non-TTY; never leave raw mode stuck.  
7. Prompt is **minimal** — power lives in commands, not chrome.

---

## Capability map (evolve here)

| Layer | Commands |
|-------|----------|
| Core | `help` `about` `mission` `status` `pwd` `cd` `ls` `echo` `exit` |
| Living | `pulse` `map` `mesh` `inventory` `discover` `caps` `evolve` |
| Files | `find` `tree` `search` `cat` `write` `mkdir` `rm` `cp` `mv` … |
| Data | `json` `get` `where` `last` `table` `count` |
| Memory | `remember` `recall` `note` `ctx` · **`cortex`** (selective persistent) |
| Evolve | `snapshot` `revert` `recipe` `loops` `setvar` |
| Mind watch | `phi` · `api` (voice name follows provider/model) |
| Perci tool | **`perci`** · `api hybrid` · classify first-hop (not a full mind) |
| System | `perm` `sys` `net` `desktop` `procs` `http` `jobs` `agent` `serve` `stop` |
| Agent  | **`forge <task>`** in-chat stream (thought·task·edit·worked·recap·tip) · `forge ext` for CLI |
| Flow   | **`flow <goal>`** M3 — Scout→Smith→Critic→Archivist · `flow eval` |
| Daily  | **`drive`** M4 board · `drive go` · prefer mind · self-evolve recipe |
| Quest  | **`quest`** H3 research — hypothesis→cycle→measure→keep/revert · budgets |
| H4     | **`constitution`** · **`selfmod`** propose/apply · auto-revert on fail |

### Mind-watch (observe only · aloe voice)

- Default: **Ollama** `phi4-mini` → shell voice **PHI**
- Full minds: **GROK** (`api grok` / xAI) · **NEMO** (`api openrouter`) · **PHI** (`api ollama`)
- Output is **cybernetic aloe green**, revealed **top→bottom** (not L→R)
- Reflects after commands; **never executes**
- `phi on|off` · `phi always|errors` · `phi <question>` · `api grok|openrouter|ollama|hybrid|off`
- **Durable keys:** `api key xai save` · `api key openrouter save` → `~/.lumenshell/secrets/` (not config/Cortex/git)
- Preflight before chat when keys missing — no silent “API key not set” mid-thought
- Hybrid **preserves** the selected full mind (never force-downgrades NEMO/GROK to Ollama)

### Perci (local Bitwork tool · in-tree `perci/`)

- **Not a full mind** — 200 MiB binary associative network (403k prototypes, 16 domains)
- **Hybrid (recommended):** Perci classifies → answers greeting/identity/math/governance/… locally → escalates code/deep work to PHI/NEMO/GROK
- Discovery: in-tree `LumenShell/perci` first · `PERCI_HOME` / `PERCI_WEIGHTS` override
- `perci status` · `perci classify <q>` · `perci ask <q>` · `perci train` · `api hybrid`
- Train loop: `phi good` → `perci train` → review JSONL → rebuild weights in `perci/` (never auto-mutate `.pwgt` from Lumen)
- Offline rescue: if full mind fails, hybrid may fall back to Perci tool answer

### Cortex memory (from Desktop/Cortex concepts)

- Path: `~/.lumenshell/cortex/events.jsonl` — **survives close / restarts**
- Selective: **no errors**, **no code dumps**, short insights only (no balloon)
- Injected into mind prompts every turn; auto-retains good replies
- `cortex` · `cortex search <q>` · `cortex remember <text>` · `cortex status`

---

## Cybernetic snapshot / mind

```text
snapshot [label]     → .lumen/snapshots/<id>/
revert <id|label>    → restore (+ safety snap)
mind human|dual|mind → output envelope
```

`LUMEN_MIND` fenced blocks are for AI entry; default UI is human-first.

---

## Build

```bat
run.cmd
run.cmd -c "pulse"
cargo test

REM Perci tool (in-tree)
cd perci
cargo build --release
cd ..
run.cmd -c "perci status"
run.cmd -c "api hybrid"
```

---

## Product principles

1. Ask first (permissions).  
2. Interconnect (mesh of tools, agents, memory).  
3. Reversible (snapshot / revert).  
4. Compress (ctx / mind).  
5. Fluid (Enter, paths, no ceremony).  
6. Luminous brand (**✦ Lumen** in cyan).

When in doubt: less chrome, more signal, same cyan star.
