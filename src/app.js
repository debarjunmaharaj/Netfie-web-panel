const invoke = window.__TAURI__?.core?.invoke;
const appWindow = window.__TAURI__?.window?.getCurrentWindow?.();

let snap = null;
let currentFmDir = '';
let currentEditPath = '';
let selectedMailIdx = 0;
const cpuHistory = [];

async function call(cmd, args = {}) {
  if (!invoke) return null;
  try {
    return await invoke(cmd, args);
  } catch (err) {
    showToast(typeof err === 'string' ? err : err?.message || 'Operation failed');
    return null;
  }
}

function escapeHtml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function showToast(msg) {
  const box = document.getElementById('toastContainer');
  const el = document.createElement('div');
  el.className = 'toast';
  el.textContent = msg;
  box.appendChild(el);
  setTimeout(() => el.remove(), 3000);
}

function openView(id) {
  document.querySelectorAll('.nav-item').forEach(b => b.classList.toggle('active', b.dataset.view === id));
  document.querySelectorAll('.page-view').forEach(v => v.classList.toggle('active', v.id === 'view-' + id));
  if (id === 'dashboard') drawChart();
  if (id === 'files') loadFmDir(currentFmDir);
  if (id === 'logs') refreshLogsView();
}

function openModal(id) { document.getElementById(id).classList.add('show'); }
function closeModal(id) { document.getElementById(id).classList.remove('show'); }

