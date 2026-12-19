<script lang="ts">
  import { onMount, tick } from 'svelte';

  type HealthResponse = { status: 'ok' | 'degraded'; database: 'ok' | 'error' };
  type NodeSummary = { node_id: string; name: string; status: string; last_seen_at: string | null; metrics: { cpu_percent: number; memory_total_bytes: number; memory_used_bytes: number; load_average: number[]; uptime_seconds: number } | null };
  type NodeAllocation = { id: string; bind_address: string; host_port: number; protocol: 'tcp' | 'udp'; server_id: string; server_name: string };
  type ServerSummary = {
    id: string;
    node_id: string;
    name: string;
    image: string;
    status: string;
    memory_bytes: number;
    cpu_millis: number;
    process_limit: number;
    last_error: string | null;
    metrics: { cpu_percent: number; memory_bytes: number; network_rx_bytes: number; network_tx_bytes: number } | null;
    created_at: string;
  };
  type ServerTemplate = { id: string; name: string; description: string; image: string; startup_command: string | null; environment: Record<string, string>; ports: Array<{ bind_address: string; host_port: number; container_port: number; protocol: 'tcp' | 'udp' }>; memory_bytes: number; cpu_millis: number; process_limit: number; supported_versions: string[]; is_builtin: boolean };
  type ServerDetail = ServerSummary & {
    template_id: string | null;
    startup_command: string | null;
    environment: Record<string, string>;
    ports: Array<{ bind_address: string; host_port: number; container_port: number; protocol: 'tcp' | 'udp' }>;
    suspended_at: string | null;
    deletion_scheduled_at: string | null;
    deletion_in_progress: boolean;
  };
  type ServerConfig = Pick<ServerDetail, 'image' | 'memory_bytes' | 'cpu_millis' | 'process_limit' | 'startup_command' | 'environment' | 'ports'>;
  type NodeCredential = { node_id: string; name: string; token: string };
  type ConsoleEntry = { stream: 'stdout' | 'stderr'; line: string };
  type ServerFileEntry = { name: string; kind: string; size_bytes: number };
  type ServerMetricPoint = { sampled_at: string; cpu_percent: number; memory_bytes: number; network_rx_bytes: number; network_tx_bytes: number };
  type NodeMetricPoint = { sampled_at: string; cpu_percent: number; memory_total_bytes: number; memory_used_bytes: number; load_average: number[]; uptime_seconds: number };
  type UserSummary = { id: string; username: string; role: 'admin' | 'operator' | 'readonly'; disabled: boolean; created_at: string };
  type AuditEvent = { id: string; actor_username: string | null; action: string; resource_type: string; resource_id: string | null; created_at: string };
  type BackupSchedule = { interval_hours: number; retention_count: number; next_run_at: string; last_run_at: string | null; last_status: 'idle' | 'queued' | 'succeeded' | 'failed' };
  type ServerDatabase = { id: string; database_name: string; database_user: string; host: string; port: number; created_at: string };
  type ApiToken = { id: string; name: string; scopes: string[]; expires_at: string | null; created_at: string };
  type Page = 'overview' | 'servers' | 'nodes' | 'users' | 'audit';
  const navItems: Array<{ id: Page; label: string; icon: string }> = [
    { id: 'overview', label: 'Overview', icon: '◫' },
    { id: 'servers', label: 'Servers', icon: '▣' },
    { id: 'nodes', label: 'Nodes', icon: '⌘' },
    { id: 'users', label: 'Users & Permissions', icon: '♙' },
    { id: 'audit', label: 'Audit Logs', icon: '≡' }
  ];

  let health: HealthResponse | null = null;
  let healthError = false;
  let bootstrapToken = '';
  let authUsername = 'admin';
  let authPassword = '';
  let setupRequired = false;
  let authUsernameDisplay = '';
  let authRole = '';
  let connected = false;
  let nodes: NodeSummary[] = [];
  let servers: ServerSummary[] = [];
  let serverTemplates: ServerTemplate[] = [];
  let users: UserSummary[] = [];
  let auditEvents: AuditEvent[] = [];
  let newUser = { username: '', password: '', role: 'operator' as UserSummary['role'] };
  let selectedServerId = '';
  let selectedServer: ServerDetail | null = null;
  let backupSchedule: BackupSchedule | null = null;
  let backupIntervalHours = 24;
  let backupRetentionCount = 10;
  let serverDatabases: ServerDatabase[] = [];
  let newDatabasePassword = '';
  let apiTokens: ApiToken[] = [];
  let apiTokenSecret = '';
  let apiTokenForm = { name: '', scopes: ['read'], expires_in_days: 90 };
  let activePage: Page = 'overview';
  let adminError = '';
  let adminNotice = '';
  let loading = false;
  let showCreateServer = false;
  let showRegisterNode = false;
  let consoleSocket: WebSocket | null = null;
  let consoleEntries: ConsoleEntry[] = [];
  let consoleSearch = '';
  let consolePaused = false;
  let consoleState = 'disconnected';
  let consoleCommand = '';
  let filePath = '';
  let fileEntries: ServerFileEntry[] = [];
  let fileContent = '';
  let openedFile = '';
  let filesBusy = false;
  let metricRange = '1h';
  let metricHistory: ServerMetricPoint[] = [];
  let nodeMetricHistory: NodeMetricPoint[] = [];
  let nodeAllocations: NodeAllocation[] = [];
  let selectedNodeId = '';
  let consoleElement: HTMLDivElement;
  let showEditConfig = false;
  let configForm = { image: '', memory_mb: 1024, cpu_millis: 1000, process_limit: 256, startup_command: '', environment_json: '{}', ports_json: '[]' };
  let newNodeName = '';
  let newNodeCredential: NodeCredential | null = null;
  let serverForm = {
    name: '',
    node_id: '',
    template_id: 'd702fe75-6b17-4bbc-a289-12d41f9b2202',
    image: 'itzg/minecraft-server:latest',
    memory_mb: 1024,
    cpu_millis: 1000,
    process_limit: 256,
    startup_command: '',
    environment_json: '{"EULA":"TRUE","VERSION":"LATEST"}',
    ports_json: '[{"bind_address":"0.0.0.0","host_port":25565,"container_port":25565,"protocol":"tcp"}]'
  };

  $: selectedSummary = servers.find((server) => server.id === selectedServerId) ?? null;
  $: cpuPlot = sparkline(metricHistory.map((point) => point.cpu_percent));
  $: memoryPlot = sparkline(metricHistory.map((point) => point.memory_bytes));
  $: nodeCpuPlot = sparkline(nodeMetricHistory.map((point) => point.cpu_percent));
  $: nodeMemoryPlot = sparkline(nodeMetricHistory.map((point) => point.memory_used_bytes));

  function sparkline(values: number[]): string {
    if (values.length < 2) return '';
    const min = Math.min(...values);
    const max = Math.max(...values);
    const span = max - min || 1;
    return values.map((value, index) => `${(index * 100) / (values.length - 1)},${90 - ((value - min) / span) * 80}`).join(' ');
  }

  async function adminFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
    const response = await fetch(path, {
      ...init,
      credentials: 'same-origin',
      headers: {
        ...(init.body ? { 'content-type': 'application/json' } : {}),
        ...init.headers
      }
    });
    const body = response.status === 204 ? undefined : await response.json();
    if (!response.ok) throw new Error(body?.error ?? `Request failed (${response.status})`);
    return body as T;
  }

  async function connectAdmin() {
    adminError = '';
    adminNotice = '';
    try {
      if (setupRequired) {
        if (bootstrapToken.trim().length < 32) throw new Error('Masukkan bootstrap token panel (minimal 32 karakter) untuk setup awal.');
        const setup = await fetch('/api/v1/auth/setup', {
          method: 'POST', credentials: 'same-origin',
          headers: { authorization: `Bearer ${bootstrapToken}`, 'content-type': 'application/json' },
          body: JSON.stringify({ username: authUsername, password: authPassword })
        });
        if (!setup.ok) { const body = await setup.json(); throw new Error(body.error ?? `Setup failed (${setup.status})`); }
        setupRequired = false;
        bootstrapToken = '';
      }
      const login = await adminFetch<{ username: string; role: string }>('/api/v1/auth/login', {
        method: 'POST', body: JSON.stringify({ username: authUsername, password: authPassword })
      });
      authUsernameDisplay = login.username;
      authRole = login.role;
      authPassword = '';
      connected = true;
      if (!(await loadAdminData())) {
        connected = false;
        return;
      }
      adminNotice = `Signed in as ${authUsernameDisplay}.`;
    } catch (error) {
      connected = false;
      adminError = error instanceof Error ? error.message : 'Tidak dapat terhubung ke panel.';
    }
  }

  async function loadAdminData(): Promise<boolean> {
    if (!connected) return false;
    loading = true;
    try {
      const [nodeRows, serverRows, templateRows] = await Promise.all([
        adminFetch<NodeSummary[]>('/api/v1/nodes'),
        adminFetch<ServerSummary[]>('/api/v1/servers'),
        adminFetch<ServerTemplate[]>('/api/v1/templates')
      ]);
      nodes = nodeRows;
      servers = serverRows;
      serverTemplates = templateRows;
      users = authRole === 'admin' ? await adminFetch<UserSummary[]>('/api/v1/users') : [];
      apiTokens = await adminFetch<ApiToken[]>('/api/v1/auth/tokens');
      auditEvents = authRole === 'admin' ? await adminFetch<AuditEvent[]>('/api/v1/audit?limit=100') : [];
      if (!serverForm.node_id && nodes.length) serverForm.node_id = nodes[0].node_id;
      if (selectedServerId && servers.some((server) => server.id === selectedServerId)) {
        selectedServer = await adminFetch<ServerDetail>(`/api/v1/servers/${selectedServerId}`);
        await loadBackupSchedule(selectedServerId);
        await loadServerDatabases(selectedServerId);
      } else if (selectedServerId) {
        selectedServerId = '';
        selectedServer = null;
        backupSchedule = null;
      }
      adminError = '';
      return true;
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Gagal memuat data panel.';
      return false;
    } finally {
      loading = false;
    }
  }

  async function registerNode(event: SubmitEvent) {
    event.preventDefault();
    try {
      newNodeCredential = await adminFetch<NodeCredential>('/api/v1/nodes', {
        method: 'POST',
        body: JSON.stringify({ name: newNodeName })
      });
      newNodeName = '';
      adminNotice = 'Node terdaftar. Salin token daemon sekarang; token hanya ditampilkan sekali.';
      await loadAdminData();
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Gagal mendaftarkan node.';
    }
  }

  async function createServer(event: SubmitEvent) {
    event.preventDefault();
    if (!serverForm.node_id) {
      adminError = 'Daftarkan node terlebih dahulu.';
      return;
    }
    try {
      const environment = JSON.parse(serverForm.environment_json) as Record<string, string>;
      const ports = JSON.parse(serverForm.ports_json) as ServerTemplate['ports'];
      const response = await adminFetch<{ server: ServerSummary; command_id: string }>('/api/v1/servers', {
        method: 'POST',
        body: JSON.stringify({
          node_id: serverForm.node_id,
          template_id: serverForm.template_id || null,
          name: serverForm.name,
          image: serverForm.image,
          memory_bytes: Math.round(serverForm.memory_mb * 1024 * 1024),
          cpu_millis: Number(serverForm.cpu_millis),
          process_limit: Number(serverForm.process_limit),
          startup_command: serverForm.startup_command || null,
          environment,
          ports
        })
      });
      selectedServerId = response.server.id;
      showCreateServer = false;
      activePage = 'servers';
      adminNotice = 'Server dibuat; node sedang memproses pembuatan container.';
      serverForm.name = '';
      await loadAdminData();
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Gagal membuat server.';
    }
  }

  function applyServerTemplate(templateId: string) {
    serverForm.template_id = templateId;
    const template = serverTemplates.find((item) => item.id === templateId);
    if (!template) return;
    serverForm.image = template.image;
    serverForm.memory_mb = Math.round(template.memory_bytes / 1048576);
    serverForm.cpu_millis = template.cpu_millis;
    serverForm.process_limit = template.process_limit;
    serverForm.startup_command = template.startup_command ?? '';
    serverForm.environment_json = JSON.stringify(template.environment, null, 2);
    serverForm.ports_json = JSON.stringify(template.ports, null, 2);
  }

  async function openServer(server: ServerSummary) {
    selectedServerId = server.id;
    try {
      selectedServer = await adminFetch<ServerDetail>(`/api/v1/servers/${server.id}`);
      await loadBackupSchedule(server.id);
      await loadServerDatabases(server.id);
      filePath = '';
      fileEntries = [];
      openedFile = '';
      fileContent = '';
      activePage = 'servers';
      await loadMetricHistory(server.id);
      await connectConsole(server.id);
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Gagal membuka server.';
    }
  }

  async function loadBackupSchedule(serverId: string) {
    backupSchedule = await adminFetch<BackupSchedule | null>(`/api/v1/servers/${serverId}/backups/schedule`);
    backupIntervalHours = backupSchedule?.interval_hours ?? 24;
    backupRetentionCount = backupSchedule?.retention_count ?? 10;
  }

  async function loadServerDatabases(serverId: string) {
    serverDatabases = await adminFetch<ServerDatabase[]>(`/api/v1/servers/${serverId}/databases`);
    newDatabasePassword = '';
  }

  async function createServerDatabase() {
    if (!selectedServer) return;
    try {
      const result = await adminFetch<{ database: ServerDatabase; password: string }>(`/api/v1/servers/${selectedServer.id}/databases`, { method: 'POST' });
      serverDatabases = [...serverDatabases, result.database];
      newDatabasePassword = result.password;
      adminNotice = 'Database dibuat. Salin password sekarang; password hanya ditampilkan sekali.';
      adminError = '';
    } catch (error) { adminError = error instanceof Error ? error.message : 'Tidak dapat membuat database.'; }
  }

  async function deleteServerDatabase(database: ServerDatabase) {
    if (!selectedServer || !window.confirm(`Hapus database ${database.database_name} beserta seluruh datanya?`)) return;
    try {
      await adminFetch(`/api/v1/servers/${selectedServer.id}/databases/${database.id}`, { method: 'DELETE' });
      serverDatabases = serverDatabases.filter((item) => item.id !== database.id);
      newDatabasePassword = '';
      adminNotice = `Database ${database.database_name} dihapus.`;
    } catch (error) { adminError = error instanceof Error ? error.message : 'Tidak dapat menghapus database.'; }
  }

  async function saveBackupSchedule() {
    if (!selectedServer) return;
    try {
      backupSchedule = await adminFetch<BackupSchedule>(`/api/v1/servers/${selectedServer.id}/backups/schedule`, {
        method: 'POST', body: JSON.stringify({ interval_hours: Number(backupIntervalHours), retention_count: Number(backupRetentionCount) })
      });
      adminNotice = `Backup dijadwalkan setiap ${backupSchedule.interval_hours} jam.`;
      adminError = '';
    } catch (error) { adminError = error instanceof Error ? error.message : 'Tidak dapat menyimpan jadwal backup.'; }
  }

  async function deleteBackupSchedule() {
    if (!selectedServer) return;
    try {
      await adminFetch(`/api/v1/servers/${selectedServer.id}/backups/schedule`, { method: 'DELETE' });
      backupSchedule = null;
      backupIntervalHours = 24;
      backupRetentionCount = 10;
      adminNotice = 'Jadwal backup dihapus.';
      adminError = '';
    } catch (error) { adminError = error instanceof Error ? error.message : 'Tidak dapat menghapus jadwal backup.'; }
  }

  async function loadMetricHistory(serverId: string, range = metricRange) {
    try {
      metricHistory = await adminFetch<ServerMetricPoint[]>(`/api/v1/servers/${serverId}/metrics?range=${range}`);
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Gagal membaca histori metrik.';
    }
  }

  async function loadNodeMetricHistory(nodeId: string, range = metricRange) {
    selectedNodeId = nodeId;
    try {
      const [metrics, allocations] = await Promise.all([
        adminFetch<NodeMetricPoint[]>(`/api/v1/nodes/${nodeId}/metrics?range=${range}`),
        adminFetch<NodeAllocation[]>(`/api/v1/nodes/${nodeId}/allocations`)
      ]);
      nodeMetricHistory = metrics;
      nodeAllocations = allocations;
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Gagal membaca histori metrik node.';
    }
  }

  async function connectConsole(serverId: string) {
    consoleSocket?.close();
    consoleEntries = [];
    consoleState = 'connecting';
    try {
      const { ticket } = await adminFetch<{ ticket: string }>(`/api/v1/servers/${serverId}/console/ticket`, { method: 'POST' });
      const socketUrl = new URL(`api/v1/servers/${serverId}/console?ticket=${encodeURIComponent(ticket)}`, window.location.href);
      socketUrl.protocol = socketUrl.protocol === 'https:' ? 'wss:' : 'ws:';
      const socket = new WebSocket(socketUrl);
      consoleSocket = socket;
      socket.onopen = () => (consoleState = 'connected');
      socket.onclose = () => (consoleState = 'disconnected');
      socket.onerror = () => (consoleState = 'connection error');
      socket.onmessage = async (event) => {
        const row = JSON.parse(event.data) as ConsoleEntry & { server_id: string };
        if (row.server_id !== selectedServerId) return;
        consoleEntries = [...consoleEntries.slice(-499), { stream: row.stream, line: row.line }];
        if (!consolePaused) {
          await tick();
          if (consoleElement) consoleElement.scrollTop = consoleElement.scrollHeight;
        }
      };
    } catch (error) {
      consoleState = 'connection error';
      adminError = error instanceof Error ? error.message : 'Console tidak dapat tersambung.';
    }
  }

  async function sendConsoleCommand(event: SubmitEvent) {
    event.preventDefault();
    if (!selectedServer || !consoleCommand.trim()) return;
    try {
      await adminFetch(`/api/v1/servers/${selectedServer.id}/console/input`, { method: 'POST', body: JSON.stringify({ command: consoleCommand }) });
      consoleCommand = '';
      adminNotice = 'Perintah console dikirim ke node.';
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Perintah console gagal dikirim.';
    }
  }

  async function runFileOperation(operation: 'list' | 'read' | 'write' | 'mkdir' | 'delete' | 'download' | 'upload' | 'rename' | 'move' | 'copy' | 'archive' | 'extract', path: string, content?: string, destination?: string): Promise<unknown> {
    if (!selectedServer) throw new Error('Pilih server terlebih dahulu.');
    const response = await adminFetch<{ command_id: string }>(`/api/v1/servers/${selectedServer.id}/files/${operation}`, {
      method: 'POST', body: JSON.stringify(['rename', 'move', 'copy', 'archive', 'extract'].includes(operation) ? { path, destination } : operation === 'write' ? { path, content } : operation === 'upload' ? { path, content_base64: content } : { path })
    });
    const longBackupOperation = (operation === 'archive' && destination?.startsWith('backup:')) || (operation === 'extract' && path.startsWith('.elyn_backups/'));
    const maxAttempts = longBackupOperation ? 3600 : 140;
    for (let attempt = 0; attempt < maxAttempts; attempt += 1) {
      const status = await adminFetch<{ status: string; error: string | null; result: unknown }>(`/api/v1/nodes/${selectedServer.node_id}/commands/${response.command_id}`);
      if (status.status === 'succeeded') return status.result;
      if (status.status === 'failed') throw new Error(status.error ?? 'Operasi file gagal di node.');
      await new Promise((resolve) => setTimeout(resolve, longBackupOperation ? 1000 : 500));
    }
    throw new Error('Node belum menyelesaikan operasi file. Coba refresh sebentar lagi.');
  }

  async function listServerFiles(path = filePath) {
    filesBusy = true;
    adminError = '';
    try {
      const result = await runFileOperation('list', path) as ServerFileEntry[];
      fileEntries = result;
      filePath = path;
      openedFile = '';
      fileContent = '';
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Tidak dapat membaca direktori server.';
    } finally { filesBusy = false; }
  }

  async function openServerFile(entry: ServerFileEntry) {
    if (entry.kind === 'directory') {
      await listServerFiles(filePath ? `${filePath}/${entry.name}` : entry.name);
      return;
    }
    if (entry.kind !== 'file') return;
    filesBusy = true;
    adminError = '';
    try {
      const result = await runFileOperation('read', filePath ? `${filePath}/${entry.name}` : entry.name) as { content: string };
      openedFile = filePath ? `${filePath}/${entry.name}` : entry.name;
      fileContent = result.content;
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Tidak dapat membuka file.';
    } finally { filesBusy = false; }
  }

  async function saveServerFile() {
    if (!openedFile) return;
    filesBusy = true;
    adminError = '';
    try {
      await runFileOperation('write', openedFile, fileContent);
      adminNotice = `File ${openedFile} berhasil disimpan.`;
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Tidak dapat menyimpan file.';
    } finally { filesBusy = false; }
  }

  async function createServerDirectory() {
    const name = window.prompt('Directory name');
    if (!name) return;
    filesBusy = true;
    try { await runFileOperation('mkdir', filePath ? `${filePath}/${name}` : name); await listServerFiles(); adminNotice = `Directory ${name} created.`; }
    catch (error) { adminError = error instanceof Error ? error.message : 'Could not create directory.'; }
    finally { filesBusy = false; }
  }

  async function deleteServerEntry(entry: ServerFileEntry) {
    const path = filePath ? `${filePath}/${entry.name}` : entry.name;
    if (!window.confirm(`Delete ${path}? Directories must be empty.`)) return;
    filesBusy = true;
    try { await runFileOperation('delete', path); await listServerFiles(); if (openedFile === path) { openedFile = ''; fileContent = ''; } adminNotice = `${path} deleted.`; }
    catch (error) { adminError = error instanceof Error ? error.message : 'Could not delete entry.'; }
    finally { filesBusy = false; }
  }

  async function uploadServerFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    if (file.size > 1024 * 1024) { adminError = 'Files are limited to 1 MiB.'; input.value = ''; return; }
    filesBusy = true;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      let binary = '';
      for (let offset = 0; offset < bytes.length; offset += 0x8000) binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
      await runFileOperation('upload', filePath ? `${filePath}/${file.name}` : file.name, btoa(binary));
      await listServerFiles(); adminNotice = `${file.name} uploaded.`;
    } catch (error) { adminError = error instanceof Error ? error.message : 'Could not upload file.'; }
    finally { filesBusy = false; input.value = ''; }
  }

  async function downloadServerFile(entry: ServerFileEntry) {
    const path = filePath ? `${filePath}/${entry.name}` : entry.name;
    filesBusy = true;
    try {
      const result = await runFileOperation('download', path) as { content_base64: string };
      const binary = atob(result.content_base64);
      const bytes = Uint8Array.from(binary, (char) => char.charCodeAt(0));
      const url = URL.createObjectURL(new Blob([bytes]));
      const anchor = document.createElement('a'); anchor.href = url; anchor.download = entry.name; anchor.click(); URL.revokeObjectURL(url);
    } catch (error) { adminError = error instanceof Error ? error.message : 'Could not download file.'; }
    finally { filesBusy = false; }
  }

  async function transferServerEntry(operation: 'rename' | 'move' | 'copy', entry: ServerFileEntry) {
    const source = filePath ? `${filePath}/${entry.name}` : entry.name;
    const defaultDestination = operation === 'rename' ? (filePath ? `${filePath}/` : '') + entry.name : '';
    const destination = window.prompt(`${operation} destination path`, defaultDestination);
    if (!destination || destination === source) return;
    filesBusy = true;
    try {
      await runFileOperation(operation, source, undefined, destination);
      await listServerFiles();
      adminNotice = `${source} ${operation}d to ${destination}.`;
    } catch (error) { adminError = error instanceof Error ? error.message : `Could not ${operation} entry.`; }
    finally { filesBusy = false; }
  }

  async function archiveCurrentDirectory() {
    const filename = window.prompt('Archive file name', 'archive.tar');
    if (!filename) return;
    const destination = filePath ? `${filePath}/${filename}` : filename;
    filesBusy = true;
    try { await runFileOperation('archive', filePath, undefined, destination); await listServerFiles(); adminNotice = `Archive ${destination} created.`; }
    catch (error) { adminError = error instanceof Error ? error.message : 'Could not create archive.'; }
    finally { filesBusy = false; }
  }

  async function createPersistentBackup() {
    filesBusy = true;
    adminError = '';
    const destination = `backup:${crypto.randomUUID()}${backupSchedule ? `:${backupSchedule.retention_count}` : ''}`;
    try {
      const backup = await runFileOperation('archive', '', undefined, destination) as { id: string };
      await listServerFiles('.elyn_backups');
      adminNotice = `Backup ${backup.id}.tar created.`;
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Could not create backup.';
    } finally { filesBusy = false; }
  }

  async function extractServerArchive(entry: ServerFileEntry) {
    const source = filePath ? `${filePath}/${entry.name}` : entry.name;
    const isBackup = source.startsWith('.elyn_backups/');
    if (isBackup && !window.confirm(`Restore ${entry.name} into the server data directory? Existing files with matching names will be replaced.`)) return;
    const destination = isBackup ? '' : window.prompt('Extract into directory', filePath);
    if (destination === null) return;
    filesBusy = true;
    try { await runFileOperation('extract', source, undefined, destination); await listServerFiles(); adminNotice = `Archive ${source} extracted.`; }
    catch (error) { adminError = error instanceof Error ? error.message : 'Could not extract archive.'; }
    finally { filesBusy = false; }
  }

  async function powerServer(action: 'start' | 'stop' | 'restart' | 'kill') {
    if (!selectedServer) return;
    if (action === 'kill' && !window.confirm(`Kill container ${selectedServer.name}?`)) return;
    try {
      await adminFetch(`/api/v1/servers/${selectedServer.id}/power`, {
        method: 'POST',
        body: JSON.stringify({ action })
      });
      adminNotice = `Perintah ${action} dikirim ke node.`;
      await loadAdminData();
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Perintah lifecycle gagal.';
    }
  }

  async function adminServerLifecycle(action: 'suspend' | 'delete' | 'restore' | 'force-delete') {
    if (!selectedServer || authRole !== 'admin') return;
    if (action === 'force-delete') {
      const name = window.prompt(`Force delete ${selectedServer.name} permanently? This removes its container, server files, backups, and managed databases. Type the exact server name to continue.`);
      if (name !== selectedServer.name) return;
      if (!window.confirm('This cannot be recovered. Permanently delete this server now?')) return;
    } else if (action === 'delete' && !window.confirm(`Suspend ${selectedServer.name} now and permanently delete it in 5 days? You can restore it before deletion starts.`)) return;
    else if (action === 'suspend' && !window.confirm(`Suspend ${selectedServer.name}? Its data will be retained.`)) return;
    try {
      await adminFetch(`/api/v1/servers/${selectedServer.id}/${action}`, { method: 'POST' });
      adminNotice = action === 'delete' ? 'Server suspended; deletion is scheduled in 5 days.' : action === 'force-delete' ? 'Force deletion started. The server and its data cannot be recovered.' : action === 'suspend' ? 'Server suspended; its data is retained.' : 'Server restored.';
      await loadAdminData();
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Server lifecycle operation failed.';
    }
  }

  async function shareSelectedServer() {
    if (!selectedServer) return;
    const username = window.prompt('Panel username to share with');
    if (!username) return;
    const permission = window.prompt('Permission: view, console, console_input, power, config, files_read, files_write', 'view');
    if (!permission) return;
    try {
      await adminFetch(`/api/v1/servers/${selectedServer.id}/permissions`, { method: 'POST', body: JSON.stringify({ username, permission }) });
      adminNotice = `Granted ${permission} on ${selectedServer.name} to ${username}.`;
    } catch (error) { adminError = error instanceof Error ? error.message : 'Could not share server.'; }
  }

  function editServerConfig() {
    if (!selectedServer) return;
    configForm = { image: selectedServer.image, memory_mb: Math.round(selectedServer.memory_bytes / 1024 / 1024), cpu_millis: selectedServer.cpu_millis, process_limit: selectedServer.process_limit, startup_command: selectedServer.startup_command ?? '', environment_json: JSON.stringify(selectedServer.environment, null, 2), ports_json: JSON.stringify(selectedServer.ports, null, 2) };
    showEditConfig = true;
  }

  async function saveServerConfig(event: SubmitEvent) {
    event.preventDefault();
    if (!selectedServer) return;
    try {
      const environment = JSON.parse(configForm.environment_json) as Record<string, string>;
      const ports = JSON.parse(configForm.ports_json) as ServerDetail['ports'];
      await adminFetch(`/api/v1/servers/${selectedServer.id}/config`, { method: 'POST', body: JSON.stringify({ image: configForm.image, memory_bytes: Math.round(configForm.memory_mb * 1024 * 1024), cpu_millis: Number(configForm.cpu_millis), process_limit: Number(configForm.process_limit), startup_command: configForm.startup_command || null, environment, ports }) });
      showEditConfig = false;
      adminNotice = 'Konfigurasi dikirim; node membuat ulang container dan mempertahankan direktori data.';
      await loadAdminData();
    } catch (error) {
      adminError = error instanceof Error ? error.message : 'Gagal memperbarui konfigurasi.';
    }
  }

  async function createPanelUser(event: SubmitEvent) {
    event.preventDefault();
    try {
      await adminFetch('/api/v1/users', { method: 'POST', body: JSON.stringify(newUser) });
      newUser = { username: '', password: '', role: 'operator' };
      users = await adminFetch<UserSummary[]>('/api/v1/users');
      adminNotice = 'User created.';
    } catch (error) { adminError = error instanceof Error ? error.message : 'Could not create user.'; }
  }

  async function createApiToken(event: SubmitEvent) {
    event.preventDefault();
    try {
      const result = await adminFetch<{ token: ApiToken; secret: string }>('/api/v1/auth/tokens', { method: 'POST', body: JSON.stringify(apiTokenForm) });
      apiTokens = [result.token, ...apiTokens];
      apiTokenSecret = result.secret;
      apiTokenForm = { name: '', scopes: ['read'], expires_in_days: 90 };
      adminNotice = 'API token dibuat. Salin sekarang; secret hanya ditampilkan sekali.';
    } catch (error) { adminError = error instanceof Error ? error.message : 'Tidak dapat membuat API token.'; }
  }

  async function revokeApiToken(token: ApiToken) {
    if (!window.confirm(`Revoke token ${token.name}?`)) return;
    try {
      await adminFetch(`/api/v1/auth/tokens/${token.id}`, { method: 'DELETE' });
      apiTokens = apiTokens.filter((item) => item.id !== token.id);
      adminNotice = `Token ${token.name} dicabut.`;
    } catch (error) { adminError = error instanceof Error ? error.message : 'Tidak dapat mencabut API token.'; }
  }

  async function changePanelUserRole(userId: string, role: string) {
    try {
      await adminFetch(`/api/v1/users/${userId}/role`, { method: 'POST', body: JSON.stringify({ role }) });
      users = await adminFetch<UserSummary[]>('/api/v1/users');
      adminNotice = 'User role updated.';
    } catch (error) { adminError = error instanceof Error ? error.message : 'Could not update role.'; }
  }

  async function resetPanelUserPassword(user: UserSummary) {
    const password = window.prompt(`New password for ${user.username} (at least 12 characters)`);
    if (!password) return;
    try {
      await adminFetch(`/api/v1/users/${user.id}/password`, { method: 'POST', body: JSON.stringify({ password }) });
      adminNotice = `Password updated. Existing sessions for ${user.username} were revoked.`;
    } catch (error) { adminError = error instanceof Error ? error.message : 'Could not update password.'; }
  }

  async function disablePanelUser(user: UserSummary) {
    if (!window.confirm(`Disable ${user.username} and revoke all sessions?`)) return;
    try {
      await adminFetch(`/api/v1/users/${user.id}/disable`, { method: 'POST' });
      users = await adminFetch<UserSummary[]>('/api/v1/users');
      adminNotice = `${user.username} disabled.`;
    } catch (error) { adminError = error instanceof Error ? error.message : 'Could not disable user.'; }
  }

  function forgetAdminSession() {
    if (connected) void fetch('/api/v1/auth/logout', { method: 'POST', credentials: 'same-origin' });
    bootstrapToken = '';
    connected = false;
    nodes = [];
    servers = [];
    nodeAllocations = [];
    selectedServer = null;
    backupSchedule = null;
    consoleSocket?.close();
    consoleSocket = null;
    consoleState = 'disconnected';
    selectedServerId = '';
    newNodeCredential = null;
    authPassword = '';
    authUsernameDisplay = '';
    authRole = '';
    users = [];
    auditEvents = [];
    adminNotice = '';
    adminError = '';
  }

  onMount(() => {
    fetch('/api/v1/health')
      .then(async (response) => {
        if (!response.ok) throw new Error('health');
        health = await response.json();
      })
      .catch(() => (healthError = true));
    void (async () => {
      try {
        const status = await fetch('/api/v1/auth/status').then((response) => response.json());
        setupRequired = status.setup_required;
        const response = await fetch('/api/v1/auth/me', { credentials: 'same-origin' });
        if (response.ok) {
          const user = await response.json();
          authUsernameDisplay = user.username;
          authRole = user.role;
          connected = true;
          await loadAdminData();
        }
      } catch { /* Keep the sign-in form available when the API is still starting. */ }
    })();
    const refreshTimer = setInterval(() => {
      if (connected && !loading) void loadAdminData();
    }, 5000);
    return () => {
      clearInterval(refreshTimer);
      consoleSocket?.close();
    };
  });
