# Lumen beyond Grok Build — evolution plan

**Status:** living plan (v3) — **M4 Daily Driver live** (`drive` · `flow eval` · v0.9.0)  
**Product:** LumenShell  
**Thesis:** Do not out-chat Grok Build. **Out-mesh** it — a governed, multi-mind, reversible, host-interconnected evolution shell that *remembers, routes, proves, and undoes*.

---

## 1. What Grok Build is (competitor / baseline)

Grok Build (and peers: Cursor, Claude Code, Codex) optimize for:

| Strength | Shape |
|----------|--------|
| Single strong cloud mind | One model, one session |
| Repo edit loop | Read → patch → test → PR |
| Tool use | Shell, files, search, browser |
| Speed of authoring | Human + agent in an IDE/TUI |

**Limits they share:**

- Session amnesia (or weak cross-session memory)
- One brain path (no local reflex + cloud escalate mesh)
- Weak *host* identity (not a shell of permissions, desktop, network, jobs)
- Learning is “in the model” or ad-hoc notes — not receipts + ranked lessons
- Hard to reverse: git helps, but no first-class cybernetic snapshot culture
- Not permission-native: tools are powerful, governance is secondary
- Outside the user’s daily OS surface (editor-bound)

---

## 2. What Lumen already has (unfair advantages)

| Layer | Today | Why Grok Build doesn’t own this |
|-------|--------|----------------------------------|
| **Shell identity** | `✦ Lumen` REPL, fluid Enter, Windows paths | Not an IDE sidecar — *is* the work surface |
| **Permissions** | fs / desktop / net / process / system / agent | Ask-first governance |
| **Hybrid mind** | Perci (tool) → PHI/NEMO/GROK (full) | Multi-path intelligence |
| **Presets** | `nemo` · `hybrid-nemo` · `grok` · `phi` · … | Options open |
| **Nexus** | Shared alignment packet + lessons | Same rules for every AI surface |
| **Bridge** | 64-doc deterministic repo index | LLM-free structure first |
| **Cortex** | Selective durable insights | Survives restart |
| **Snapshot/revert** | Cybernetic checkpoints | Evolution is reversible |
| **Forge** | In-shell coding agent + receipts | Governed mutation |
| **RNA** | Temporary mission transcript | Mission ≠ durable source |
| **Recipes / loops** | Playbooks | System can run itself |
| **Perci train** | Offline Bitwork growth | Local adaptation without cloud FT |

**Baseline mesh (now):** lessons ≥ 6 · bridge 64 · hybrid on · presets live · keys durable when saved.

---

## 3. North star — “Lumen Flow” (more advanced than Grok Build)

```text
                    HUMAN  (evidence gate · phi good · Enter=allow)
                      │
          ┌───────────┼───────────┐
          ▼           ▼           ▼
       pulse       mission      forge/act
       (health)    (RNA)        (mutate)
          │           │           │
          └─────► NEXUS ALIGN ◄───┘
                      │
         ┌────────────┼────────────┐
         ▼            ▼            ▼
      Perci        Full mind     Bridge
      classify     NEMO/GROK/PHI context packet
      local-ok     deep work     evidence-first
         │            │            │
         └────────────┼────────────┘
                      ▼
              RECEIPTS · LESSONS · CORTEX
                      │
                      ▼
              SNAPSHOT / REVERT / RECIPE
```

**Definition of more advanced:**

1. **Every action is governable** (scope + dry_run + confirm + audit).  
2. **Every mutation is reversible** (snapshot before, revert after).  
3. **Every mind is aligned** (Nexus doctrine + ranked lessons).  
4. **Every win is teachable** (receipt → lesson → optional Perci stage).  
5. **Routing is honest** (tool vs mind; local vs cloud).  
6. **Host is in the mesh** (desktop, net, jobs, plugins — under permission).  
7. **Missions have lifecycle** (RNA start → work → close → promote or decay).  
8. **Human remains authority** (no self-validating agents).

Grok Build is a **great coder in a sandbox**.  
Lumen Flow is a **living system that evolves itself under your grants**.

---

## 4. Capability gap map (what to build)

### P0 — Make the flow *daily* (1–2 weeks)

| Gap | Deliverable | Beats Grok Build how |
|-----|-------------|----------------------|
| Keys often unset | First-run key wizard + `pulse` red/green | Reliability of multi-mind |
| Forge without auto-snapshot | `forge` always snapshots; label = task stem | Fearless mutation |
| Mission UX buried | `mission start\|status\|close` wrapping RNA | Explicit lifecycle |
| Context scatter | `ctx pack <task>` = bridge + nexus + cortex + last errors | Better than ad-hoc chat context |
| Teach loop manual | `phi good` already candidates lessons; add `lessons confirm` UX | Durable skill growth |
| Hybrid invisible mid-chat | Show `PERCI·domain` / `NEMO escalate` breadcrumb always | Trust + cost awareness |

### P1 — **Lumen Conductor** (the anti-Grok-Build core) (2–4 weeks)

A single command that *runs the advanced flow*:

```text
lumen flow <goal>
# or:  flow <goal>
```

**Pipeline (deterministic orchestration, LLM only where needed):**