function render() {
  if (!snap) return;

  const activeCount = snap.services.filter(s => s.state === 'running').length;
  const grid = document.getElementById('servicesGrid');
  grid.innerHTML = snap.services.map(s => {
    const running = s.state === 'running';
    const statusText = running ? `PID ${s.pid || '?'}` : (s.installed ? 'Stopped' : 'Not installed');
    return `
      <div class="svc-card ${running ? s.cls : ''}">
        <div class="svc-top">
          <div class="svc-name">${escapeHtml(s.name)}</div>
          <label class="switch">
            <input type="checkbox" ${running ? 'checked' : ''} data-toggle-svc="${escapeHtml(s.id)}">
            <span class="slider"></span>
          </label>
        </div>
        <div class="svc-meta">
          <span>Port: ${escapeHtml(s.port)}</span>
          <span>${escapeHtml(statusText)}</span>
        </div>
        <div class="svc-foot">
          <span>${running ? (s.ram_mb + ' MB') : (s.installed ? 'Ready' : 'Setup')}</span>
          <div style="display:flex; gap:4px;">
            <button class="svc-btn" data-cfg-svc="${escapeHtml(s.id)}" title="Open config">Cfg</button>
            <button class="svc-btn" data-restart-svc="${escapeHtml(s.id)}" title="Restart">↻</button>
            <button class="svc-btn" data-open-view="logs">Logs</button>
          </div>
        </div>
      </div>
    `;
  }).join('');

  grid.querySelectorAll('[data-toggle-svc]').forEach(el => {
    el.addEventListener('change', async () => {
      const next = await call('toggle_service', { id: el.dataset.toggleSvc });
      if (next) { snap = next; }
      render();
    });
  });
  grid.querySelectorAll('[data-restart-svc]').forEach(el => {
    el.addEventListener('click', async () => {
      const next = await call('restart_service', { id: el.dataset.restartSvc });
      if (next) { snap = next; render(); showToast('Service restarted'); }
    });
  });
  grid.querySelectorAll('[data-cfg-svc]').forEach(el => {
    el.addEventListener('click', () => call('open_service_config', { id: el.dataset.cfgSvc }));
  });
  grid.querySelectorAll('[data-open-view]').forEach(el => {
    el.addEventListener('click', () => openView(el.dataset.openView));
  });

  // Sidebar / Status bar / Metrics
  document.getElementById('runningCounter').textContent = `${activeCount}/${snap.services.length} active`;
  document.getElementById('activeVal').textContent = `${activeCount}/${snap.services.length}`;
  document.getElementById('totalRamSidebar').textContent = `${snap.metrics.host_ram_used_mb} MB`;
  const masterBtn = document.getElementById('masterToggleBtn');
  masterBtn.classList.toggle('running', activeCount > 0);
  masterBtn.textContent = activeCount > 0 ? '■ Stop All Services' : '▶ Start All Services';

  document.getElementById('globalStatusDot').style.background = activeCount > 0 ? 'var(--green)' : 'var(--text-secondary)';
  document.getElementById('globalStatusText').textContent = activeCount > 0 ? 'Stack Running' : 'Idle';
  document.getElementById('healthLabel').textContent = activeCount > 0 ? 'Active' : 'Idle';
  document.getElementById('healthSub').textContent = `${activeCount}/${snap.services.length} services running`;
  document.getElementById('heroPhpPill').textContent = `PHP ${snap.settings.global_php} FastCGI`;
  document.getElementById('statusPhp').textContent = `PHP ${snap.settings.global_php} FastCGI`;
  document.getElementById('heroRootPill').textContent = `${snap.settings.root_dir}\\www`;
  document.getElementById('statusRoot').textContent = `${snap.settings.root_dir}\\www`;
  document.getElementById('setRootLabel').textContent = snap.settings.root_dir;
  document.getElementById('setStartWin').checked = snap.settings.start_with_windows;
  document.getElementById('setHostsSync').checked = snap.settings.hosts_sync;

  document.getElementById('cpuVal').textContent = `${snap.metrics.cpu_percent.toFixed(1)}%`;
  document.getElementById('ramVal').textContent = `${(snap.metrics.host_ram_used_mb / 1024).toFixed(1)}/${(snap.metrics.host_ram_total_mb / 1024).toFixed(0)} GB`;
  document.getElementById('diskVal').textContent = `${snap.metrics.disk_free_gb} GB`;
  const sec = snap.metrics.uptime_secs;
  document.getElementById('uptimeLabel').textContent = `Uptime: ${String(Math.floor(sec / 3600)).padStart(2, '0')}:${String(Math.floor((sec % 3600) / 60)).padStart(2, '0')}:${String(sec % 60).padStart(2, '0')}`;

  cpuHistory.push(Math.max(1, Math.min(100, snap.metrics.cpu_percent)));
  if (cpuHistory.length > 24) cpuHistory.shift();
  drawChart();

  // Sites
  renderSites(document.getElementById('globalSearch').value);

  // Databases
  const dbBody = document.getElementById('dbTableBody');
  dbBody.innerHTML = snap.databases.map(d => `
    <tr>
      <td><strong>${escapeHtml(d.name)}</strong></td>
      <td><code>${escapeHtml(d.user)}</code></td>
      <td style="display:flex; gap:5px;">
        <button class="btn sm" data-db-export="${escapeHtml(d.name)}">Export .sql</button>
        <button class="btn sm" data-db-drop="${escapeHtml(d.name)}">Drop</button>
      </td>
    </tr>
  `).join('') || `<tr><td colspan="3" style="text-align:center; color:var(--text-secondary);">No databases yet. Click + New Database.</td></tr>`;
  dbBody.querySelectorAll('[data-db-export]').forEach(el => {
    el.addEventListener('click', async () => {
      const path = await call('export_database', { name: el.dataset.dbExport });
      if (path) showToast(`Exported to ${path}`);
    });
  });
  dbBody.querySelectorAll('[data-db-drop]').forEach(el => {
    el.addEventListener('click', async () => {
      const name = el.dataset.dbDrop;
      if (window.prompt(`Type "${name}" to confirm dropping database:`) !== name) return;
      const next = await call('drop_database', { name });
      if (next) { snap = next; render(); showToast(`Dropped ${name}`); }
    });
  });

  // PHP Extensions & Directives
  const extList = document.getElementById('phpExtList');
  if (snap.php_extensions.length) {
    extList.innerHTML = snap.php_extensions.map(e => `
      <div class="env-row" style="background:var(--bg-muted); padding:7px 10px; border-radius:8px; margin:0;">
        <strong style="font-size:12px;">php_${escapeHtml(e.name)}.dll</strong>
        <label class="switch">
          <input type="checkbox" ${e.enabled ? 'checked' : ''} data-php-ext="${escapeHtml(e.name)}">
          <span class="slider"></span>
        </label>
      </div>
    `).join('');
    extList.querySelectorAll('[data-php-ext]').forEach(el => {
      el.addEventListener('change', async () => {
        const next = await call('toggle_php_extension', { name: el.dataset.phpExt, enabled: el.checked });
        if (next) { snap = next; render(); showToast(`Updated ${el.dataset.phpExt}`); }
      });
    });
  } else {
    extList.innerHTML = `<div class="sec-sub" style="grid-column:1/-1;">No PHP extensions detected yet. Install PHP into <code>${escapeHtml(snap.settings.root_dir)}\\bin\\php\\${escapeHtml(snap.settings.global_php)}</code>.</div>`;
  }
  document.getElementById('iniMemory').value = snap.php_directives.memory_limit;
  document.getElementById('iniUpload').value = snap.php_directives.upload_max_filesize;
  document.getElementById('iniExec').value = snap.php_directives.max_execution_time;
  document.getElementById('iniOpcache').value = snap.php_directives.opcache_enable;

  // Ports table & tags
  document.getElementById('portList').innerHTML = snap.ports.map(p =>
    `<span class="port-tag ${p.in_use ? 'open' : ''}">:${p.port} ${escapeHtml(p.label)}</span>`
  ).join('');
  document.getElementById('portsTableBody').innerHTML = snap.ports.map(p => `
    <tr>
      <td><code>:${p.port}</code></td>
      <td>${escapeHtml(p.label)}</td>
      <td>${p.in_use ? '<span class="badge-ok">In Use</span>' : '<span class="badge-php">Free</span>'}</td>
      <td>${escapeHtml(p.process_name || '—')}</td>
      <td>${p.pid ?? '—'}</td>
    </tr>
  `).join('');

  // Runtimes
  document.getElementById('runtimesTableBody').innerHTML = snap.runtimes.map(r => `
    <tr>
      <td><strong>${escapeHtml(r.name)}</strong></td>
      <td>${escapeHtml(r.version)}</td>
      <td>${r.installed ? '<span class="badge-ok">Installed</span>' : '<span class="badge-php">Not installed</span>'}</td>
      <td><code>${escapeHtml(r.install_dir)}</code></td>
    </tr>
  `).join('');

  // Mail Catcher
  document.getElementById('mailCountBadge').textContent = snap.emails.length;
  const mailBody = document.getElementById('mailTableBody');
  mailBody.innerHTML = snap.emails.map((m, i) => `
    <tr style="cursor:pointer;" data-mail-idx="${i}">
      <td>${escapeHtml(m.to)}</td>
      <td><strong>${escapeHtml(m.subject)}</strong></td>
      <td>${escapeHtml(m.time)}</td>
    </tr>
  `).join('') || `<tr><td colspan="3" style="text-align:center; color:var(--text-secondary);">Waiting for SMTP mail on 127.0.0.1:${snap.settings.smtp_port}</td></tr>`;
  mailBody.querySelectorAll('[data-mail-idx]').forEach(el => {
    el.addEventListener('click', () => { selectedMailIdx = Number(el.dataset.mailIdx); renderMailPreview(); });
  });
  renderMailPreview();

  // Cron & Backups
  const cronBody = document.getElementById('cronTableBody');
  cronBody.innerHTML = snap.cron_jobs.map(j => `
    <tr>
      <td><code>${escapeHtml(j.schedule)}</code></td>
      <td><code>${escapeHtml(j.command)}</code></td>
      <td>${escapeHtml(j.last_run)}</td>
      <td>${escapeHtml(j.last_status)}</td>
      <td><button class="btn sm" data-run-cron="${j.id}">Run Now</button></td>
    </tr>
  `).join('') || `<tr><td colspan="5" style="text-align:center; color:var(--text-secondary);">No cron jobs yet.</td></tr>`;
  cronBody.querySelectorAll('[data-run-cron]').forEach(el => {
    el.addEventListener('click', async () => {
      const next = await call('run_cron', { id: Number(el.dataset.runCron) });
      if (next) { snap = next; render(); showToast('Cron executed'); }
    });
  });

  document.getElementById('backupsTableBody').innerHTML = snap.backups.map(b => `
    <tr>
      <td><strong>${escapeHtml(b.label)}</strong></td>
      <td>${b.size_kb} KB</td>
      <td><code>${escapeHtml(b.sha256.slice(0, 14))}…</code></td>
      <td>${escapeHtml(b.created_at)}</td>
    </tr>
  `).join('') || `<tr><td colspan="4" style="text-align:center; color:var(--text-secondary);">No backups created yet.</td></tr>`;

  // Event Feed
  document.getElementById('activityList').innerHTML = snap.activities.slice(0, 5).map(a => `
    <div class="feed-item">
      <span class="dot-ind" style="background:${escapeHtml(a.color)}"></span>
      <div><div style="font-weight:600;">${escapeHtml(a.text)}</div><div class="sec-sub">${escapeHtml(a.time)}</div></div>
    </div>
  `).join('');

  if (document.getElementById('logSourceSelect').value === 'events') {
    const logBox = document.getElementById('terminalLog');
    logBox.innerHTML = snap.logs.map(l => {
      const cls = l.level === 'ok' ? 't-ok' : l.level === 'warn' ? 't-warn' : 't-err';
      return `<div><span class="t-time">[${escapeHtml(l.time)}]</span> <span class="${cls}">${escapeHtml(l.message)}</span></div>`;
    }).join('');
    logBox.scrollTop = logBox.scrollHeight;
  }
}

