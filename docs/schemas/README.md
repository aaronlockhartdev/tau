# AASE record schemas

These Draft 2020-12 v1 schemas describe frontmatter data, workflow findings,
workflow output, and the starter run-manifest convention. The manifest schema
is a proposed local record shape, not a claim that the coordinator writes it.
Full Git IDs identify revisions; they do not prove that an object exists or
that approval or verification occurred. Partial failure reports may contain
malformed raw agent output, so the workflow schema intentionally preserves it.
A `complete` workflow status means deliberation finished, not acceptance.

`mise run artifacts` checks the schemas, valid examples and any local
`.aase/runs/*.json` against the manifest schema. To check a saved report, run:

```sh
check-jsonschema --schemafile docs/schemas/workflow-output.v1.schema.json path/to/report.json
```

The frontmatter schema describes a data model; the verification task does not extract or validate Markdown frontmatter against it. Rumdl checks Markdown structure and links, not cross-document ID uniqueness, typed references or dependency impact. Inspect those relationships and affected documents manually. The schemas do not authenticate approval, model identity, review or evidence, and workflow finding-ID accounting remains the workflow's responsibility.
