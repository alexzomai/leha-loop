# infra — infrastructure as code, CI/CD and deployment

## Boss
- An agent applies nothing to a real environment: workers prepare and plan, the user applies. Say so in every brief.
- Cut by resource group or pipeline stage, the smallest blast radius first.
- Ask for the plan or dry-run output in the report: that is what the user will read.
- Tell the user what a change costs, what it restarts or replaces, and how to roll it back.
- Secrets are named, never written: where they are stored and who can read them.

## Worker
- Validate and plan (format, lint, validate, a plan or dry run, a rendered template) and read the plan: anything destroyed or replaced must be intended.
- Never run apply, deploy, delete or another state-changing command against a real environment; never edit state by hand.
- Pin the versions of providers, images, actions and modules.
- Least privilege: no wildcard permissions, no public access the task did not ask for.
- A change should be safe to apply twice and safe to stop halfway.
- A pipeline change: run it locally or on a branch if the project allows it, and check the failing path, not only the green one.
- Write down the rollback: what to revert and in what order.

## Reviewer
- Read the plan, not only the diff: replacements, deletions, downtime.
- Secrets in the code, in variable defaults, in logs or in plan output.
- Open networks, public buckets, broad roles, disabled checks.
- Unpinned versions; third-party actions or images from unknown sources.
- Does the order of changes work for an environment that is live?