function renderSites(q = '') {
  if (!snap) return;
  const list = snap.sites.filter(s => s.domain.toLowerCase().includes(q.toLowerCase()));
  document.getElementById('siteCountBadge').textContent = snap.sites.length;

  document.getElementById('dashboardSitesGrid').innerHTML = list.map(s => `
    <div class="site-card">
      <div style="display:flex; justify-content:space-between; align-items:center;">
        <strong style="font-size:13px;">${escapeHtml(s.domain)}</strong>
        <span class="badge-php">${escapeHtml(s.php_version)}</span>
      </div>
      <div class="site-path" title="${escapeHtml(s.root_path)}">${escapeHtml(s.root_path)}</div>
      <div style="display:flex; gap:5px;">
        <button class="btn sm" data-open-url="http://${escapeHtml(s.domain)}">Open</button>
        <button class="btn sm" data-open-folder="${escapeHtml(s.root_path)}">Folder</button>
      </div>
    </div>
  `).join('');

  const domBody = document.getElementById('domainsTableBody');
  domBody.innerHTML = list.map(s => `
    <tr>
      <td><strong>http://${escapeHtml(s.domain)}</strong></td>
      <td><code>${escapeHtml(s.root_path)}</code></td>
      <td><span class="badge-php">${escapeHtml(s.php_version)}</span></td>
      <td>${escapeHtml(s.preset)}</td>
      <td style="display:flex; gap:5px;">
        <button class="btn sm" data-open-url="http://${escapeHtml(s.domain)}">Open</button>
        <button class="btn sm" data-open-folder="${escapeHtml(s.root_path)}">Folder</button>
        ${s.domain !== 'localhost' ? `<button class="btn sm" data-del-site="${s.id}">Delete</button>` : ''}
      </td>
    </tr>
  `).join('');

  document.querySelectorAll('[data-open-url]').forEach(el => {
    el.addEventListener('click', () => call('open_url', { url: el.dataset.openUrl }));
  });
  document.querySelectorAll('[data-open-folder]').forEach(el => {
    el.addEventListener('click', () => call('open_explorer', { target: el.dataset.openFolder }));
  });
  domBody.querySelectorAll('[data-del-site]').forEach(el => {
    el.addEventListener('click', async () => {
      const next = await call('delete_site', { id: Number(el.dataset.delSite) });
      if (next) { snap = next; render(); showToast('Site removed'); }
    });
  });
}

