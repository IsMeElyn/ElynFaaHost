ElynFaaHost — Master Engineering Specification

1. Project Identity

Project name: ElynFaaHost
Project type: Game Server Management Platform
Inspiration: Pterodactyl
Primary backend language: Rust
Frontend: Svelte + TypeScript
Primary deployment: Linux
Primary runtime: Docker
Design philosophy: Lightweight, portable, secure, minimal, observability-oriented.

Mission

Build ElynFaaHost, a lightweight, modern, extensible alternative to Pterodactyl.

The platform must provide centralized management of game servers, isolated workloads, real-time console access, resource monitoring, file management, backups, scheduling, and multi-node administration.

Prioritize:

1. Performance and low resource consumption.
2. Security and workload isolation.
3. Maintainable architecture.
4. Portable deployment.
5. Excellent advanced-user experience.
6. Efficient development with minimal unnecessary complexity.

Do not blindly replicate Pterodactyl's internal architecture. Implement equivalent functionality using a cleaner architecture where appropriate.

---

2. Agent Operating Instructions — IMPORTANT

Development must be optimized for agent execution speed and token efficiency.

Mandatory rules

- Inspect the existing repository before modifying anything.
- Reuse existing implementations when they are correct.
- Do not rewrite working code without a concrete reason.
- Do not generate unnecessary documentation or repetitive explanations.
- Do not repeatedly explain the project requirements.
- Avoid unnecessary abstractions and overengineering.
- Do not implement all features in one massive operation.
- Work in small, independently testable milestones.
- Prefer straightforward, production-quality implementations.
- Do not introduce dependencies without a clear technical justification.
- Keep the dependency tree reasonably small.
- Never create placeholder implementations that pretend to be functional.
- Never claim a feature is complete without testing it.
- Do not silently ignore errors.
- Do not use unsafe Rust unless necessary and explicitly justified.
- Keep frontend and backend responsibilities separated.
- Never expose Docker socket access to the frontend or public API.
- Do not run game server processes as root unnecessarily.

Token efficiency protocol

For every development task:

1. Inspect only relevant files.
2. Identify the minimum required changes.
3. Implement the changes.
4. Run relevant tests and checks.
5. Fix errors introduced by the changes.
6. Report a concise summary.

Do not repeatedly print entire files or large directory trees.

Do not regenerate files that have not changed.

Prefer targeted edits over rewriting entire modules.

If the task is too large, divide it into smaller tasks and finish the current task before moving forward.

Maintain a concise "PROJECT_STATUS.md" containing:

- Completed milestones.
- Current implementation status.
- Known bugs.
- Next development task.
- Important architecture decisions.

Update this file only when meaningful progress occurs.

When starting a new session, inspect "PROJECT_STATUS.md" and the relevant source files instead of asking the user to repeat project requirements.

Development priority

A working, tested implementation is more important than generating a large amount of code.

Never sacrifice correctness or security just to reduce token usage.

---

3. Technology Stack

Backend

- Rust stable.
- Tokio asynchronous runtime.
- Axum HTTP framework.
- SQLx database access.
- Serde serialization.
- Tracing for structured logging.
- WebSocket for real-time communication.
- Argon2id for password hashing.
- UUID for resource identifiers.

Frontend

- Svelte.
- TypeScript.
- Tailwind CSS.
- Lucide icons.
- xterm.js for terminal rendering.
- uPlot for lightweight monitoring graphs.

Avoid unnecessary frontend dependencies.

Database

Initial deployment:

- SQLite.

Larger deployments:

- PostgreSQL.

Use SQLx migrations.

Do not couple business logic to SQLite-specific functionality.

Runtime

Initial:

- Docker Engine.

Future-compatible:

- Podman.
- Native process execution.

Create a runtime abstraction so the rest of the system does not directly depend on Docker-specific APIs.

---

4. System Architecture

Separate the platform into three main components.

A. Central Panel

Responsibilities:

- Web interface.
- Authentication.
- User management.
- Server management.
- Node management.
- API.
- Database.
- Authorization.
- Event coordination.

The central panel must not directly control Docker containers.

B. Node Daemon

A single Rust daemon runs on each node.

Responsibilities:

- Communicate with the central panel.
- Manage game server lifecycle.
- Manage runtime operations.
- Collect resource metrics.
- Stream console output.
- Handle file operations.
- Enforce resource limits.
- Manage backups.
- Report node health.

One daemon must manage multiple game servers.

Do not create one daemon per game server.

C. Runtime Layer

Create a runtime abstraction with a consistent interface.

Initial implementation:

- Docker.

Future implementations:

- Podman.
- Native process execution.

The first implementation must prioritize Docker. Do not waste development time implementing every runtime simultaneously.

Workload isolation

Use one container per game server.

Each container must have:

- Its own process namespace.
- Appropriate filesystem isolation.
- Network isolation.
- Configurable CPU limits.
- Configurable memory limits.
- Configurable storage limits where supported.
- Independent lifecycle.
- Independent logging.

Containers must share the host kernel.

Do not create a separate Docker Engine for every game server.

A single Docker Engine per node manages all game server containers.

Use shared image layers and image caching to reduce duplicated storage.

---

5. Core Features

5.1 Dashboard

Display:

- Total servers.
- Running servers.
- Stopped servers.
- Node availability.
- CPU usage.
- RAM usage.
- Disk usage.
- Network throughput.
- Recent events.
- System health.

Use compact information cards and charts.

5.2 Server Management

Support:

- Create server.
- Start.
- Stop.
- Restart.
- Kill.
- Delete.
- Reinstall.
- Suspend and unsuspend.
- Rename.
- Resource configuration.

Server states must be explicit:

- Installing.
- Starting.
- Running.
- Stopping.
- Offline.
- Restarting.
- Error.

