<script lang="ts">
  import { onMount } from 'svelte';

  const sections = ['Overview', 'Servers', 'Nodes', 'Monitoring', 'Backups', 'Schedules', 'Audit Logs', 'Settings'];
  type HealthResponse = { status: 'ok' | 'degraded'; database: 'ok' | 'error' };
  let health: HealthResponse | null = null;
  let healthError = false;

  onMount(async () => {
    try {
      const response = await fetch('/api/v1/health');
      if (!response.ok) throw new Error(`Health request failed (${response.status})`);
      health = await response.json();
    } catch {
      healthError = true;
    }
  });
</script>

<svelte:head>
  <title>Overview · ElynFaaHost</title>
</svelte:head>

<div class="layout">
  <aside class="sidebar">
    <a class="brand" href="/" aria-label="ElynFaaHost home"><span class="brand-mark">E</span><span>ElynFaaHost</span></a>
    <div class="workspace"><span class="eyebrow">WORKSPACE</span><span class="workspace-name">Local panel</span><span class="online-dot"></span></div>
    <nav aria-label="Main navigation">
      {#each sections as section, i}
        <div class="nav-item" class:active={i === 0} aria-current={i === 0 ? 'page' : undefined} title={i === 0 ? undefined : 'Planned for a later milestone'}>{#if i === 0}<span class="nav-icon">◫</span>{:else}<span class="nav-icon">·</span>{/if}{section}</div>
      {/each}
    </nav>
    <div class="sidebar-footer"><span class="avatar">EF</span><span class="user"><strong>Administrator</strong><small>Local development</small></span><span class="more">···</span></div>
  </aside>

  <main>
    <header class="topbar"><div class="breadcrumbs">Workspace <span>/</span> Overview</div><button class="search" aria-label="Search" disabled title="Search is planned for a later milestone">⌕ <span>Search</span><kbd>Ctrl K</kbd></button><button class="icon-button" aria-label="Notifications" disabled title="Notifications are planned for a later milestone">♧</button></header>
    <div class="content">
      <div class="page-heading"><div><div class="eyebrow">SYSTEM OVERVIEW</div><h1>Overview</h1><p class="subheading">Monitor your game server infrastructure.</p></div><div class="heading-actions"><span class="refresh-label"><i class:up={health?.status === 'ok'} class:down={healthError || health?.status === 'degraded'}></i>{#if healthError}API unavailable{:else if health}API {health.status} · DB {health.database}{:else}Connecting to API…{/if}</span><button class="primary-button" disabled title="Server provisioning is planned for a later milestone">＋ Create server</button></div></div>

      <section class="stats" aria-label="Server summary">
        <article class="stat-card"><div class="stat-title">Total servers <span>↗</span></div><strong>—</strong><small>No servers yet</small></article>
        <article class="stat-card"><div class="stat-title">Running <span class="green">●</span></div><strong>—</strong><small>Across all nodes</small></article>
        <article class="stat-card"><div class="stat-title">CPU usage <span>⌁</span></div><strong>—</strong><small>Node metrics unavailable</small></article>
        <article class="stat-card"><div class="stat-title">Memory <span>▤</span></div><strong>—</strong><small>Node metrics unavailable</small></article>
      </section>

      <div class="section-row"><h2>Infrastructure</h2><span class="muted">Updated just now</span></div>
      <section class="panels">
        <article class="panel node-panel"><div class="panel-heading"><div><h3>Nodes</h3><p>Infrastructure health</p></div><button class="quiet-button" disabled>View all <span>→</span></button></div><div class="empty-state"><div class="empty-icon">⌘</div><strong>No nodes registered</strong><p>Register a node to start managing game servers.</p></div></article>
        <article class="panel"><div class="panel-heading"><div><h3>Resource usage</h3><p>Across all nodes</p></div><span class="muted">Last hour⌄</span></div><div class="chart-empty"><div class="chart-lines"></div><span>Metrics will appear when a node is connected.</span></div><div class="legend"><span><i class="blue"></i>CPU</span><span><i class="purple"></i>Memory</span></div></article>
      </section>
      <section class="panel activity"><div class="panel-heading"><div><h3>Recent activity</h3><p>Latest events across your infrastructure</p></div><button class="quiet-button" disabled>View logs <span>→</span></button></div><div class="activity-empty">No recent activity</div></section>
      <footer>ELY N FAA HOST <span>·</span> FOUNDATION PREVIEW</footer>
    </div>
  </main>
</div>