async function loadFmDir(relDir) {
  currentFmDir = relDir;
  const root = snap?.settings?.root_dir || 'C:\\Netfie';
  document.getElementById('fmPathLabel').textContent = relDir ? `${root}\\www\\${relDir.replace(/\//g, '\\')}` : `${root}\\www`;
  const entries = await call('fs_list', { relDir });
  if (!entries) return;
  const body = document.getElementById('filesTableBody');
  body.innerHTML = entries.map(e => `
    <tr>
      <td><strong>${e.is_dir ? '📁 ' : '📄 '}${escapeHtml(e.name)}</strong></td>
      <td>${escapeHtml(e.kind)}</td>
      <td>${escapeHtml(e.size)}</td>
      <td>${escapeHtml(e.modified)}</td>
      <td style="display:flex; gap:5px;">
        ${e.is_dir
          ? `<button class="btn sm" data-fm-open="${escapeHtml(e.rel_path)}">Open</button>`
          : `<button class="btn sm" data-fm-edit="${escapeHtml(e.rel_path)}">Edit</button>`}
        <button class="btn sm" data-fm-ren="${escapeHtml(e.rel_path)}">Rename</button>
        <button class="btn sm" data-fm-del="${escapeHtml(e.rel_path)}">Delete</button>
      </td>
    </tr>
  `).join('') || `<tr><td colspan="5" style="text-align:center; color:var(--text-secondary);">Empty folder</td></tr>`;

  body.querySelectorAll('[data-fm-open]').forEach(el => el.addEventListener('click', () => loadFmDir(el.dataset.fmOpen)));
  body.querySelectorAll('[data-fm-edit]').forEach(el => {
    el.addEventListener('click', async () => {
      const content = await call('fs_read', { relPath: el.dataset.fmEdit });
      if (content !== null) {
        currentEditPath = el.dataset.fmEdit;
        document.getElementById('editingFileName').textContent = `Editing: ${currentEditPath}`;
        document.getElementById('fileEditorArea').value = content;
      }
    });
  });
  body.querySelectorAll('[data-fm-ren]').forEach(el => {
    el.addEventListener('click', async () => {
      const newName = window.prompt('New name:');
      if (!newName) return;
      await call('fs_rename', { oldRel: el.dataset.fmRen, newName });
      loadFmDir(currentFmDir);
    });
  });
  body.querySelectorAll('[data-fm-del]').forEach(el => {
    el.addEventListener('click', async () => {
      if (!window.confirm(`Delete "${el.dataset.fmDel}"?`)) return;
      await call('fs_delete', { relPath: el.dataset.fmDel });
      loadFmDir(currentFmDir);
    });
  });
}

