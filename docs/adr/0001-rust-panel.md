# ADR 0001: Rust panel backend

- **Status:** Accepted
- **Context:** The product requires low resource use, asynchronous I/O, and a maintainable API service.
- **Decision:** Use stable Rust, Tokio, and Axum for the panel.
- **Alternatives considered:** Other backend languages/frameworks; deferred to preserve the selected product stack.
- **Consequences:** Rust toolchain is required for development and builds. The current HTTP foundation uses Axum; no production feature set is implied.
