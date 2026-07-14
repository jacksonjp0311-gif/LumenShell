<p align="center">
  <img src="assets/lumenshell-icon.png" alt="Lumen" width="96" height="96" />
</p>

<h1 align="center">Lumen</h1>

<p align="center">
  <strong>Light through the geometry</strong><br/>
  The intelligent shell for humans and AIs — interconnected, reversible, local-first.
</p>

<p align="center">
  <code>✦ Lumen ▸</code>
</p>

---

## Why Lumen exists

Traditional shells optimized for **scripts and pipes of text**.  
Modern work optimizes for **people and agents evolving systems together**.

| Classic shells | Lumen |
|----------------|--------|
| Bash / zsh — text streams, decades of glue | Structured tables + text when you need it |
| PowerShell — rich objects, Windows-native | Cross-platform *intent*, Windows-first polish |
| Fish — delightful interactive UX | Clean brand prompt, Enter that always works |
| Nushell — data as tables | Living mesh: memory, recipes, snapshots, agents |

**Lumen is not a clone of any of them.**  
It is a **collaboration layer**: governed access to desktop, network, and host; durable memory; context packs that save tokens; cybernetic snapshots so evolution is reversible.

```text
✦ Lumen ▸ pulse
✦ Lumen ▸ snapshot before-change
✦ Lumen ▸ find main
✦ Lumen ▸ revert before-change
```

---

## Install (for others)

One script. Builds Lumen, puts `lumen` on your PATH, and adds a desktop launcher.

### Windows (PowerShell)

```powershell
# 1) Get the repo
git clone <your-repo-url> LumenShell
cd LumenShell

# 2) Install (builds release + PATH + desktop icon)
Set-ExecutionPolicy -Scope Process Bypass -Force
.\install.ps1
```

Or **double-click `install.cmd`**.

| Flag | Meaning |
|------|---------|
| `.\install.ps1 -SkipBuild` | Reuse existing `target\release\lumen.exe` |
| `.\install.ps1 -NoDesktop` | Skip desktop shortcut |
| `.\install.ps1 -Quiet` | Less chatter |