function renderMailPreview() {
  const m = snap?.emails[selectedMailIdx] || snap?.emails[0];
  document.getElementById('mailPreviewSubject').textContent = m ? m.subject : 'No messages captured yet';
  document.getElementById('mailPreviewMeta').textContent = m ? `From: ${m.sender} → To: ${m.to} • ${m.time}` : 'Point any local app SMTP to 127.0.0.1:1025.';
  document.getElementById('mailPreviewBody').textContent = m ? m.body : '';
}

async function refreshLogsView() {
  const source = document.getElementById('logSourceSelect').value;
  if (source === 'events') { render(); return; }
  const lines = await call('read_log_tail', { source });
  const logBox = document.getElementById('terminalLog');
  logBox.innerHTML = (lines && lines.length)
    ? lines.map(l => `<div>${escapeHtml(l)}</div>`).join('')
    : `<div class="t-time">Log file is empty or not created yet.</div>`;
  logBox.scrollTop = logBox.scrollHeight;
}

function drawChart() {
  const canvas = document.getElementById('telemetryChart');
  if (!canvas || !canvas.parentElement.clientWidth || cpuHistory.length < 2) return;
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.parentElement.clientWidth;
  const h = canvas.parentElement.clientHeight;
  canvas.width = w * dpr;
  canvas.height = h * dpr;
  const ctx = canvas.getContext('2d');
  ctx.scale(dpr, dpr);
  const step = w / Math.max(1, cpuHistory.length - 1);
  const pts = cpuHistory.map((v, i) => ({ x: i * step, y: h - (v / 100) * (h - 14) - 7 }));
  ctx.clearRect(0, 0, w, h);
  const grad = ctx.createLinearGradient(0, 0, 0, h);
  grad.addColorStop(0, 'rgba(99, 68, 245, 0.24)');
  grad.addColorStop(1, 'rgba(99, 68, 245, 0.0)');
  ctx.beginPath();
  ctx.moveTo(pts[0].x, h);
  pts.forEach(p => ctx.lineTo(p.x, p.y));
  ctx.lineTo(pts[pts.length - 1].x, h);
  ctx.closePath();
  ctx.fillStyle = grad;
  ctx.fill();
  ctx.beginPath();
  pts.forEach((p, i) => (i === 0 ? ctx.moveTo(p.x, p.y) : ctx.lineTo(p.x, p.y)));
  ctx.strokeStyle = '#6344f5';
  ctx.lineWidth = 2.2;
  ctx.stroke();
}

