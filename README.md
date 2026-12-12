# Application template

This repository starts without an application, approved baselines, or
configured application checks. Install mise 2026.12.6, then run
`mise install`. Configure `mise.toml` for the actual application:

- `app-lint`: required application lint.
- `app-build`: required build or type checks.
- `app-acceptance`: run all required acceptance tests and fail for skipped,
  expected-failure, undiscovered, or failing required tests.
- `app-architecture`: required architecture fitness and boundary checks.

Each task initially fails. Replace it with real commands and add any other
mandatory tests and tool pins. When a category does not apply, write the
exception in the `AGENTS.md` "Ratified exceptions" line with the human's
approval; a successful no-op is not a check. Run
`mise run verify` (or `mise run check`) locally and in CI. `/skill:scaffold`
walks through this with gates.

`mise run artifacts` runs offline Markdown lint, schema checks and GitHub Actions validation,
but is not complete application verification. Configure the project's actual
specification, design, protected paths and verification baselines before
implementation. See `AGENTS.md` for authority and review rules. Record
command results against the exact tested revision, and review CI's tested
merge candidate separately from the locally reviewed PR head.

## Configure with Pi

Run `/skill:scaffold` (`.pi/skills/scaffold/`) once to set up the repository, then `/skill:develop` for each task. The template also includes the `develop` coordinator skill, roles, review workflow and strict-dispatch `subagents.json` under `.pi/`; project settings there override your global pi-subagents settings. To use review delegation, install a compatible `@tintinweb/pi-subagents` extension in an authorized Pi profile and verify the effective role and model settings; the template does not change your live Pi configuration. See the skills for the baseline and review procedures. Running an agent or passing CI does not replace human approval.
