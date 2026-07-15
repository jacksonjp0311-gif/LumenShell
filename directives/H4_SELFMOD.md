# H4 — Governed self-modification

**Status:** live (v0.9.2)  
**Not AGI** — Lumen can propose/apply patches to itself only under hard gates.

## Constitution

```text
constitution              # show binding rules
align constitution        # same via nexus
```

File: `.lumen/constitution.md` (seeded automatically). Injected into Nexus doctrine.

## Selfmod

```text
selfmod propose <change>     # snap + scout + dual critic (no forge)
selfmod apply <change>       # snap → forge (ask) → cargo check → critic → revert if fail
selfmod apply --yolo <chg>   # auto tool approve; still reverts on check/critic fail
selfmod list
```

### Hard gates

1. Snapshot required  
2. Critic before (and after)  
3. `cargo check` after apply  
4. **Auto-revert** if check fails or critic fails  
5. Refuses proposals that target permissions / secret theft / constitution power-grab  

## Quest + H4

```text
quest cycle --dual              # dual critic (default on)
quest cycle --smith --yolo      # allow forge in experiment
```

## Doctrine

Humans remain authority. Constitution cannot be weakened by the agent to gain power.