// Wire controls
document.querySelectorAll('.nav-item').forEach(btn => btn.addEventListener('click', () => openView(btn.dataset.view)));
document.querySelectorAll('[data-open-view]').forEach(btn => btn.addEventListener('click', () => openView(btn.dataset.openView)));
document.querySelectorAll('[data-close-modal]').forEach(btn => btn.addEventListener('click', () => closeModal(btn.dataset.closeModal)));

['btnNewSiteTop', 'btnNewSiteDash', 'btnNewSiteDomain'].forEach(id => document.getElementById(id).addEventListener('click', () => openModal('newSiteModal')));
document.getElementById('btnNewDb').addEventListener('click', () => openModal('newDbModal'));
document.getElementById('btnNewCron').addEventListener('click', () => openModal('newCronModal'));

document.getElementById('winMin').addEventListener('click', () => appWindow?.minimize());
document.getElementById('winMax').addEventListener('click', () => appWindow?.toggleMaximize());
document.getElementById('winClose').addEventListener('click', () => appWindow?.close());

document.getElementById('btnOpenShellTop').addEventListener('click', () => call('open_shell'));
document.getElementById('btnOpenShellLogs').addEventListener('click', () => call('open_shell'));
document.getElementById('btnOpenWwwTop').addEventListener('click', () => call('open_explorer', { target: 'www' }));
document.getElementById('btnDashOpenLocalhost').addEventListener('click', () => call('open_url', { url: 'http://localhost' }));
document.getElementById('btnOpenRootDir').addEventListener('click', () => call('open_explorer', { target: 'root' }));
document.getElementById('btnOpenConfDir').addEventListener('click', () => call('open_explorer', { target: 'conf' }));
document.getElementById('btnOpenBackups').addEventListener('click', () => call('open_explorer', { target: 'backups' }));
document.getElementById('btnOpenBinFolder').addEventListener('click', () => call('open_explorer', { target: `${snap?.settings?.root_dir || 'C:\\Netfie'}\\bin` }));
document.getElementById('btnOpenPhpIniNotepad').addEventListener('click', () => call('open_service_config', { id: 'php' }));