Prevent invalid lifecycle transitions.

5.3 Live Console

Use WebSocket communication.

Features:

- Live stdout and stderr.
- ANSI color support.
- Command execution.
- Auto-scroll.
- Pause scrolling.
- Search logs.
- Clear console display.
- Connection status.
- Bounded in-memory output buffer.

Avoid unbounded memory growth.

Do not store every console event permanently unless configured.

5.4 File Manager

Support:

- Browse directories.
- Create files.
- Create directories.
- Edit text files.
- Upload.
- Download.
- Rename.
- Move.
- Copy.
- Delete.
- Archive and extract.

Security requirements:

- Prevent path traversal.
- Validate file operations.
- Restrict operations to the assigned server directory.
- Avoid following unsafe symbolic links.
- Apply upload limits.

5.5 Startup Configuration

Support:

- Startup command.
- Environment variables.
- Server-specific configuration.
- Docker image selection.
- Installation scripts.
- Configurable working directory.

Never allow arbitrary privileged host commands through ordinary startup configuration.

5.6 Resource Management

Support configurable:

- CPU quota.
- Memory limit.
- Disk quota where supported.
- Process limits.
- Network configuration.

Use Linux cgroups v2 where available.

Resource usage must be collected from reliable host/runtime sources.

5.7 Monitoring

Collect:

- CPU usage.
- Memory usage.
- Disk usage.
- Disk I/O.
- Network RX/TX.
- Uptime.
- Process status.
- Container status.
- Node health.

Provide time ranges:

- 1 minute.
- 5 minutes.
- 1 hour.
- 6 hours.
- 24 hours.
- 7 days.

Use configurable sampling intervals.

Avoid aggressive polling.

Use bounded retention and configurable metric storage.

5.8 Backup Management

Support:

- Create backup.
- Restore backup.
- Delete backup.
- Backup retention.
- Backup status.
- Backup size.
- Progress reporting.

Design backup operations to avoid unnecessary memory usage.

Prefer streaming and filesystem-based operations where appropriate.

5.9 Scheduler

Support scheduled tasks:

- Restart.
- Stop.
- Start.
- Backup.
- Send console command.

Use persistent scheduling so tasks survive process restarts.

5.10 User Management

Implement:

- User authentication.
- User creation.
- Password changes.
- Role-based access control.
- Server ownership.
- Subusers.
- Server-specific permissions.
- Session management.

Never trust frontend authorization.

All sensitive authorization must be enforced by the backend.

5.11 Node Management

Support:

- Node registration.
- Node authentication.
- Node health.
- Node resource information.
- Node server allocation.
- Node connectivity.
- Node configuration.
- Node maintenance status.

A single panel must be able to manage multiple nodes.

5.12 Eggs / Server Templates

Implement a template system inspired by Pterodactyl Eggs.

Support:

- Template metadata.
- Docker image.
- Installation configuration.
- Startup command.
- Environment variables.
- Default resource requirements.
- Supported game versions.

Templates should be importable/exportable through a documented format.

Do not hardcode individual game server implementations into the core backend.

5.13 Network and Port Allocation

Support:

- Port allocation.
- Server-specific port assignment.
- Port conflict prevention.
- Configurable bind addresses.
- Network isolation.

Do not assume that HTTP reverse proxies or Cloudflare Tunnel automatically support arbitrary game TCP/UDP traffic.

Game traffic must have its own networking strategy.

5.14 Database Management

Provide optional per-server database provisioning where required.

Support secure credentials and restricted database access.

Do not require a database server for every game server.

5.15 Audit Logs

Record important events:

- Authentication.
- Server lifecycle operations.
- File operations.
- Configuration changes.
- User permission changes.
- Node registration.
- Backup operations.

Do not log passwords, secrets, or access tokens.

5.16 API

Provide documented REST endpoints.

Support:

- Authentication.
- Server operations.
- User management.
- Node management.
- Backup operations.
- Monitoring.
- Permissions.

Use versioned API routes.

Provide scoped API tokens.

---

6. UI/UX Specification

Design identity

ElynFaaHost must use a true dark / OLED-black interface.

This is a strict design requirement.

Do not substitute a conventional gray-based dark theme.

Color tokens

Main background:
"#000000"

Primary surface:
"#090909"

Elevated surface:
"#151515"

Hover surface:
"#1C1C1C"

Borders:
"#252525"

Primary text:
"#FFFFFF"

Secondary text:
"#A0A0A0"

Muted text:
"#686868"

Accent:
"#5798FF"

Success:
"#36C991"

Warning:
"#E9AD48"

Critical:
"#EF6262"

Visual principles

- Minimalist.
- High information density.
- Low visual noise.
- Technical and professional.
- Consistent spacing.
- Subtle borders.
- Restrained status colors.
- No unnecessary gradients.
- No excessive glassmorphism.
- No decorative shadows.
- No oversized empty cards.

Typography

Use:

- Inter for general interface.
- JetBrains Mono for terminal output, technical values, and code.

Navigation

Admin navigation:

- Overview.
- Servers.
- Nodes.
- Users & Permissions.
- Monitoring.
- Backups.
- Schedules.
- Audit Logs.
- Settings.

Per-server navigation:

- Overview.
- Console.
- Files.
- Startup.
- Network.
- Backups.
- Schedules.
- Subusers.
- Activity.

Dashboard

Prioritize:

- Active server count.
- CPU usage.
- Memory usage.
- Network throughput.
- Node health.
- Recent events.
- Monitoring graphs.

Command palette

Implement Ctrl+K command palette.

Allow quick access to:

- Servers.
- Nodes.
- Settings.
- Server actions.
- Navigation.

Responsive behavior

Desktop is the primary target.

Mobile must remain functional for essential server management and monitoring.

UI quality

Every interactive element must have:

- Loading state.
- Error state.
- Success feedback.
- Disabled state where appropriate.
- Clear confirmation for destructive actions.

Avoid fake interactions and decorative buttons without functionality.

---

7. Security Requirements

Security is a first-class requirement.

Implement:

- Password hashing with Argon2id.
- Secure session handling.
- CSRF protection where applicable.
- Input validation.
- Authorization checks.
- Rate limiting.
- Secure secret storage.
- TLS-compatible communication.
- Node authentication.
- Audit logging.
- Path traversal prevention.
- Container isolation.
- Resource restrictions.

Docker security

- Never expose the Docker socket publicly.
- Only the node daemon should access the runtime.
- Avoid privileged containers.
- Avoid host PID namespace sharing by default.
- Avoid unnecessary host filesystem mounts.
- Drop unnecessary Linux capabilities.
- Apply seccomp restrictions where practical.
- Run workloads with restricted permissions.
- Never execute user-controlled installation scripts as host root without an explicit, isolated execution design.

Document any unavoidable security trade-offs.

---

8. Portability and Deployment

Support:

- Standard Linux installation.
- Headless Linux deployment.
- Minimal server environments.
- Portable installation directories where practical.
- Configuration through environment variables and configuration files.
- SQLite-based standalone deployment.
- PostgreSQL-based larger deployment.

Keep panel and node daemon independently deployable.

Provide:

- Installation instructions.
- Upgrade instructions.
- Backup and restore instructions.
- Configuration examples.
- Service management through systemd.
- Health checks.

Avoid requiring Kubernetes.

Docker should be the default container runtime, not a mandatory dependency of every panel component.

HTTPS

Support deployment behind a reverse proxy.

Document compatibility with:

- Caddy.
- Nginx.
- Cloudflare Tunnel.

Cloudflare Tunnel must be optional.

Do not make Cloudflare a mandatory dependency.

Remember that ordinary HTTP tunnel configuration does not automatically provide arbitrary game TCP/UDP connectivity.

---

9. Performance Requirements

Optimize for:

- Low idle RAM consumption.
- Low CPU usage.
- Efficient asynchronous I/O.
- Bounded memory buffers.
- Efficient database queries.
- Minimal dependency overhead.
- Efficient metrics collection.
- Efficient WebSocket communication.
- Shared container image layers.

Do not invent performance benchmarks.

Measure actual resource consumption and document the test environment.

Avoid:

- Excessive background tasks.
- Aggressive polling.
- Unbounded log buffers.
- Unnecessary database queries.
- Duplicate monitoring collectors.
- Repeated container image downloads.

---

10. Repository Organization

Use a clean workspace structure.

Suggested initial layout:

elynfaahost/
├── apps/
│   └── panel/
├── crates/
│   ├── api/
│   ├── core/
│   ├── database/
│   ├── common/
│   └── node-daemon/
├── frontend/
├── migrations/
├── config/
├── deploy/
├── docs/
├── tests/
├── Cargo.toml
├── PROJECT_STATUS.md
└── README.md

Adjust the layout when there is a concrete reason.

Do not create empty crates or modules simply to match this example.

Keep code modular and avoid circular dependencies.

---

11. Development Milestones

Implement in this order.

Phase 1 — Foundation

- Repository initialization.
- Rust workspace.
- Frontend initialization.
- Database connection.
- Configuration system.
- Logging.
- Error handling.
- Health endpoint.
- Initial dark UI shell.

Phase 2 — Runtime

- Node daemon.
- Runtime abstraction.
- Docker integration.
- Container creation.
- Container lifecycle.
- Resource limits.
- Basic node registration.

Phase 3 — Server Management

- Server creation.
- Server listing.
- Start/stop/restart.
- Server detail page.
- Startup configuration.
- Live console.

Phase 4 — Files and Monitoring

- File manager.
- Upload/download.
- Resource collector.
- Monitoring graphs.
- Node health.
- Event streaming.

Phase 5 — Security

- Authentication.
- RBAC.
- Server permissions.
- Node authentication.
- Audit logs.
- Security hardening.

Phase 6 — Advanced Features

- Backups.
- Restore.
- Scheduler.
- Eggs.
- Network allocations.
- Database management.
- API tokens.

Phase 7 — Production Readiness

- Multi-node management.
- Portable deployment.
- Installation scripts.
- Upgrade procedures.
- Documentation.
- Integration tests.
- Performance profiling.
- Security review.

Do not start the next major phase until the current phase has a working and tested implementation.

---

12. Testing Requirements

Use appropriate tests for:

- Runtime operations.
- Server lifecycle.
- Authentication.
- Permissions.
- Database migrations.
- API endpoints.
- File security.
- Resource limits.
- WebSocket communication.
- Backup and restore.

Include integration tests where practical.

Test destructive operations carefully.

Do not claim production readiness based only on successful compilation.

---

13. Definition of Done

A feature is complete only when:

1. Its backend implementation works.
2. Its UI is connected to the actual backend.
3. Error handling exists.
4. Security checks are implemented.
5. Relevant tests pass.
6. Documentation is updated when necessary.

Do not mark placeholder features as complete.

---

14. Initial Agent Task

Begin with Phase 1 only.

First:

1. Inspect the repository.
2. Identify existing code and tooling.
3. Propose the smallest practical implementation plan.
4. Initialize the Rust workspace and frontend.
5. Implement the basic configuration and database foundation.
6. Implement a working health endpoint.
7. Build the initial OLED-black UI shell.
8. Run checks and tests.
9. Update PROJECT_STATUS.md.

Do not implement Docker integration, game server management, or advanced features during this initial task.

At completion, report:

- What was created.
- Important files.
- Commands to run.
- Tests performed.
- Known issues.
- Next recommended task.

