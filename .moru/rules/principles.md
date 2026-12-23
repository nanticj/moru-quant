# Principles

Priorities, strictly in this order:

1. **Correctness and security.** Security issues are treated as correctness
   issues. Neither is traded for the lower priorities.
2. **Performance.** Measured against a recorded budget before it justifies
   complexity.
3. **Minimal external dependencies.** Ranks below security: where writing it
   ourselves would be *less* safe, a vetted crate is used instead.

**Simplicity** applies to every change: the least code that solves the
problem; no speculative features or abstractions.

Operating rules:

- **Strict at the boundary, lean inside.** External input (network, files,
  caller arguments) is parsed into validated types once, at the edge. Inside,
  invariants are trusted and not re-checked on the hot path.
- **Report errors.** Unexpected input, protocol violations, dropped data and
  lost precision are returned as errors or recorded as counted events, not
  handled by a silent fallback.
- **Bounded resources are correctness.** Every buffer, queue, cache and
  connection count, and every wait on the network or another process
  (connect, read, handshake), has an explicit bound and a documented policy
  for when the bound is reached.
- **Independent members.** *moru* crates in different repositories never
  depend on each other unless a design doc says so; glue that needs two of
  them belongs downstream.