</script>

<svelte:head>
  <title>{activePage === 'overview' ? 'Overview' : activePage === 'servers' ? 'Servers' : activePage === 'nodes' ? 'Nodes' : activePage === 'users' ? 'Users' : 'Audit Logs'} · ElynFaaHost</title>
</svelte:head>

<div class="layout">
  <aside class="sidebar">
    <a class="brand" href="/" aria-label="ElynFaaHost home"><span class="brand-mark">E</span><span>ElynFaaHost</span></a>
    <div class="workspace"><span class="eyebrow">WORKSPACE</span><span class="workspace-name">Local panel</span><span class="online-dot"></span></div>
    <nav aria-label="Main navigation">
      {#each navItems.filter((item) => !['users', 'audit'].includes(item.id) || authRole === 'admin') as item}
        <button class="nav-item" class:active={activePage === item.id} on:click={() => (activePage = item.id)}><span class="nav-icon">{item.icon}</span>{item.label}</button>
      {/each}
      <div class="nav-item muted-nav" title="Planned for later phases"><span class="nav-icon">·</span>Monitoring</div>
    </nav>
    <div class="sidebar-footer"><span class="avatar">EF</span><span class="user"><strong>{authUsernameDisplay || 'Administrator'}</strong><small>{connected ? 'Panel connected' : 'Signed out'}</small></span><button class="more" on:click={forgetAdminSession} title="Sign out">···</button></div>
  </aside>

  <main>
    <header class="topbar"><div class="breadcrumbs">Workspace <span>/</span> {activePage[0].toUpperCase() + activePage.slice(1)}</div><div class="topbar-health"><i class:up={health?.status === 'ok'} class:down={healthError || health?.status === 'degraded'}></i>{#if healthError}API unavailable{:else if health}API {health.status} · DB {health.database}{:else}Connecting…{/if}</div></header>
    <div class="content">
      <div class="admin-connect panel">
        <div><strong>{setupRequired ? 'Initial administrator setup' : 'Panel sign in'}</strong><p>{setupRequired ? 'Buat akun admin pertama. Bootstrap token hanya diperlukan satu kali.' : 'Sign in with your panel account; the session is held in a secure HttpOnly cookie.'}</p></div>
        <form class="connect-form" on:submit|preventDefault={connectAdmin}>
          {#if setupRequired}<input type="password" autocomplete="off" bind:value={bootstrapToken} placeholder="Bootstrap token" aria-label="Bootstrap token" />{/if}
          <input autocomplete="username" bind:value={authUsername} placeholder="Username" aria-label="Username" />
          <input type="password" autocomplete={setupRequired ? 'new-password' : 'current-password'} bind:value={authPassword} placeholder="Password (12+ characters)" aria-label="Password" />
          <button class="primary-button" type="submit">{setupRequired ? 'Create admin and sign in' : 'Sign in'}</button>
          {#if connected}<button class="quiet-button" type="button" on:click={forgetAdminSession}>Sign out</button>{/if}
        </form>
      </div>
      {#if adminError}<div class="notice error" role="alert">{adminError}</div>{/if}
      {#if adminNotice}<div class="notice" role="status">{adminNotice}</div>{/if}

      {#if activePage === 'overview'}
        <div class="page-heading"><div><div class="eyebrow">SYSTEM OVERVIEW</div><h1>Overview</h1><p class="subheading">Node and server operations</p></div><div class="heading-actions"><button class="primary-button" disabled={!connected || authRole === 'readonly'} on:click={() => (showCreateServer = true)}>＋ Create server</button></div></div>
        <section class="stats" aria-label="Server summary">
          <article class="stat-card"><div class="stat-title">Total servers</div><strong>{connected ? servers.length : '—'}</strong><small>Registered in panel</small></article>
          <article class="stat-card"><div class="stat-title">Running</div><strong>{connected ? servers.filter((server) => server.status === 'running').length : '—'}</strong><small>Across all nodes</small></article>
          <article class="stat-card"><div class="stat-title">Online nodes</div><strong>{connected ? nodes.filter((node) => node.status === 'online').length : '—'}</strong><small>Heartbeat status</small></article>
          <article class="stat-card"><div class="stat-title">Other states</div><strong>{connected ? servers.filter((server) => server.status !== 'running').length : '—'}</strong><small>Installing, offline, or error</small></article>
        </section>
        <div class="section-row"><h2>Servers</h2><button class="quiet-button" on:click={() => (activePage = 'servers')}>View all →</button></div>
        {#if !connected}<article class="panel empty-state"><strong>Connect with the bootstrap token</strong><p>Admin access is required to load node and server data.</p></article>
        {:else if servers.length === 0}<article class="panel empty-state"><strong>No servers yet</strong><p>Register an online node, then create a server.</p></article>
        {:else}<section class="server-list panel">{#each servers.slice(0, 5) as server}<button class="server-row" on:click={() => openServer(server)}><span><strong>{server.name}</strong><small>{server.image}</small></span><span class="status-pill" class:running={server.status === 'running'}>{server.status}</span></button>{/each}</section>{/if}
      {:else if activePage === 'servers'}
        <div class="page-heading"><div><div class="eyebrow">SERVER MANAGEMENT</div><h1>Servers</h1><p class="subheading">Create and control node workloads.</p></div><button class="primary-button" disabled={!connected || authRole === 'readonly' || nodes.every((node) => node.status !== 'online')} on:click={() => (showCreateServer = true)}>＋ Create server</button></div>
        {#if !connected}<article class="panel empty-state"><strong>Connect with the bootstrap token</strong><p>Authenticate to list servers and issue lifecycle commands.</p></article>
        {:else if servers.length === 0}<article class="panel empty-state"><strong>No servers yet</strong><p>Use Create server to provision a container on an online node.</p></article>
        {:else}
          <section class="server-layout">
            <article class="panel server-list">{#each servers as server}<button class="server-row" class:selected={selectedServerId === server.id} on:click={() => openServer(server)}><span><strong>{server.name}</strong><small>{server.image}</small></span><span class="status-pill" class:running={server.status === 'running'}>{server.status}</span></button>{/each}</article>
            {#if selectedServer}
              <article class="panel server-detail">
                <div class="panel-heading"><div><h3>{selectedServer.name}</h3><p>{selectedServer.id}</p></div><span class="status-pill" class:running={selectedServer.status === 'running'}>{selectedServer.status}</span></div>
                <dl><dt>Node</dt><dd>{nodes.find((node) => node.node_id === selectedServer?.node_id)?.name ?? selectedServer.node_id}</dd><dt>Image</dt><dd>{selectedServer.image}</dd><dt>Memory limit</dt><dd>{Math.round(selectedServer.memory_bytes / 1024 / 1024)} MB</dd><dt>CPU limit</dt><dd>{selectedServer.cpu_millis} millicores</dd><dt>Process limit</dt><dd>{selectedServer.process_limit}</dd><dt>Live CPU</dt><dd>{selectedServer.metrics ? `${selectedServer.metrics.cpu_percent.toFixed(1)}%` : 'Waiting for sample'}</dd><dt>Live RAM</dt><dd>{selectedServer.metrics ? `${Math.round(selectedServer.metrics.memory_bytes / 1024 / 1024)} MB` : 'Waiting for sample'}</dd><dt>Network</dt><dd>{selectedServer.metrics ? `RX ${selectedServer.metrics.network_rx_bytes} B · TX ${selectedServer.metrics.network_tx_bytes} B` : 'Waiting for sample'}</dd><dt>Startup</dt><dd>{selectedServer.startup_command ?? 'Image default'}</dd><dt>Ports</dt><dd>{selectedServer.ports.map((port) => `${port.host_port} → ${port.container_port}/${port.protocol}`).join(', ') || 'None'}</dd></dl>
                <div class="metric-history"><div><strong>Resource history</strong><select aria-label="Metrics time range" bind:value={metricRange} on:change={() => loadMetricHistory(selectedServer?.id ?? '')}><option value="1m">1 minute</option><option value="5m">5 minutes</option><option value="1h">1 hour</option><option value="6h">6 hours</option><option value="24h">24 hours</option><option value="7d">7 days</option></select></div>{#if metricHistory.length > 1}<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-label="CPU and memory history"><polyline points={cpuPlot} /><polyline class="memory-line" points={memoryPlot} /></svg><small>CPU · {metricHistory.length} samples · {metricHistory[0].sampled_at} to {metricHistory[metricHistory.length - 1].sampled_at}</small>{:else}<small>Waiting for metric samples</small>{/if}</div>
                {#if selectedServer.last_error}<div class="notice error">{selectedServer.last_error}</div>{/if}
                {#if selectedServer.suspended_at}<div class="notice">Suspended since {new Date(selectedServer.suspended_at).toLocaleString()}{#if selectedServer.deletion_scheduled_at} · deletion scheduled for {new Date(selectedServer.deletion_scheduled_at).toLocaleString()}{/if}{#if selectedServer.deletion_in_progress} · deletion in progress{/if}</div>{/if}
                <div class="power-actions"><button class="quiet-button bordered" disabled={authRole === 'readonly' || selectedServer.suspended_at !== null || !['offline', 'error'].includes(selectedServer.status)} on:click={editServerConfig}>Edit config</button><button class="primary-button" disabled={authRole === 'readonly' || selectedServer.suspended_at !== null || (selectedServer.status !== 'offline' && selectedServer.status !== 'error')} on:click={() => powerServer('start')}>Start</button><button class="quiet-button bordered" disabled={authRole === 'readonly' || selectedServer.suspended_at !== null || selectedServer.status !== 'running'} on:click={() => powerServer('restart')}>Restart</button><button class="quiet-button bordered" disabled={authRole === 'readonly' || selectedServer.status !== 'running'} on:click={() => powerServer('stop')}>Stop</button><button class="danger-button" disabled={authRole === 'readonly' || selectedServer.status !== 'running'} on:click={() => powerServer('kill')}>Kill</button><button class="quiet-button bordered" disabled={authRole === 'readonly'} on:click={shareSelectedServer}>Share</button></div>
                {#if authRole === 'admin'}<div class="power-actions"><strong>Admin lifecycle</strong>{#if selectedServer.deletion_in_progress}<span>Deletion in progress…</span>{:else if selectedServer.suspended_at}<button class="primary-button" on:click={() => adminServerLifecycle('restore')}>Restore</button>{:else}<button class="quiet-button bordered" on:click={() => adminServerLifecycle('suspend')}>Suspend</button><button class="danger-button" on:click={() => adminServerLifecycle('delete')}>Delete in 5 days</button>{/if}<button class="danger-button" disabled={selectedServer.deletion_in_progress || nodes.find((node) => node.node_id === selectedServer?.node_id)?.status !== 'online'} on:click={() => adminServerLifecycle('force-delete')}>Force delete now</button></div>{/if}
              </article>
              <article class="panel backup-schedule-panel">
                <div class="panel-heading"><div><h3>Backup schedule</h3><p>Runs only when this server is offline and its node is online.</p></div></div>
                <div class="backup-schedule-controls"><label>Repeat every (hours)<input type="number" min="1" max="720" bind:value={backupIntervalHours} disabled={authRole === 'readonly'} /></label><label>Keep snapshots<input type="number" min="1" max="100" bind:value={backupRetentionCount} disabled={authRole === 'readonly'} /></label><button class="primary-button" disabled={authRole === 'readonly' || !Number.isInteger(Number(backupIntervalHours)) || Number(backupIntervalHours) < 1 || Number(backupIntervalHours) > 720 || !Number.isInteger(Number(backupRetentionCount)) || Number(backupRetentionCount) < 1 || Number(backupRetentionCount) > 100} on:click={saveBackupSchedule}>{backupSchedule ? 'Update schedule' : 'Set schedule'}</button>{#if backupSchedule}<button class="danger-button" disabled={authRole === 'readonly'} on:click={deleteBackupSchedule}>Remove</button>{/if}</div>
                {#if backupSchedule}<p class="subheading">Next run: {new Date(backupSchedule.next_run_at).toLocaleString()} · Keep {backupSchedule.retention_count} snapshots · Last result: {backupSchedule.last_status}{backupSchedule.last_run_at ? ` · ${new Date(backupSchedule.last_run_at).toLocaleString()}` : ''}</p>{:else}<p class="subheading">No recurring backup is scheduled.</p>{/if}
              </article>
              <article class="panel backup-schedule-panel">
                <div class="panel-heading"><div><h3>Databases</h3><p>MySQL/MariaDB server databases for this server.</p></div><button class="primary-button" disabled={authRole === 'readonly' || serverDatabases.length >= 5} on:click={createServerDatabase}>Create database</button></div>
                {#if newDatabasePassword}<div class="notice">Password (salin sekarang): <code>{newDatabasePassword}</code></div>{/if}
                {#if serverDatabases.length}<div class="file-entries">{#each serverDatabases as database}<div class="file-entry"><span><strong>{database.database_name}</strong><small>{database.database_user}@{database.host}:{database.port}</small></span><button class="danger-button" disabled={authRole === 'readonly'} on:click={() => deleteServerDatabase(database)}>Drop database</button></div>{/each}</div>{:else}<p class="subheading">No databases provisioned.</p>{/if}
                <p class="subheading">Passwords are shown once. Maximum 5 databases per server.</p>
              </article>
              <article class="panel console-panel">
                <div class="panel-heading"><div><h3>Console</h3><p><i class="console-dot" class:connected={consoleState === 'connected'}></i>{consoleState}</p></div><div class="console-actions"><input aria-label="Search console" placeholder="Search output" bind:value={consoleSearch} /><button class="quiet-button bordered" on:click={() => (consolePaused = !consolePaused)}>{consolePaused ? 'Resume scroll' : 'Pause scroll'}</button><button class="quiet-button bordered" on:click={() => (consoleEntries = [])}>Clear</button><button class="quiet-button bordered" disabled={selectedServer?.status !== 'running'} on:click={() => connectConsole(selectedServer?.id ?? '')}>Reconnect</button></div></div>
                <div class="console-output" bind:this={consoleElement} aria-live="off">{#each consoleEntries.filter((entry) => !consoleSearch || entry.line.toLowerCase().includes(consoleSearch.toLowerCase())) as entry}<div class:stderr={entry.stream === 'stderr'}><span>{entry.stream}</span>{entry.line}</div>{/each}{#if consoleEntries.length === 0}<p class="console-empty">Menunggu output dari node…</p>{/if}</div>
                <form class="console-input" on:submit={sendConsoleCommand}><span>$</span><input bind:value={consoleCommand} disabled={authRole === 'readonly' || selectedServer.status !== 'running'} maxlength="1024" placeholder="Send a command to the server console" aria-label="Console command" /><button class="primary-button" disabled={authRole === 'readonly' || selectedServer.status !== 'running' || !consoleCommand.trim()}>Send</button></form>
              </article>
              <article class="panel file-panel">
                <div class="panel-heading"><div><h3>Files & backups</h3><p>Streaming backups up to 100 GiB and 100,000 entries · server must be offline</p></div><div class="file-toolbar"><input aria-label="Directory path" placeholder="/" bind:value={filePath} /><button class="quiet-button bordered" disabled={filesBusy} on:click={() => listServerFiles()}>Load</button><button class="quiet-button bordered" disabled={filesBusy || !filePath} on:click={() => listServerFiles(filePath.split('/').slice(0, -1).join('/'))}>Up</button><button class="quiet-button bordered" disabled={filesBusy || authRole === 'readonly' || selectedServer.status !== 'offline'} on:click={createPersistentBackup}>Create backup</button><button class="quiet-button bordered" disabled={filesBusy || authRole === 'readonly'} on:click={createServerDirectory}>New directory</button><button class="quiet-button bordered" disabled={filesBusy || authRole === 'readonly'} on:click={archiveCurrentDirectory}>Create tar</button><label class="quiet-button bordered">Upload<input type="file" hidden disabled={filesBusy || authRole === 'readonly'} on:change={uploadServerFile} /></label></div></div>
                <div class="file-browser">
                  <div class="file-entries">{#if fileEntries.length === 0}<p class="console-empty">Load a directory to browse server files.</p>{/if}{#each fileEntries as entry}<div class="file-entry"><button class="file-entry-open" disabled={filesBusy || (entry.kind !== 'file' && entry.kind !== 'directory')} on:click={() => openServerFile(entry)}><span>{entry.kind === 'directory' ? '▸' : entry.kind === 'file' ? '·' : '×'} {entry.name}</span><small>{entry.kind === 'file' ? `${entry.size_bytes} bytes` : entry.kind}</small></button>{#if entry.kind === 'file' && filePath !== '.elyn_backups'}<button class="quiet-button bordered" disabled={filesBusy} on:click={() => downloadServerFile(entry)}>Download</button><button class="quiet-button bordered" disabled={filesBusy || authRole === 'readonly'} on:click={() => transferServerEntry('copy', entry)}>Copy</button>{/if}{#if entry.kind === 'file' && entry.name.toLowerCase().endsWith('.tar')}<button class="quiet-button bordered" disabled={filesBusy || authRole === 'readonly' || (filePath === '.elyn_backups' && selectedServer.status !== 'offline')} on:click={() => extractServerArchive(entry)}>{filePath === '.elyn_backups' ? 'Restore backup' : 'Extract'}</button>{/if}{#if (entry.kind === 'file' || entry.kind === 'directory') && filePath !== '.elyn_backups'}<button class="quiet-button bordered" disabled={filesBusy || authRole === 'readonly'} on:click={() => transferServerEntry('rename', entry)}>Rename</button><button class="quiet-button bordered" disabled={filesBusy || authRole === 'readonly'} on:click={() => transferServerEntry('move', entry)}>Move</button>{/if}<button class="danger-button" disabled={filesBusy || entry.kind === 'other'} on:click={() => deleteServerEntry(entry)}>{filePath === '.elyn_backups' ? 'Delete backup' : 'Delete'}</button></div>{/each}</div>
                  {#if openedFile}<div class="file-editor"><div class="file-editor-heading"><code>{openedFile}</code><button class="primary-button" disabled={filesBusy || authRole === 'readonly'} on:click={saveServerFile}>{filesBusy ? 'Working…' : 'Save'}</button></div><textarea aria-label="File contents" bind:value={fileContent} rows="14" spellcheck="false"></textarea></div>{/if}
                </div>
              </article>
            {/if}
          </section>
        {/if}
      {:else if activePage === 'nodes'}
        <div class="page-heading"><div><div class="eyebrow">INFRASTRUCTURE</div><h1>Nodes</h1><p class="subheading">Provision and check connected node daemons.</p></div><button class="primary-button" disabled={!connected || authRole !== 'admin'} on:click={() => (showRegisterNode = true)}>＋ Register node</button></div>
        {#if !connected}<article class="panel empty-state"><strong>Connect with the bootstrap token</strong><p>Admin access is required to provision nodes.</p></article>
        {:else if nodes.length === 0}<article class="panel empty-state"><strong>No nodes registered</strong><p>Register a node and configure its one-time credential on the daemon.</p></article>
        {:else}<section class="panel server-list">{#each nodes as node}<button class="server-row" class:selected={selectedNodeId === node.node_id} on:click={() => loadNodeMetricHistory(node.node_id)}><span><strong>{node.name}</strong><small>{node.node_id}{node.last_seen_at ? ` · seen ${node.last_seen_at}` : ''}{node.metrics ? ` · CPU ${node.metrics.cpu_percent.toFixed(0)}% · RAM ${Math.round(node.metrics.memory_used_bytes / 1048576)} / ${Math.round(node.metrics.memory_total_bytes / 1048576)} MB · load ${node.metrics.load_average[0].toFixed(2)}` : ''}</small></span><span class="status-pill" class:running={node.status === 'online'}>{node.status}</span></button>{/each}</section>{/if}
        {#if selectedNodeId && activePage === 'nodes'}<article class="panel metric-history"><div><strong>Node resource history</strong><select aria-label="Node metrics range" bind:value={metricRange} on:change={() => loadNodeMetricHistory(selectedNodeId, metricRange)}><option value="1m">1 minute</option><option value="5m">5 minutes</option><option value="1h">1 hour</option><option value="6h">6 hours</option><option value="24h">24 hours</option><option value="7d">7 days</option></select></div>{#if nodeMetricHistory.length > 1}<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-label="Node CPU and memory history"><polyline points={nodeCpuPlot} /><polyline class="memory-line" points={nodeMemoryPlot} /></svg><small>{nodeMetricHistory.length} samples · {nodeMetricHistory[0].sampled_at} to {nodeMetricHistory[nodeMetricHistory.length - 1].sampled_at}</small>{:else}<small>Waiting for metric samples</small>{/if}</article>{/if}
        {#if selectedNodeId && activePage === 'nodes'}<article class="panel allocation-panel"><div class="panel-heading"><div><h3>Network allocations</h3><p>Host ports reserved by servers on this node.</p></div></div>{#if nodeAllocations.length === 0}<p class="subheading">No host ports allocated.</p>{:else}<div class="allocation-list">{#each nodeAllocations as allocation}<div><span>{allocation.bind_address}:{allocation.host_port}/{allocation.protocol}</span><small>{allocation.server_name} · {allocation.server_id}</small></div>{/each}</div>{/if}</article>{/if}
        {#if newNodeCredential}<article class="panel credential-panel"><div><h3>Node token · shown once</h3><p>Set ELYNS_NODE_ID and ELYNS_NODE_TOKEN on the node daemon.</p></div><label>Node ID<input readonly value={newNodeCredential.node_id} /></label><label>Token<input readonly value={newNodeCredential.token} /></label><button class="quiet-button" on:click={() => (newNodeCredential = null)}>Dismiss</button></article>{/if}
      {:else if activePage === 'users'}
        <div class="page-heading"><div><div class="eyebrow">ACCESS CONTROL</div><h1>Users & Permissions</h1><p class="subheading">Manage panel accounts, roles, and active sessions.</p></div></div>
        {#if authRole !== 'admin'}<article class="panel empty-state"><strong>Administrator role required</strong></article>{:else}
          <form class="panel user-create-form" on:submit={createPanelUser}><label>Username<input bind:value={newUser.username} required minlength="3" maxlength="64" autocomplete="off" /></label><label>Temporary password<input type="password" bind:value={newUser.password} required minlength="12" autocomplete="new-password" /></label><label>Role<select bind:value={newUser.role}><option value="operator">Operator</option><option value="readonly">Read only</option><option value="admin">Administrator</option></select></label><button class="primary-button">Create user</button></form>
          <section class="panel user-list">{#each users as user}<div class="user-row"><span><strong>{user.username}</strong><small>{user.disabled ? 'Disabled' : `Created ${user.created_at}`}</small></span><select aria-label={`Role for ${user.username}`} value={user.role} disabled={user.disabled} on:change={(event) => changePanelUserRole(user.id, event.currentTarget.value)}><option value="admin">Administrator</option><option value="operator">Operator</option><option value="readonly">Read only</option></select><button class="quiet-button bordered" disabled={user.disabled} on:click={() => resetPanelUserPassword(user)}>Reset password</button><button class="danger-button" disabled={user.disabled || user.username === authUsernameDisplay} on:click={() => disablePanelUser(user)}>{user.disabled ? 'Disabled' : 'Disable'}</button></div>{/each}</section>
        {/if}
        <article class="panel">
          <div class="panel-heading"><div><h3>API tokens</h3><p>Scopes are capped by your account role. Tokens are stored as hashes and shown once.</p></div></div>
          <form class="user-create-form" on:submit={createApiToken}><label>Token name<input bind:value={apiTokenForm.name} required maxlength="64" /></label><label>Scope<select bind:value={apiTokenForm.scopes[0]}><option value="read">Read</option>{#if authRole === 'admin' || authRole === 'operator'}<option value="write">Write</option>{/if}{#if authRole === 'admin'}<option value="admin">Admin</option>{/if}</select></label><label>Expires in days<input type="number" min="1" max="365" bind:value={apiTokenForm.expires_in_days} /></label><button class="primary-button">Create token</button></form>
          {#if apiTokenSecret}<div class="notice">Copy this token now: <code>{apiTokenSecret}</code></div>{/if}
          <div class="user-list">{#each apiTokens as token}<div class="user-row"><span><strong>{token.name}</strong><small>{token.scopes.join(', ')} · {token.expires_at ? `expires ${token.expires_at}` : 'never expires'}</small></span><button class="danger-button" on:click={() => revokeApiToken(token)}>Revoke</button></div>{/each}</div>
        </article>
      {:else}
        <div class="page-heading"><div><div class="eyebrow">SECURITY</div><h1>Audit Logs</h1><p class="subheading">Recent account, node, server, console, and file operations.</p></div></div>
        {#if authRole !== 'admin'}<article class="panel empty-state"><strong>Administrator role required</strong></article>{:else}
          <section class="panel audit-list">{#if auditEvents.length === 0}<p class="console-empty">No audit events recorded yet.</p>{/if}{#each auditEvents as event}<div class="audit-row"><time>{event.created_at}</time><strong>{event.actor_username ?? 'System'}</strong><span>{event.action}</span><small>{event.resource_type}{event.resource_id ? ` · ${event.resource_id}` : ''}</small></div>{/each}</section>
        {/if}
      {/if}
      <footer>ELY N FAA HOST <span>·</span> PHASE 3 PREVIEW</footer>
    </div>
  </main>
</div>

{#if showCreateServer}
  <div class="modal-backdrop" role="presentation" on:click={(event) => event.target === event.currentTarget && (showCreateServer = false)}>
    <section class="modal panel" role="dialog" aria-modal="true" aria-labelledby="create-server-title">
      <div class="panel-heading"><div><h3 id="create-server-title">Create server</h3><p>Creates a constrained container on an online node.</p></div><button class="quiet-button" on:click={() => (showCreateServer = false)}>Close</button></div>
      <form class="form-grid" on:submit={createServer}>
        <label>Server name<input required maxlength="128" bind:value={serverForm.name} placeholder="survival-01" /></label>
        <label>Online node<select required bind:value={serverForm.node_id}>{#each nodes.filter((node) => node.status === 'online') as node}<option value={node.node_id}>{node.name}</option>{/each}</select></label>
        <label class="span-two">Server template<select bind:value={serverForm.template_id} on:change={() => applyServerTemplate(serverForm.template_id)}><option value="">Custom container</option>{#each serverTemplates as template}<option value={template.id}>{template.name}</option>{/each}</select>{#if serverTemplates.find((template) => template.id === serverForm.template_id)}<small>{serverTemplates.find((template) => template.id === serverForm.template_id)?.description}{#if serverTemplates.find((template) => template.id === serverForm.template_id)?.supported_versions.length} · Versions: {serverTemplates.find((template) => template.id === serverForm.template_id)?.supported_versions.join(', ')}{/if}</small>{/if}</label>
        <label class="span-two">Docker image<input required bind:value={serverForm.image} placeholder="registry/image:tag" /></label>
        <label>Memory (MB)<input type="number" min="64" max="1048576" required bind:value={serverForm.memory_mb} /></label>
        <label>CPU (millicores)<input type="number" min="100" max="64000" required bind:value={serverForm.cpu_millis} /></label>
        <label>Process limit<input type="number" min="1" max="65535" required bind:value={serverForm.process_limit} /></label>
        <label>Startup command<input bind:value={serverForm.startup_command} placeholder="Use image default" /></label>
        <label class="span-two">Environment variables (JSON)<textarea rows="4" required bind:value={serverForm.environment_json}></textarea></label>
        <label class="span-two">Port mappings (JSON)<textarea rows="4" required bind:value={serverForm.ports_json}></textarea></label>
        <div class="span-two modal-actions"><button class="quiet-button bordered" type="button" on:click={() => (showCreateServer = false)}>Cancel</button><button class="primary-button" type="submit">Create and queue</button></div>
      </form>
    </section>
  </div>
{/if}

{#if showEditConfig}
  <div class="modal-backdrop" role="presentation" on:click={(event) => event.target === event.currentTarget && (showEditConfig = false)}>
    <section class="modal panel" role="dialog" aria-modal="true" aria-labelledby="edit-config-title">
      <div class="panel-heading"><div><h3 id="edit-config-title">Edit server configuration</h3><p>Only available offline. The container is recreated; server data stays in its directory.</p></div><button class="quiet-button" on:click={() => (showEditConfig = false)}>Close</button></div>
      <form class="form-grid" on:submit={saveServerConfig}>
        <label class="span-two">Docker image<input required bind:value={configForm.image} /></label>
        <label>Memory (MB)<input type="number" min="64" required bind:value={configForm.memory_mb} /></label>
        <label>CPU (millicores)<input type="number" min="100" required bind:value={configForm.cpu_millis} /></label>
        <label>Process limit<input type="number" min="1" required bind:value={configForm.process_limit} /></label>
        <label>Startup command<input bind:value={configForm.startup_command} /></label>
        <label class="span-two">Environment (JSON)<textarea rows="5" required bind:value={configForm.environment_json}></textarea></label>
        <label class="span-two">Port mappings (JSON)<textarea rows="5" required bind:value={configForm.ports_json}></textarea></label>
        <div class="modal-actions span-two"><button type="button" class="quiet-button bordered" on:click={() => (showEditConfig = false)}>Cancel</button><button class="primary-button" disabled={loading}>Apply configuration</button></div>
      </form>
    </section>
  </div>
{/if}

{#if showRegisterNode}
  <div class="modal-backdrop" role="presentation" on:click={(event) => event.target === event.currentTarget && (showRegisterNode = false)}>
    <section class="modal panel compact-modal" role="dialog" aria-modal="true" aria-labelledby="register-node-title">
      <div class="panel-heading"><div><h3 id="register-node-title">Register node</h3><p>A new node token is returned once.</p></div><button class="quiet-button" on:click={() => (showRegisterNode = false)}>Close</button></div>
      <form class="form-grid" on:submit={registerNode}><label class="span-two">Node name<input required maxlength="128" bind:value={newNodeName} placeholder="node-01" /></label><div class="span-two modal-actions"><button class="quiet-button bordered" type="button" on:click={() => (showRegisterNode = false)}>Cancel</button><button class="primary-button" type="submit">Register</button></div></form>
    </section>
  </div>
{/if}