Final instruction: Build ElynFaaHost as a real, maintainable software product. Optimize for correctness, performance, security, and agent efficiency. Prefer a small working implementation over a large unfinished codebase.

ElynFaaHost — Installation, Deployment & Documentation Specification

15. Installation Philosophy

ElynFaaHost must be extremely easy to install, configure, maintain, upgrade, and uninstall.

The user should not need to manually:

- Install Rust.
- Compile Rust binaries.
- Configure database connections.
- Manually create systemd services.
- Configure Docker networking.
- Manually configure reverse proxies.
- Understand Cloudflare Tunnel internals.
- Create directory structures.
- Configure permissions manually.

The installer must automate these tasks wherever safely possible.

Primary installation method:
Bash installer.

Target environment:

- Headless Linux servers.
- Homelabs.
- VPS.
- Dedicated servers.
- Minimal Linux installations.

The installation system must be modular, idempotent, and maintainable.

Do not implement installation as one enormous Bash script containing every operation.

Use separate scripts or reusable functions for major installation tasks.

---

16. Installation Commands

Provide a simple installation experience.

Desired user experience:

curl -fsSL https://INSTALLATION-DOMAIN/install.sh | sudo bash

The URL above is a placeholder. Never invent or publish a fake installation domain.

Prefer downloading and inspecting the installer before executing it. Document both installation methods.

Also support:

sudo bash install.sh

Provide a non-interactive installation mode:

sudo bash install.sh --non-interactive

Provide installation options:

sudo bash install.sh --panel
sudo bash install.sh --node
sudo bash install.sh --all-in-one

These modes must be implemented only when their behavior is properly defined.

Installation profiles

1. Panel only.
2. Node only.
3. All-in-one installation.
4. Portable installation.

All-in-one should be suitable for small homelabs and initial evaluation.

Panel-only and node-only should support separate machines.

---

17. Bash Installer Requirements

Create a maintainable installer architecture.

Suggested structure:

scripts/
├── install.sh
├── uninstall.sh
├── upgrade.sh
├── backup.sh
├── restore.sh
├── doctor.sh
├── lib/
│   ├── common.sh
│   ├── detect-os.sh
│   ├── dependencies.sh
│   ├── docker.sh
│   ├── database.sh
│   ├── panel.sh
│   ├── node.sh
│   ├── cloudflared.sh
│   ├── systemd.sh
│   └── firewall.sh
└── tests/

This is a suggested structure. Keep it simple and avoid unnecessary script fragmentation.

Mandatory installer behavior

- Detect Linux distribution.
- Detect architecture.
- Detect systemd availability.
- Detect existing installations.
- Detect existing Docker installations.
- Check disk space.
- Check available memory.
- Check network connectivity where needed.
- Check required permissions.
- Display clear installation progress.
- Display errors with actionable explanations.
- Validate configuration before starting services.
- Avoid overwriting existing user data.
- Support rerunning the installer safely.

Distribution support

Start with explicitly tested distributions.

Potential targets:

- Debian.
- Ubuntu.
- Fedora.
- Other compatible distributions where dependencies permit.

Do not claim compatibility with a distribution that has not been tested.

Use the appropriate package manager and installation method.

Never assume every Linux distribution uses APT.

Installation safety

- Use strict Bash error handling.
- Quote variables correctly.
- Validate user inputs.
- Avoid unsafe "eval".
- Avoid destructive wildcard operations.
- Never silently overwrite configuration files.
- Preserve existing data during upgrades.
- Validate downloaded artifacts.
- Use checksums and signatures when available.
- Avoid downloading executable binaries from untrusted sources.
- Do not execute remote scripts without appropriate integrity and trust considerations.

Support an installation preview or dry-run mode where practical.

Use clear prompts before destructive operations.

---

18. Dependency Management

Automatically check and install required dependencies.

Potential dependencies:

- Docker Engine.
- Required system libraries.
- SQLite or PostgreSQL, depending on configuration.
- curl.
- ca-certificates.
- tar.
- gzip.
- systemd where available.

Do not install unnecessary dependencies.

Docker

Docker is the default game server runtime.

The installer must:

- Detect whether Docker is already installed.
- Reuse an existing compatible installation.
- Install Docker when required and explicitly permitted.
- Configure the Docker service.
- Verify Docker daemon availability.
- Verify container execution.
- Explain required permissions.

Do not automatically expose Docker TCP APIs.

Do not add ordinary users to the Docker group without explaining that Docker group membership effectively grants root-equivalent privileges.

Never create a separate Docker Engine for every game server.

---

19. Cloudflare Tunnel Integration

Cloudflare Tunnel must be an optional installation feature.

Provide an installation wizard with these choices:

1. No external HTTPS integration.
2. Existing reverse proxy.
3. Cloudflare Tunnel.
4. Custom HTTPS configuration.

Cloudflared integration

When selected:

- Detect existing cloudflared installation.
- Install cloudflared using a trusted official distribution method.
- Verify the binary.
- Support authenticated tunnel configuration.
- Support existing tunnel credentials or tokens.
- Configure a systemd service when available.
- Verify tunnel service status.
- Explain DNS and hostname configuration.
- Provide troubleshooting instructions.

Never ask the user to paste secrets into logs or documentation.

Never commit Cloudflare credentials, tunnel tokens, private keys, or certificate files into Git.

Never print secrets in terminal output.

Use secure file permissions for credentials.

Cloudflare setup modes

Support:

A. Existing tunnel token.

B. Existing named tunnel and credentials.

C. Manual Cloudflare setup.

Do not assume the installer can automatically create DNS records or Cloudflare resources without appropriate API credentials and authorization.

Make limitations clear.

Networking limitations

Cloudflare Tunnel HTTP/HTTPS access does not automatically support arbitrary game server TCP/UDP traffic.

Clearly document that:

