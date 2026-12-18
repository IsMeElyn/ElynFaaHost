# Quickstart

This is a developer preview, not a production panel.

1. Install stable Rust/Cargo and Node.js/npm.
2. Start the API from the repository root with `cargo run -p elynfaahost-panel`.
3. In another terminal, run `cd frontend && npm install && npm run dev`.
4. Open the Vite URL printed in the terminal. The API health route is `http://127.0.0.1:8080/api/v1/health`.

The frontend is a static shell and does not yet consume API data.
