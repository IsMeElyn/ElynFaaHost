#!/usr/bin/env bash
set -Eeuo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib/common.sh
source "$SCRIPT_DIR/lib/common.sh"

dry_run=0
case "${1:-}" in
  --help|-h)
    printf 'Usage: bash scripts/install.sh [--dry-run]\n\nRuns read-only host checks. Installation and system changes are not implemented yet.\n'
    exit 0
    ;;
  --dry-run) dry_run=1 ;;
  "") ;;
  *) eh_error "Unknown option: $1"; exit 2 ;;
esac

if (( EUID != 0 )); then
  eh_warn "Not running as root. This read-only preview can continue; any future installation step will require explicit privilege handling."
fi

eh_info "ElynFaaHost installer — diagnostic preview"
eh_info "No packages, files, services, or firewall rules will be changed."
# shellcheck source=scripts/lib/detect-os.sh
source "$SCRIPT_DIR/lib/detect-os.sh"
# shellcheck source=scripts/lib/dependencies.sh
source "$SCRIPT_DIR/lib/dependencies.sh"

if (( dry_run )); then
  eh_info "Dry run complete. This milestone does not install or configure ElynFaaHost."
else
  eh_info "Checks complete. Pass --dry-run to make the read-only behavior explicit."
fi