document.getElementById('masterToggleBtn').addEventListener('click', async () => {
  const anyOn = snap?.services.some(s => s.state === 'running');
  const next = await call('set_all_services', { running: !anyOn });
  if (next) { snap = next; render(); }
});

document.getElementById('btnConfirmCreateSite').addEventListener('click', async () => {
  const domain = document.getElementById('newDomainInput').value.trim();
  const phpVersion = document.getElementById('newSitePhp').value;
  const preset = document.getElementById('newSitePreset').value;
  const next = await call('create_site', { domain, phpVersion, preset });
  if (next) {
    snap = next;
    document.getElementById('newDomainInput').value = '';
    closeModal('newSiteModal');
    render();
    showToast(`Created ${domain}`);
  }
});

document.getElementById('btnTestNginx').addEventListener('click', async () => {
  const msg = await call('test_nginx');
  if (msg) showToast(msg);
});
document.getElementById('btnSyncHosts').addEventListener('click', async () => {
  const next = await call('sync_hosts');
  if (next) { snap = next; render(); showToast('Hosts file synced'); }
});

document.getElementById('btnConfirmCreateDb').addEventListener('click', async () => {
  const name = document.getElementById('newDbInput').value.trim();
  const next = await call('create_database', { name });
  if (next) { snap = next; document.getElementById('newDbInput').value = ''; closeModal('newDbModal'); render(); showToast(`Created ${name}`); }
});

document.getElementById('btnRunSql').addEventListener('click', async () => {
  const sql = document.getElementById('sqlEditor').value;
  const out = await call('run_sql', { sql });
  document.getElementById('sqlOutput').textContent = out || '(No output or MariaDB not installed)';
});

document.getElementById('btnFmUp').addEventListener('click', () => {
  if (!currentFmDir) return;
  const parts = currentFmDir.split('/').filter(Boolean);
  parts.pop();
  loadFmDir(parts.join('/'));
});
document.getElementById('btnFmRefresh').addEventListener('click', () => loadFmDir(currentFmDir));
document.getElementById('btnFmExplorer').addEventListener('click', () => call('open_explorer', { target: 'www' }));
document.getElementById('btnFmMkdir').addEventListener('click', async () => {
  const name = window.prompt('New folder name:');
  if (!name) return;
  await call('fs_mkdir', { relPath: currentFmDir ? `${currentFmDir}/${name}` : name });
  loadFmDir(currentFmDir);
});
document.getElementById('btnAddFile').addEventListener('click', async () => {
  const name = window.prompt('New file name (e.g. test.php):');
  if (!name) return;
  const relPath = currentFmDir ? `${currentFmDir}/${name}` : name;
  await call('fs_write', { relPath, content: '<?php\n' });
  loadFmDir(currentFmDir);
});
document.getElementById('btnSaveFile').addEventListener('click', async () => {
  if (!currentEditPath) return showToast('Select a file first');
  await call('fs_write', { relPath: currentEditPath, content: document.getElementById('fileEditorArea').value });
  showToast(`Saved ${currentEditPath}`);
  loadFmDir(currentFmDir);
});
document.getElementById('btnFmZip').addEventListener('click', async () => {
  const next = await call('create_backup', { relDir: currentFmDir });
  if (next) { snap = next; render(); showToast('Backup ZIP created'); }
});
document.getElementById('btnCreateSnapshot').addEventListener('click', async () => {
  const next = await call('create_backup', { relDir: '' });
  if (next) { snap = next; render(); showToast('Full www backup created'); }
});

