# ADR 0008: Authenticated node lifecycle command queue

- **Status:** Accepted for the Phase 2 lifecycle slice
- **Context:** Operators need a panel-mediated way to request node-local container lifecycle actions without giving the panel Docker access or requiring an inbound connection to each node.
- **Decision:** The panel stores operator-enqueued `start`, `stop`, and `kill` actions. A node authenticates with its per-node bearer credential, leases at most one command for 60 seconds, executes it locally, then reports success or a sanitized failure. Expired leases may be retried. Repeated actions are handled idempotently by inspecting the container first. Revocation cancels queued and leased commands.
- **Alternatives considered:** Expose an inbound node API; let the panel access Docker; deliver one-way fire-and-forget actions without durable results.
- **Consequences:** Commands currently require the bootstrap secret to enqueue because user authentication/RBAC does not exist. They target existing container UUIDs; server records and creation flows remain future work. The queue is at-least-once, so operations must remain idempotent.
