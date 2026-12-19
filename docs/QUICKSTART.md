# Quickstart

For a supported local evaluation install, prerequisites, admin setup, and the automated smoke test, follow [INSTALLATION.md](INSTALLATION.md).

Minimal manual start from the repository root:

```sh
export ELYNS_BOOTSTRAP_TOKEN="$(openssl rand -hex 32)"
cargo run -p elynfaahost-panel
```

Then in another terminal run `cd frontend && npm ci && npm run dev` and open Vite's local URL. The first login creates the administrator using the bootstrap token. For node enrollment and Docker-backed game servers, follow [NODE_SETUP.md](NODE_SETUP.md); the panel alone does not provide a container runtime.
