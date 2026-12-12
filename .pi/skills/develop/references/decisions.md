# Decisions

Goal: route every normative or reserved choice to the person who owns it,
with enough context to answer in one reply.

## When this applies

- A review returns `needs_decision`, or a finding needs a choice about
  required behavior.
- The specification is ambiguous, approved artifacts conflict, or a
  ratified requirement cannot be met.
- A reserved decision comes up: behavior the task did not authorize, a breaking
  interface, a destructive migration, a security or privacy policy change, a
  significant cost, or any item `AGENTS.md` reserves.

Delegated authority to ratify baselines does not cover these. Answer a
question yourself only when the human already answered that specific question,
or `AGENTS.md` states a standing policy that covers it; cite which.

## Steps

1. Check existing approved sources first. If they settle it, record the source
   and continue.

2. Add a record to the manifest `decisions`:

   ```json
   {
     "id": "DEC-001",
     "status": "pending",
     "question": "What happens when retries are exhausted?",
     "options": ["Dead-letter queue", "Manual recovery"],
     "recommendation": "Dead-letter queue",
     "reason": "Predictable resource use and operator recovery",
     "blocking": true,
     "affects": ["REQ-014"],
     "authority": "human"
   }
   ```

3. Set `outcome` to `needs_decision`, then end your turn with: the question,
   context, each option with its consequences, your recommendation, the
   affected requirement and test IDs, whether it is reversible, and what it
   blocks. Ask one question per turn; when two are inseparable, ask them
   together and say so. Silence is not an answer.

4. If the decision must survive this session and the human authorizes it,
   record it as a GitHub issue comment.

## After the answer

1. Record the answer, its scope and the approval reference; set the record's
   `status` to `approved` and `outcome` back to `in_progress`.
2. Update the specification or architecture, have `test-designer` update the
   affected tests, review the changed artifacts, and ratify the new baseline.
3. Mark evidence that depended on the old baseline as stale and rerun it.
