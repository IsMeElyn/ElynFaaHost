#!/usr/bin/env bash

eh_info() { printf '[info] %s\n' "$*"; }
eh_warn() { printf '[warn] %s\n' "$*" >&2; }
eh_error() { printf '[error] %s\n' "$*" >&2; }