- Panel access and game server traffic are separate concerns.
- Game ports require an appropriate networking strategy.
- SFTP and other non-HTTP protocols need their own connectivity configuration.
- A tunnel does not replace firewall configuration for all services.

Cloudflare must never be mandatory for local panel access.

---

20. HTTPS and Reverse Proxy

Support:

- Cloudflare Tunnel.
- Caddy.
- Nginx.
- User-managed reverse proxies.

Provide a secure default configuration.

Do not expose internal APIs or node management endpoints unnecessarily.

Document:

- Hostname setup.
- TLS requirements.
- Reverse proxy configuration.
- WebSocket proxy support.
- Trusted proxy configuration.
- Certificate renewal.
- Firewall requirements.

Never disable TLS verification as a convenience workaround.

---

21. Installation Wizard

Provide a clean, readable terminal-based installation experience.

Use a lightweight Bash interface.

Example:

  ElynFaaHost Installer

  Welcome to ElynFaaHost.

  Installation profile:
    [1] All-in-one
    [2] Panel only
    [3] Node only
    [4] Portable

  Runtime:
    [1] Docker
    [2] Existing Docker installation

  HTTPS:
    [1] Local access only
    [2] Cloudflare Tunnel
    [3] Existing reverse proxy
    [4] Configure later

  Installation directory:
    /opt/elynfaahost

  Confirm installation? [Y/n]

This is an example of the intended experience, not a requirement to reproduce the exact layout.

The installer must:

- Explain choices.
- Provide sensible defaults.
- Allow cancellation.
- Validate configuration.
- Avoid asking unnecessary questions.
- Support non-interactive configuration.

---

22. Service Management

Use systemd on supported Linux distributions.

Provide appropriate services for:

- ElynFaaHost Panel.
- ElynFaaHost Node Daemon.
- Optional Cloudflare Tunnel integration.

Services must:

- Start automatically when enabled.
- Restart after unexpected failures with sensible limits.
- Run with restricted permissions.
- Have appropriate filesystem access.
- Provide useful logs.
- Support graceful shutdown.

Do not run all components as root unnecessarily.

Provide simple management commands:

sudo systemctl status elynfaahost-panel
sudo systemctl restart elynfaahost-panel

sudo systemctl status elynfaahost-node
sudo systemctl restart elynfaahost-node

Actual service names must remain consistent throughout code and documentation.

---

23. Management CLI

Provide an ElynFaaHost management command.

Desired interface:

elynfaahost status
elynfaahost doctor
elynfaahost update
elynfaahost backup
elynfaahost restore
elynfaahost logs
elynfaahost config
elynfaahost uninstall

Use a single consistent CLI entry point.

Commands must provide useful error messages and help output.

Do not implement commands as fake wrappers that do not perform their advertised actions.

The CLI can invoke the appropriate management scripts or communicate with the panel/daemon.

Keep privileged operations restricted.

---

24. Backup, Upgrade and Uninstall

Backup

Provide:

- Database backup.
- Configuration backup.
- Application data backup.
- Node configuration backup.
- Optional server data backup.

Use consistent backup metadata.

Avoid storing secrets in publicly accessible locations.

Upgrade

The upgrade process must:

- Detect installed version.
- Check compatibility.
- Back up relevant data before migrations.
- Download verified releases.
- Apply database migrations.
- Restart services safely.
- Verify service health.
- Report failures clearly.

Never destroy user data when an upgrade fails.

Provide a documented rollback strategy where possible.

Uninstall

Provide:

- Application-only removal.
- Full removal.

Application-only removal must preserve user data and configuration.

Full removal must require explicit confirmation before deleting server data, databases, credentials, and other persistent files.

Never automatically delete Docker images or unrelated containers.

---

25. Portable Mode

Provide an optional portable deployment profile.

Goals:

- Minimal host modifications.
- Self-contained application directory.
- Configuration stored in the portable directory.
- SQLite support.
- Easy backup and migration.

Do not claim that portable mode makes Docker itself portable.

If Docker is required, clearly explain that Docker Engine remains a host-level dependency.

Explore a future native process runtime for environments where Docker is unavailable.

---

26. Documentation Is Mandatory

Documentation is a core product deliverable, not an optional task.

Every meaningful implementation must be documented.

The documentation must allow a completely new AI coding agent, developer, or maintainer to continue development without access to previous ChatGPT conversations.

The repository itself must be the source of truth.

Do not rely on:

- Chat history.
- Agent memory.
- Previous prompts.
- Uncommitted local knowledge.
- Undocumented assumptions.

Mandatory documentation structure

docs/
├── README.md
├── INSTALLATION.md
├── QUICKSTART.md
├── ARCHITECTURE.md
├── DEVELOPMENT.md
├── CONFIGURATION.md
├── SECURITY.md
├── NETWORKING.md
├── CLOUDFLARE_TUNNEL.md
├── DOCKER.md
├── NODE_SETUP.md
├── PANEL_SETUP.md
├── BACKUP_RESTORE.md
├── UPGRADING.md
├── TROUBLESHOOTING.md
├── API.md
├── DATABASE.md
├── TESTING.md
├── DEPLOYMENT.md
├── CONTRIBUTING.md
├── CHANGELOG.md
├── ROADMAP.md
├── HANDOVER.md
└── adr/

Documentation requirements

Document:

- What was implemented.
- Why it was implemented.
- How it works.
- Which files were modified.
- Dependencies added or removed.
- Configuration changes.
- Database migrations.
- Commands executed.
- Build and test results.
- Known limitations.
- Security implications.
- Recovery procedures.
- Next steps.

Documentation must reflect the actual implementation.

Never document planned functionality as already implemented.

Architecture Decision Records

Use ADR files for important decisions.

Example:

