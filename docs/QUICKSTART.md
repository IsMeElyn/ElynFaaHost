# Quickstart

This is a developer preview, not a production panel.

1. Install stable Rust/Cargo and Node.js/npm. If needed, load Rustup into the current shell with `source ~/.cargo/env`.
2. Start the API from the repository root with `cargo run -p elynfaahost-panel`.
3. In another terminal, run `cd frontend && npm install && npm run dev`.
4. Open the Vite URL printed in the terminal. The dashboard fetches the API health route through Vite's development proxy at `http://127.0.0.1:8080/api/v1/health`.

Server inventory and monitoring cards remain empty until later milestones.