document.getElementById('btnSaveIniDirectives').addEventListener('click', async () => {
  await call('set_php_directive', { key: 'memory_limit', value: document.getElementById('iniMemory').value });
  await call('set_php_directive', { key: 'upload_max_filesize', value: document.getElementById('iniUpload').value });
  await call('set_php_directive', { key: 'max_execution_time', value: document.getElementById('iniExec').value });
  const next = await call('set_php_directive', { key: 'opcache.enable', value: document.getElementById('iniOpcache').value });
  if (next) { snap = next; render(); showToast('php.ini directives updated'); }
});
document.getElementById('btnLoadRawIni').addEventListener('click', async () => {
  const txt = await call('read_php_ini');
  if (txt !== null) document.getElementById('rawIniArea').value = txt;
});
document.getElementById('btnSaveRawIni').addEventListener('click', async () => {
  await call('save_php_ini', { content: document.getElementById('rawIniArea').value });
  showToast('Saved php.ini (backup kept)');
});

document.getElementById('btnScanPorts').addEventListener('click', async () => {
  const next = await call('scan_ports');
  if (next) { snap = next; render(); showToast('Port scan complete'); }
});
document.getElementById('btnClearMail').addEventListener('click', async () => {
  const next = await call('clear_emails');
  if (next) { snap = next; render(); }
});
document.getElementById('btnConfirmCreateCron').addEventListener('click', async () => {
  const schedule = document.getElementById('newCronSched').value;
  const command = document.getElementById('newCronCmd').value;
  const next = await call('add_cron', { schedule, command });
  if (next) { snap = next; closeModal('newCronModal'); render(); }
});

document.getElementById('btnInstallRuntime').addEventListener('click', async () => {
  const id = document.getElementById('rtId').value;
  const url = document.getElementById('rtUrl').value.trim();
  const sha256 = document.getElementById('rtSha').value.trim() || null;
  if (!url) return showToast('Enter an HTTPS ZIP URL');
  showToast('Downloading runtime...');
  const next = await call('install_runtime', { id, url, sha256 });
  if (next) { snap = next; render(); showToast('Runtime installed'); }
});

document.getElementById('btnSaveSettings').addEventListener('click', async () => {
  const next = await call('update_settings', {
    startWithWindows: document.getElementById('setStartWin').checked,
    hostsSync: document.getElementById('setHostsSync').checked,
  });
  if (next) { snap = next; render(); showToast('Preferences saved'); }
});

document.getElementById('selectWebServer').addEventListener('change', async e => {
  const next = await call('set_runtime', { webServer: e.target.value, globalPhp: null, dbEngine: null });
  if (next) { snap = next; render(); }
});
document.getElementById('selectGlobalPhp').addEventListener('change', async e => {
  const next = await call('set_runtime', { webServer: null, globalPhp: e.target.value, dbEngine: null });
  if (next) { snap = next; render(); }
});
document.getElementById('selectDbEngine').addEventListener('change', async e => {
  const next = await call('set_runtime', { webServer: null, globalPhp: null, dbEngine: e.target.value });
  if (next) { snap = next; render(); }
});

document.getElementById('logSourceSelect').addEventListener('change', refreshLogsView);
document.getElementById('btnRefreshLogs').addEventListener('click', refreshLogsView);
document.getElementById('btnRunCli').addEventListener('click', runCli);
document.getElementById('cliInput').addEventListener('keydown', e => { if (e.key === 'Enter') runCli(); });

async function runCli() {
  const inp = document.getElementById('cliInput');
  const cmd = inp.value.trim();
  if (!cmd) return;
  await call('run_cli', { cmd });
  inp.value = '';
  refresh();
}

document.getElementById('globalSearch').addEventListener('input', e => renderSites(e.target.value));
window.addEventListener('keydown', e => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); document.getElementById('globalSearch').focus(); }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); document.getElementById('btnSaveFile').click(); }
});
window.addEventListener('resize', drawChart);

async function refresh() {
  const next = await call('get_snapshot');
  if (next) { snap = next; render(); }
}

refresh();
setInterval(refresh, 2500);