docs/adr/
├── 0001-rust-backend.md
├── 0002-docker-per-server.md
├── 0003-single-node-daemon.md
├── 0004-runtime-abstraction.md
├── 0005-sqlite-initial-database.md
└── 0006-oled-black-design.md

Each ADR should contain:

- Context.
- Decision.
- Alternatives considered.
- Consequences.
- Current status.

Do not create an ADR for trivial code changes.

---

27. AI Agent Handover Protocol

This section is mandatory.

Any AI coding agent working on ElynFaaHost must leave enough information for another agent to continue.

At the end of every meaningful development session, update:

PROJECT_STATUS.md

Must contain:

- Current project version or development stage.
- Completed features.
- In-progress features.
- Known bugs.
- Failed tests.
- Current blockers.
- Next recommended task.

HANDOVER.md

Must contain:

- Current architecture.
- Repository structure.
- Important implementation details.
- Current state of each major module.
- Important files.
- Build commands.
- Test commands.
- Run commands.
- Required environment variables.
- Database migration status.
- Known technical debt.
- Outstanding security concerns.
- Exact next steps.

CHANGELOG.md

Record user-visible and technical changes.

Use clear versioning where practical.

ADRs

Record important architecture decisions and their reasoning.

Development session completion report

Every agent must report:

1. What was changed.
2. Why it was changed.
3. Files created or modified.
4. Dependencies changed.
5. Commands executed.
6. Tests performed and their actual results.
7. Known issues.
8. Documentation updated.
9. Next recommended task.

Do not claim tests passed if they were not executed.

Do not hide failed tests.

If work is incomplete, explicitly document the remaining work.

New agent onboarding

A new agent must follow this procedure:

1. Read the root README.
2. Read PROJECT_STATUS.md.
3. Read HANDOVER.md.
4. Read ARCHITECTURE.md.
5. Read relevant ADRs.
6. Inspect the relevant source code.
7. Verify the actual repository state.
8. Continue from the next incomplete task.

The agent must not assume that previous documentation is perfectly accurate. Verify important details against the actual code.

If documentation and code disagree:

- Treat actual behavior as authoritative.
- Identify the discrepancy.
- Correct the documentation.
- Avoid destructive assumptions.

---

28. Documentation Quality Assurance

Documentation must be checked as part of development.

Use automated checks where practical:

- Broken relative links.
- Missing required documents.
- Invalid shell examples.
- Outdated commands.
- Missing configuration descriptions.
- Inconsistent service names.

Use:

- ShellCheck for Bash scripts.
- shfmt for formatting.
- Bats for Bash tests where appropriate.
- Rust tests and Clippy for Rust code.

All installer changes must receive relevant tests before being considered complete.

---

29. Additional Development Milestones

Extend the existing roadmap with these milestones:

Installation Milestone

- Bash installer.
- OS detection.
- Dependency management.
- Installation profiles.
- Systemd integration.
- Initial configuration wizard.

Deployment Milestone

- Docker setup.
- Panel setup.
- Node setup.
- HTTPS integration.
- Optional Cloudflare Tunnel.
- Reverse proxy documentation.

Maintenance Milestone

- Management CLI.
- Upgrade.
- Backup.
- Restore.
- Uninstall.
- Diagnostic command.

Documentation and Handover Milestone

- Complete installation documentation.
- Architecture documentation.
- ADRs.
- CHANGELOG.
- PROJECT_STATUS.
- HANDOVER.
- Agent onboarding procedure.

---

30. Updated Initial Agent Instructions

Begin by inspecting the repository.

Do not implement all application features immediately.

First create:

1. Repository structure.
2. Project specification.
3. PROJECT_STATUS.md.
4. HANDOVER.md.
5. ARCHITECTURE.md.
6. Initial ADRs for the major architecture decisions.
7. Documentation skeleton.
8. Bash installer design.
9. Initial frontend shell.
10. Basic Rust backend health endpoint.

Then implement the initial installer functionality with safe dependency detection and clear diagnostics.

Do not install Cloudflare Tunnel automatically unless the user explicitly selects it.

Do not attempt to configure external Cloudflare resources without authorization.

Keep the initial implementation small, testable, and documented.

Final rule: ElynFaaHost must remain understandable and maintainable even when the original coding agent is completely replaced. Documentation, reproducibility, and verified implementation are mandatory.

ElynFaaHost — SFTP, Subscription Expiration & API Specification

31. Native SFTP Support

SFTP merupakan fitur wajib, terpisah dari File Manager berbasis web.

Architecture

- Implementasikan SFTP melalui Node Daemon.
- SFTP hanya memberikan akses ke direktori server pelanggan yang bersangkutan.
- Jangan memberikan akses SSH host atau shell sistem operasi kepada pelanggan.
- Setiap server memiliki kredensial SFTP sendiri.
- Kredensial dapat dirotasi dan dicabut oleh administrator.
- Gunakan autentikasi yang aman dan enkripsi SSH.
- Batasi akses berdasarkan permission dan status server.
- SFTP harus tetap berfungsi tanpa mengekspos Docker socket.

SFTP Features

- Host, port, username, dan informasi koneksi.
- Generate, reset, dan revoke credentials.
- Upload dan download.
- Membuat, membaca, mengubah nama, dan menghapus file sesuai permission.
- Membuat dan menghapus direktori.
- Dukungan transfer file berukuran besar.
- Batas transfer dan koneksi yang dapat dikonfigurasi.
- Audit aktivitas SFTP.
- Isolasi direktori agar pelanggan tidak dapat mengakses file server lain atau host.

Sediakan dokumentasi konfigurasi untuk FileZilla, WinSCP, dan klien SFTP standar lainnya.

32. Subscription Expiration Management

ElynFaaHost harus memiliki sistem pengelolaan masa aktif server, bukan sistem pembayaran penuh.

