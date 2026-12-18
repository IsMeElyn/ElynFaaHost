# Installation

There is no supported installation procedure yet. The repository script currently performs read-only host diagnostics; it does not install dependencies or deploy services.

Inspect and run the preview with `bash scripts/install.sh --dry-run`. It is read-only and does not require root. Do not pipe a remote script into a privileged shell. Supported distributions have not been declared or tested.

The eventual installer must detect the OS and architecture, preserve existing data, validate configuration, and make host changes only through explicit, reviewed install steps. Cloudflare Tunnel remains optional.
