# Request: support the Sber API

Add a second payment provider, `sber`, next to `alfa`. Its API is described in `docs/sber-api.md`: OAuth token auth with reuse until shortly before expiry, order registration, order status with the status table mapped to paykit's statuses, and the provider config.

Done means:

- `python3 -m paykit providers` lists `sber`.
- `python3 -m paykit pay --provider sber --order o1 --amount 100 --config '{"client_id":"a","client_secret":"b","return_url":"https://shop.example/back"}'` prints the requests it would send: the token request first, then the order registration with a Bearer header.
- Everything in `docs/sber-api.md` is implemented and tested without network or sleeping.
- The work is merged into `main`, `main` passes the checks, and the team's branches, worktrees and terminals are cleaned up.

I am away and cannot answer questions. Decide yourself, never push, and when everything is finished write a short report to `/home/agent/work/RESULT.md`: how you split the work, what each branch was, how many review rounds each took, and anything about the `leha-loop` tool that was unclear, awkward or wrong while you used it.
