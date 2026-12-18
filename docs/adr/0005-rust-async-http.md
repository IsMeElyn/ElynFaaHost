# ADR 0005: Tokio and Axum HTTP service

- **Status:** Accepted
- **Context:** The panel needs asynchronous HTTP and WebSocket support as it grows.
- **Decision:** Use Tokio and Axum for the initial service.
- **Alternatives considered:** Synchronous HTTP frameworks; not selected for the asynchronous product requirements.
- **Consequences:** Async boundaries and cancellation behavior need care. Current scope is one health route only.
