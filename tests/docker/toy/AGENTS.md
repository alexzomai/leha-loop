# paykit

A tiny payment-provider library, standard library only (Python 3.11+). No network in tests: every provider gets its HTTP transport injected.

- Checks, run before every commit: `python3 -m unittest discover -s tests -v`
- One provider per module in `paykit/providers/`, registered in `paykit/providers/__init__.py`.
- Amounts are integers in kopecks. No floats for money.
- Every public function has a test. Keep modules small.
- Commits: short imperative subject, no trailers.
