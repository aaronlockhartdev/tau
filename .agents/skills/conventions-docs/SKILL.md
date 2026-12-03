---
name: conventions-docs
description: The per-subsystem documentation shape and what belongs in it. Preloaded into the
  documenter and pre-PR reviewer roles.
disable-model-invocation: true
---

# Documentation conventions

`.agents/memories/<subsystem>.md` documents one subsystem. One file per subsystem, named after
it; the H1 is the subsystem name. `rumdl` enforces the shape (`MD043`).

```markdown
# <subsystem>

## Contract
Signatures and behaviour callers may rely on.

## Constraints
Invariants, and the reason that rules options out.

## Verify
A command whose failure means the contract broke.
```

- Update these files; do not rewrite them. A diff small enough to review is the difference
  between a doc that survives and one that gets ignored.
- Link to a fact instead of restating it. A restated fact is the one that goes stale.
- `## Constraints` holds the reasoning. "X was chosen" helps nobody extending it; "Y is
  disallowed because Z" is what stops the next change undoing a decision.
- `## Verify` holds commands, not prose. The next agent needs a cheap way to learn it broke the
  file it just read.
- Present tense only. `MD061` rejects terms like `previously`, `no longer`, `was used to` —
  describe the current state, and delete sentences about earlier eras rather than rewording them.
- Write nothing that a linter already proves (`MD013`, `MD043`, `MD061`). A rule that duplicates
  a linter becomes a second copy that eventually disagrees.
- No `## Purpose` or `## Overview`. If a subsystem needs a summary to be understood, it is
  usually two subsystems.