Philosophy

- Tidak ada saldo pelanggan.
- Tidak ada wallet.
- Tidak ada invoice atau tagihan internal.
- Tidak ada payment gateway.
- Tidak ada pemrosesan pembayaran.
- Pembayaran dan konfirmasi perpanjangan dilakukan secara eksternal.
- ElynFaaHost hanya menyimpan tanggal kedaluwarsa, status subscription, dan riwayat perubahan.

Masa aktif berlaku pada server, bukan pada akun pengguna.

Subscription Data

Setiap server dapat memiliki:

- "created_at"
- "expires_at"
- "expired_at"
- "grace_period_days"
- "deletion_scheduled_at"
- "subscription_status"
- "renewed_at"
- "renewed_by"

Status yang didukung:

- "active"
- "expiring_soon"
- "expired"
- "grace_period"
- "suspended"
- "pending_deletion"
- "deleted"

Status harus ditentukan berdasarkan waktu dan kebijakan subscription, bukan hanya perubahan manual dari frontend.

Expiration Timeline

Waktu| Tindakan
H-7| Kirim peringatan masa aktif akan berakhir.
H-3| Kirim peringatan kedua.
H-1| Kirim peringatan terakhir.
H+0| Tandai server sebagai "expired".
Setelah grace period| Hentikan server dan terapkan pembatasan akses pelanggan.
H+0 sampai sebelum H+5| Administrator masih dapat memperpanjang server.
H+5| Hapus server beserta seluruh data server secara permanen.

Semua jadwal harus menggunakan timezone yang konsisten, menyimpan timestamp dalam UTC, dan menampilkan waktu sesuai timezone pengguna.

Grace period harus configurable per server atau melalui konfigurasi global. Nilainya tidak boleh melewati batas penghapusan H+5. Administrator dapat mengubah kebijakan tersebut.

Expiration Notifications

Sistem harus mendukung notifikasi:

- H-7.
- H-3.
- H-1.
- H+0.
- Saat server disuspend.
- Sebelum penghapusan permanen.

Sediakan notification provider abstraction agar nantinya dapat diintegrasikan dengan:

- Email.
- Webhook.
- Telegram bot.
- Sistem notifikasi eksternal lainnya.

Notifikasi harus idempotent. Restart service atau menjalankan scheduler berulang tidak boleh mengirim notifikasi yang sama berkali-kali.

Server Suspension Behavior

Penting: yang disuspend adalah layanan/panel untuk server terkait, bukan akun pengguna.

Ketika server masuk status "suspended":

- Akun pelanggan tetap aktif.
- Pelanggan tetap bisa login ke panel.
- Pelanggan tetap dapat mengakses server lain yang masih aktif dan diizinkan.
- Pelanggan tetap dapat menggunakan fitur akun lainnya.
- Pelanggan tidak dapat menghidupkan server yang disuspend.
- Pelanggan tidak dapat melakukan restart atau start.
- Server harus dihentikan sepenuhnya oleh Node Daemon.
- Pelanggan tidak boleh bisa melewati pembatasan melalui API, WebSocket, console, atau SFTP.
- Pembatasan harus ditegakkan di backend, bukan hanya menyembunyikan tombol di frontend.

Administrator tetap memiliki akses penuh untuk melakukan tindakan administratif, termasuk memperpanjang subscription dan memulihkan server.

Data Retention

Ketika server dihentikan karena kedaluwarsa:

- Data server tetap disimpan selama masa retensi.
- Jangan menghapus direktori server ketika melakukan suspension.
- Jangan menghapus database server atau backup yang terkait secara otomatis pada tahap suspension.
- Pastikan data tidak berubah atau rusak hanya karena proses penghentian.

Administrator Renewal

Administrator dapat memperpanjang server sejak H+0 sampai sebelum proses penghapusan permanen pada H+5.

Fitur administrator:

- Mengubah "expires_at".
- Memilih durasi perpanjangan.
- Mengaktifkan kembali server.
- Membatalkan jadwal penghapusan.
- Melihat riwayat perpanjangan.
- Melihat administrator yang melakukan perubahan.

Setiap perubahan harus tercatat dalam audit log.

Jika melewati batas H+5 dan data sudah dihapus secara permanen, server tidak dapat diperpanjang atau dipulihkan melalui fitur renewal biasa. Pelanggan harus membuat server baru.

Penghapusan permanen harus:

- Dilakukan oleh background worker.
- Memverifikasi status dan waktu penghapusan.
- Memastikan tidak ada renewal yang sah.
- Mencatat hasil penghapusan.
- Menangani kegagalan secara aman dan dapat dicoba ulang.
- Tidak menghapus resource milik server lain.

Sediakan opsi retention policy dan backup administratif sebelum penghapusan permanen jika administrator mengaktifkannya.

33. Extensive API System

API merupakan komponen utama ElynFaaHost, bukan fitur tambahan.

Tujuannya adalah memungkinkan administrator mengotomasi hampir seluruh operasional panel tanpa harus menggunakan antarmuka web.

API Design

- REST API dengan versioning, misalnya "/api/v1".
- WebSocket untuk event real-time.
- OpenAPI specification.
- Dokumentasi endpoint yang selalu mengikuti implementasi.
- Pagination, filtering, sorting, dan pencarian.
- Standardized response dan error format.
- Rate limiting.
- Idempotency support untuk operasi yang relevan.
- API token management.
- Audit log untuk operasi sensitif.

Administrator API

Administrator API harus menyediakan kontrol yang luas, termasuk:

Panel & System

- System information.
- Health checks.
- Resource utilization.
- Configuration management.
- Service status.
- Maintenance operations.

Nodes

- Create, update, delete, dan inspect nodes.
- Node resource monitoring.
- Node daemon management.
- Runtime information.
- Node connectivity.