1. **Anchor** — repo root, `pulse`, perm check, mind preset ready  
2. **Snapshot** — `snap flow-<id>`  
3. **Align** — Nexus packet for goal  
4. **Route** — Perci classify: local vs deep  
5. **Pack** — bridge query + ctx + cortex top hits  
6. **Plan** — full mind returns bounded steps (JSON)  
7. **Execute** — each step: recipe / forge / shell under gate  
8. **Verify** — cargo test / targeted check / user criteria  
9. **Receipt** — append mission + forge receipt  
10. **Teach** — propose lesson; human `confirm`  
11. **Close** — RNA decay or promote; optional Perci train stage  

**Why this is more advanced than Grok Build:**  
Grok Build *is* step 6–8 in a vacuum.  
Lumen Flow *wraps* coding in anchor → align → pack → prove → teach → reverse.

### P2 — Multi-agent mesh (3–6 weeks)

| Role | Mind | Job |
|------|------|-----|
| **Scout** | Perci + bridge | Classify, retrieve, no writes |
| **Smith** | NEMO/GROK forge | Mutate code under ask |
| **Critic** | Second mind or PHI | Review diff + tests (no write) |
| **Archivist** | Cortex + lessons | Distill after human good |

Channels via existing `agent` protocol; jobs for long runs; never shared secret promotion.

### P3 — Platform depth (ongoing)

| Theme | Work |
|-------|------|
| **Secure vault** | DPAPI/keychain for keystore; secret scan on receipts |
| **Genome / evolve** | Bounded self-mod proposals with mandatory human merge |
| **Desktop mesh** | Installers, launchers, “open in Lumen” as primary OS surface |
| **Plugin economy** | Signed plugins for domain tools (git, docker, k8s) |
| **Eval harness** | Held-out tasks: recovery, hybrid routing, forge green rate |
| **Perci v0.2** | Curriculum from confirmed lessons only; probe suite in CI |

---

## 5. UX contract for “Flow” (product feel)

```text
◈ ✦ Lumen · NEMO · LumenShell [evolution/* ✓] ▸ flow harden keystore

  pulse     ok · hybrid-nemo · keys ready · bridge 64
  snap      flow-20260715-a1b2
  route     perci → code · escalate NEMO
  pack      4 bridge hits · 2 lessons · cortex 3
  plan      5 steps (approve?)
  [Enter] allow all · n deny · s step

  … forge cards …

  verify    cargo test · exit 0
  teach     lesson candidate · confirm?
  close     receipt · snap retained
```

Prompt stays minimal; **power in the flow**, not chrome.

---

## 6. Non-goals (stay honest)

- Do **not** claim Lumen replaces frontier models.  
- Do **not** auto-train NEMO/GROK weights.  
- Do **not** auto-write Cortex from raw failures.  
- Do **not** bypass permissions for “agent convenience.”  
- Do **not** become another IDE clone — remain a **shell**.

---

## 7. Milestones

| Milestone | Name | Exit criteria |
|-----------|------|----------------|
| **M0** | Mesh solid | Presets NEMO/GROK/PHI · keys · hybrid · pulse truth · 6+ lessons |
| **M1** | Flow alpha | `flow <goal>` steps 1–11 for rust workspace tasks; snapshot always |
| **M2** | Flow beta | Critic pass + verify gates + lesson confirm rate measured |
| **M3** | Conductor | Multi-agent scout/smith/critic; jobs; mission registry |
| **M4** | Daily driver | You prefer Lumen Flow over external agent for Lumen’s own evolution |

**You are at H4 selfmod live** (`constitution` + `selfmod` + quest `--smith --dual`) on M4/H1/H3. Prefer Lumen over external agents for evolution.

---

## 8. First three implementation slices (concrete)

### Slice A — `flow` skeleton (no new LLM cleverness)

- Command `flow <goal>` / `flow status` / `flow close`  
- Always snapshot + align + route breadcrumb + pack print  
- Hand off deep work to existing `forge`  
- Write receipt under `.lumen/missions/`

### Slice B — Verify + teach hooks

- After forge: run configured verify (`cargo test` / `cargo check`)  
- On green + user confirm: lesson candidate auto  
- `lessons confirm <id>` promotes validated  

### Slice C — Conductor presets

- `flow --mind hybrid-nemo`  
- `flow --mind hybrid-grok`  
- Fail closed if key missing (preflight already exists)

---

## 9. Metrics (prove “more advanced”)

| Metric | Target |
|--------|--------|
| Time-to-safe-mutate (snap+perm+align) | < 5s automatic |
| % forge sessions with snapshot | 100% |
| % successful flows with receipt | 100% |
| Lessons confirmed / week | ≥ 2 while actively evolving |
| Hybrid local-answer rate | Track (cost + latency win) |
| Revert used without panic | Possible anytime |
| External-agent dependency for Lumen self-work | Declining |

---

## 10. Operating principle

> **Grok Build writes code.**  
> **Lumen evolves a system** — code, memory, permissions, missions, and minds — under your light.

Outside Grok (this session) remains a valid *teacher*.  
Inside NEMO/GROK/PHI + Perci + Flow becomes the *runtime civilization*.

When ready to implement: start **Slice A** — `flow` command skeleton.
