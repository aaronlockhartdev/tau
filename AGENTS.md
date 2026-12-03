# Project instructions

Work runs through an issue loop: a spec with testable requirements, acceptance tests written from
it, an adversarial review of each, then implementation. `init` covers fresh clones and stack
adoption.

## Read first

- `mise run doctor` in a fresh clone, before anything else.
- `mise run` lists every command.
- `.agents/memories/` holds one file per subsystem. List it before touching a subsystem; read
  that file before changing it.
- `init` and `loop` are skills you use directly. `conventions-*` files load into subagents; keep
  them out of this session except `conventions-acceptance` while writing a spec, the one artifact
  the session writes itself.

## Layout

| Path | Contents | Loop changes it |
| --- | --- | --- |
| `.agents/agents/` | role definitions for subagents | no |
| `.agents/skills/` | conventions, loop procedures | no |
| `.agents/memories/` | subsystem contract, constraints, verify | yes, update-only |
| `.agents/work/<issue>-<slug>/` | artifacts for one work item | yes, deleted before merge |

## Rules

- Requirements are `R<n>`, and every one carries `Verify: test` or `Verify: manual`
  (`conventions-acceptance.md`).