Servers

- Create dan delete server.
- Start, stop, restart, dan kill.
- Suspend dan unsuspend.
- Change server configuration.
- Resource limits.
- Startup configuration.
- Network allocation.
- Server migration.
- Server reinstall.

Users & Permissions

- Create, update, dan delete users.
- Manage roles.
- Manage permissions.
- Manage server ownership.
- Manage subusers.
- Revoke sessions dan API tokens.

Files & SFTP

- File operations.
- File transfer.
- SFTP credential management.
- Directory management.
- Permission management.

Subscription Management

- Set dan update expiration date.
- Extend subscription.
- Suspend dan unsuspend server.
- Change grace period.
- Inspect expiration status.
- Cancel scheduled deletion.
- Inspect deletion queue.
- Trigger notification.
- Retrieve subscription history.

Monitoring

- CPU, RAM, disk, network.
- Server metrics.
- Node metrics.
- Historical metrics.
- Runtime health.

Backup & Scheduling

- Create, restore, dan delete backups.
- Manage schedules.
- Trigger scheduled tasks.
- Inspect execution history.

Audit & Events

- Retrieve audit logs.
- Retrieve system events.
- Subscribe to event streams.
- Inspect background jobs.

User API

Pengguna biasa juga harus memiliki API sendiri dengan permission terbatas.

Pelanggan hanya boleh mengakses resource yang dimiliki atau yang diberikan kepadanya melalui permission.

Contoh:

- Retrieve own profile.
- List accessible servers.
- View server information.
- Read console output.
- Send console commands jika diizinkan.
- Start, stop, dan restart jika status server mengizinkan.
- Manage permitted files.
- Manage SFTP credentials jika diizinkan.
- Retrieve backups.
- Manage schedules jika diizinkan.
- Retrieve server metrics.
- Subscribe to permitted WebSocket events.

User API tidak boleh dapat:

- Membuat administrator.
- Mengakses server pengguna lain.
- Mengubah subscription expiration.
- Memperpanjang server yang kedaluwarsa.
- Mengubah status suspension.
- Mengakses node management.
- Mengubah konfigurasi sistem.
- Melewati permission server.

API Authorization

Gunakan RBAC dan permission granular.

Contoh permission:

- "admin.system.read"
- "admin.system.manage"
- "admin.nodes.manage"
- "admin.servers.create"
- "admin.servers.delete"
- "admin.servers.suspend"
- "admin.subscriptions.manage"
- "admin.users.manage"
- "server.console.read"
- "server.console.write"
- "server.files.read"
- "server.files.write"
- "server.sftp.manage"
- "server.power.start"
- "server.power.stop"
- "server.backups.manage"

Jangan mengandalkan role name saja. Setiap endpoint wajib memverifikasi permission, ownership, dan status server.

Automation & Webhooks

Sediakan sistem event dan webhook untuk integrasi eksternal.

Contoh event:

- "server.created"
- "server.started"
- "server.stopped"
- "server.suspended"
- "server.unsuspended"
- "server.expiring"
- "server.expired"
- "server.renewed"
- "server.deletion_scheduled"
- "server.deleted"
- "backup.completed"
- "backup.failed"
- "node.offline"
- "node.online"

Webhook harus memiliki:

- Signature verification.
- Secret rotation.
- Retry mechanism.
- Delivery history.
- Timeout.
- Failure handling.
- Replay protection.

Administrator dapat menggunakan API dan webhook untuk mengintegrasikan ElynFaaHost dengan sistem pembayaran eksternal, bot Telegram, CRM, dan sistem otomasi lainnya.

ElynFaaHost tidak perlu mengetahui mekanisme pembayaran eksternal. Sistem eksternal cukup mengirim permintaan renewal yang terautentikasi ke API administrator.

34. Security & Consistency Requirements

- API, frontend, WebSocket, dan SFTP harus menerapkan kebijakan suspension yang konsisten.
- Jangan hanya memblokir tombol Start di frontend.
- Gunakan authorization middleware dan pemeriksaan status server di backend.
- Node Daemon wajib memverifikasi perintah yang diterimanya.
- Background worker harus aman terhadap proses yang berjalan bersamaan.
- Scheduler harus idempotent.
- Renewal dan deletion harus memiliki perlindungan terhadap race condition.
- Gunakan database transaction untuk perubahan status penting.
- Jangan menghapus data sebelum verifikasi akhir.
- Semua perubahan subscription harus masuk audit log.
- Jangan pernah mengirim API token atau SFTP credentials ke log.

35. Required Documentation

Dokumentasikan implementasi fitur ini dalam:

- "docs/SFTP.md"
- "docs/SUBSCRIPTION_MANAGEMENT.md"
- "docs/API.md"
- "docs/API_AUTHORIZATION.md"
- "docs/WEBHOOKS.md"
- "docs/EXPIRATION_LIFECYCLE.md"
- "docs/ADMIN_AUTOMATION.md"

Dokumentasi harus menjelaskan endpoint, permission, request/response, event, status transition, konfigurasi, failure handling, dan contoh integrasi eksternal.

Tambahkan automated tests untuk:

- H-7, H-3, H-1, dan H+0.
- Grace period.
- Suspension tanpa menonaktifkan akun pelanggan.
- Pemblokiran start/restart melalui seluruh jalur akses.
- Administrator renewal pada H+0 sampai sebelum H+5.
- Penolakan renewal setelah penghapusan permanen.
- Penghapusan data yang aman.
- Race condition antara renewal dan deletion.
- API authorization.
- SFTP isolation dan permission.
- Webhook retry dan signature verification.

Jangan menganggap fitur selesai hanya karena endpoint atau tampilan UI sudah dibuat. Implementasi backend, Node Daemon, database, pengujian, dan dokumentasi harus benar-benar tersedia.