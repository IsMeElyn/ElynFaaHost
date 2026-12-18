#!/usr/bin/env bash

for command_name in bash curl tar gzip; do
  if command -v "$command_name" >/dev/null 2>&1; then
    eh_info "Dependency present: $command_name"
  else
    eh_warn "Dependency missing: $command_name (the installer currently does not install dependencies)."
  fi
done

if command -v docker >/dev/null 2>&1; then
  eh_info "Docker binary: present"
  if docker info >/dev/null 2>&1; then
    eh_info "Docker daemon: reachable"
  else
    eh_warn "Docker daemon: not reachable for this user. No Docker configuration will be changed."
  fi
else
  eh_info "Docker binary: absent (runtime setup is a later milestone)."
fi

project_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
available_kb="$(df -Pk "$project_root" 2>/dev/null | awk 'NR==2 {print $4}')"
if [[ "$available_kb" =~ ^[0-9]+$ ]]; then
  eh_info "Available disk: $((available_kb / 1024)) MiB"
else
  eh_warn "Could not determine available disk space."
fi

if [[ -r /proc/meminfo ]]; then
  memory_kb="$(awk '/MemAvailable:/ {print $2; exit}' /proc/meminfo)"
  if [[ "$memory_kb" =~ ^[0-9]+$ ]]; then
    eh_info "Available memory: $((memory_kb / 1024)) MiB"
  fi
fi