**Requirements:** [Rust](https://rustup.rs/) (script will offer `winget install Rustlang.Rustup` if missing).

### Linux / macOS (bash)

```bash
git clone <your-repo-url> LumenShell
cd LumenShell
chmod +x install.sh
./install.sh
```

| Flag | Meaning |
|------|---------|
| `./install.sh --skip-build` | Reuse existing release binary |
| `./install.sh --no-desktop` | Skip `.desktop` / shortcut |
| `./install.sh --quiet` | Less chatter |

**Requirements:** [Rust](https://rustup.rs/) (script can launch the rustup installer if missing).

### After install — start Lumen

| Platform | How |
|----------|-----|
| Windows | Desktop **LumenShell** / **Lumen.cmd**, or `run.cmd`, or new terminal: `lumen` |
| Linux / macOS | `lumen` or `./run.sh` |

```text
◈ ✦ Lumen · PHI ▸
```

First run: press **Enter** at the permission gate, then try `help` · `pulse` · `phi`.

**Optional mind (PHI):** [Ollama](https://ollama.com) + `ollama pull phi4-mini` · `ollama serve`

### Quick run without full install

Already have the folder and Rust?

```bat
REM Windows
run.cmd
```

```bash
# Unix — build once, then:
cargo build --release
./target/release/lumen
# or after install.sh:
./run.sh
```

---

## What you can do

### See the living system
```text
pulse          # interconnect health
mesh           # agents · jobs · scopes · host
inventory      # structured machine + session
discover       # what is open vs gated
```

### Navigate and shape code
```text
ls · cd · find · tree · search
cat · write · mkdir · cp · mv · rm
```

### Remember and compress (for you and for agents)
```text
remember key value
recall key
cortex                # selective persistent cortex (insights; no errors/code)
cortex status
ctx show              # dense session pack
ctx export            # writes .lumen/context.md
```

### Evolve safely
```text
snapshot before-refactor
# … change the system …
revert before-refactor    # reverse the code
recipe run pulse-check
```

### Automate without losing control
```text
repeat 3 { echo tick }
for i in 1..5 { echo step $i }
perm grant network
[AGENT:helper]
intent: list files
action: ls
governance: dry_run=true
```

### Mind-watch (PHI by default · local phi4-mini)

A luminous observer on your GPU via **Ollama**. It **sees** and **replies** — it never executes.  
Shell prompt face: `◈ ✦ Lumen · PHI ▸` (voice name follows `api`).

```text
phi                 # status
phi on / phi off
phi smart           # default — questions / unknown / errors only (snappy)
phi always          # reflect after every command (slower)
phi vivid / instant # cascade animation on/off
phi how do I snapshot?
api                 # ollama · openrouter · xai · off
cortex              # selective memory (no errors / no code dumps)
```

Requires: `ollama serve` and model `phi4-mini`.

#### Bounded autonomy and learning

```text
phi act <task>       # snapshot, then bounded read/patch/write/verify loop
phi fix [hint]       # repair the last captured command/act failure
phi good             # approve the last PHI reply
phi bad <reason>     # reject it and preserve the evaluation receipt
phi correct <answer> # approve a preferred replacement
phi learn <fact>     # explicitly retain a durable lesson/preference
phi lessons          # show local learning receipt status
phi train dataset    # export approved examples; does not alter model weights
```

Agent mode has its own authority gate:

```text
perm grant agent     # enable governed model-directed tool use
perm revoke agent    # stop agent mode without disabling normal shell commands
```

The agent scope never implies filesystem, process, network, desktop, or system
access; every underlying capability must also be granted independently.

Act mode is workspace-confined. It cannot traverse outside the active workspace,
requires a safety snapshot, uses file tools for mutations, restricts shell calls
to verification commands, stops after eight rounds, and appends local operation
receipts under `~/.lumenshell/autonomy/`. PHI output never validates itself:
durable learning requires an explicit human approval or correction.

```text
  ◈ PHI  thinking…
  ◈ PHI · reply  1840ms
  │ short aloe answer top→bottom
```

---

## Design language

Dark field. **Cyan** brand. Geometry that never breaks.

| Role | RGB | Use |
|------|-----|-----|
| Cyan | `0, 220, 255` | `✦` · **Lumen** · borders · headings |
| Blue | `80, 140, 255` | Paths (commands, not prompt) |
| Gold | `255, 200, 80` | Accents & tables |
| Soft white | `220, 230, 240` | Body |
| Dim | `100, 110, 130` | Hints |
| Success / warn / error | green / amber / red | State |
| Agent | violet | Protocol |

Full brand lock for contributors: **[AGENTS.md](AGENTS.md)**.

---

## Architecture (at a glance)

```text
  Human / AI
       │
       ▼
  ✦ Lumen ▸  ── basic Enter REPL (default) · optional fancy editor
       │
       ├─ permissions  (filesystem · desktop · network · process · system)
       ├─ commands     (builtins + plugins + external)
       ├─ living       (pulse · find · tree · inventory)
       ├─ memory/ctx   (remember · context packs)
       ├─ snapshot     (checkpoint · revert)
       ├─ recipes/loops
       └─ mind         (optional compressed AI envelope)
```

Built in **Rust** for safety and speed. Windows-first; Linux-ready.

---

## Command map

<details>
<summary><strong>Core & session</strong></summary>

`help` `about` `mission` `status` `pwd` `cd` `ls` `echo` `history` `set` `alias` `theme` `exit` `clear`

</details>

<details>
<summary><strong>Living & interconnect</strong></summary>

`pulse` `map` `mesh` `inventory` `discover` `caps` `evolve` `perm` `agent` `jobs` `plugins`

</details>

<details>
<summary><strong>Files & search</strong></summary>

`find` `tree` `search` `cat` `write` `mkdir` `rm` `cp` `mv` `touch` `stat` `head` `count`

</details>

<details>
<summary><strong>Data · memory · evolve</strong></summary>

`json` `get` `where` `last` `table`  
`remember` `recall` `forget` `note` `cortex` `ctx`  
`snapshot` `revert` `recipe` `setvar` `vars` `inc` `sleep`  
`repeat` / `for` / `while` / `each`

</details>

<details>
<summary><strong>System scopes</strong></summary>

`sys` `net` `desktop` `procs` `http` `exec` `install`

</details>

---

## Permissions

Lumen asks before touching your world.

| Scope | Meaning |
|-------|---------|
| filesystem | Project files and folders |
| desktop | Desktop paths & shortcuts |
| network | ping, resolve, http |
| process | External programs & jobs |
| system | Host identity & deep env |

```text
perm
perm grant network
perm ask-entry off
```

First launch: **Enter** grants all essentials so you can move.

---

## Data homes

| Location | Holds |
|----------|--------|
| `~/.lumenshell/` | config, permissions, memory, **cortex/**, recipes, audit, icons |
| `.lumen/` (workspace) | context packs, **snapshots** (gitignored) |

---

## For agents & contributors

Read **[AGENTS.md](AGENTS.md)** first:

- Locked color system  
- Directory map  
- UX contract (Enter, paths, no ceremony)  
- Where to change theme / prompt / commands  

---

## Build from source

Prefer **[Install (for others)](#install-for-others)** above. Manual:

```bat
REM Windows
cargo build --release
cargo test
run.cmd
```

```bash
# Linux / macOS
cargo build --release
cargo test
./target/release/lumen
```

Requirements: [Rust](https://rustup.rs/) stable · Windows Terminal recommended on Windows.

Installer entry points:

| File | Role |
|------|------|
| `install.ps1` / `install.cmd` | Windows easy install |
| `install.sh` | Linux / macOS easy install |
| `run.cmd` / `run.sh` | Launch without reinstalling |
| `lumen install` | Refresh desktop icon only |

---

## Benchmarks

Measured on **Windows 10/11**, **LumenShell 0.7.0**, release binary **5.63 MB**, host *JAMES* (2026-07-14).  
Shell/cortex process timings use `api off` so **PHI/Ollama is not included** unless noted. Medians after warm-up.

### Latency at a glance

```text
LumenShell latency (median) — lower is better

  lumen -V              23 ms  █
  cortex cmds          ~20 ms  █
  echo / pulse       ~36 ms  ██
  PHI mind reply    5512 ms  ████████████████████████████████  (~5.5 s)
                   |---------|---------|---------|---------|
                   0        1.4s      2.8s      4.2s      5.5s
```

```mermaid
xychart-beta
    title "LumenShell latency (median ms)"
    x-axis ["version", "echo -c", "cortex", "pulse", "PHI mind"]
    y-axis "ms" 0 --> 6000
    bar [23, 36, 20, 37, 5512]
```

| Workload | Median | What it measures |
|----------|-------:|------------------|
| `lumen -V` | **23 ms** | Process spawn + version print |
| `lumen -c "echo …"` (api off) | **36 ms** | Session init + builtin |
| `cortex status` / list / search | **~20 ms** | Full process + cortex cmd |
| `pulse` | **37 ms** | Living mesh snapshot |
| **PHI manual reply** (Ollama `phi4-mini`) | **~5.5 s** | Mind inference dominates |

### Where the time goes

| Layer | Typical cost | Notes |
|-------|-------------:|-------|
| Cortex in-process ops | **&lt; 1 ms** | remember / query / compress are µs-scale |
| `ShellSession::new` | **~1.9 ms** | config · perms · cortex load · memory |
| `CortexMemory::load` | **~0.3 ms** | JSONL reload from `~/.lumenshell/cortex/` |
| Process oneshot (`-c`) | **~20–45 ms** | OS spawn + session + command |
| PHI / Ollama reply | **~5–6 s** | Model + GPU; **not** cortex |

**Takeaway:** the selective cortex organ is cheap. Interactive lag when the mind speaks is almost entirely **Ollama/PHI**, plus a small UI cascade — not memory I/O.

### In-process micro (release)

| Op | Median |
|----|-------:|
| `ShellSession::new` | 1.929 ms |
| `CortexMemory::load` | 310.5 µs |
| `cortex.remember` (append) | 0.8 µs\* |
| `cortex.compress_for_prompt(8)` | 3.0 µs |
| `cortex.query` | 1.9 µs |
| Reject error / code dump | 0.1–0.3 µs |

\*Windows page cache; write is append-only JSONL (no balloon).

### Reproduce

```bat
powershell -File scripts\bench.ps1
cargo test --release --test bench_micro -- --nocapture
```

Raw numbers: [`benchmarks/results.json`](benchmarks/results.json).

---

## Roadmap

| | |
|--|--|
| **Now** | Fluid Enter UX · brand prompt · living mesh · snapshot/revert · memory/ctx |
| **Next** | Smoother structured pipelines · script files · richer recipes |
| **Later** | Sandbox profiles · package distribution · optional remote mesh |

---

## License

MIT — evolve freely.

---

<p align="center">
  <em>Not more shell. More light.</em><br/>
  <code>✦ Lumen ▸</code>
</p>
