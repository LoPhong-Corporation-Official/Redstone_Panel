import { useEffect, useState, type CSSProperties, type ReactNode } from 'react'
import './App.css'

type View = 'console' | 'performance' | 'files' | 'plugins' | 'players' | 'schedules' | 'backups' | 'settings'
type IconName = 'console' | 'performance' | 'files' | 'plugins' | 'players' | 'schedules' | 'backups' | 'settings' | 'cpu' | 'mem' | 'disk' | 'users' | 'net' | 'down' | 'up' | 'play' | 'restart' | 'stop' | 'gear' | 'power' | 'copy' | 'folder' | 'file' | 'alert' | 'trash' | 'check' | 'lock' | 'x'

const icons: Record<IconName, ReactNode> = {
  console: <><path d="M4 17l6-6-6-6"/><path d="M12 19h8"/></>,
  performance: <><path d="M3 3v18h18"/><path d="M7 15l4-4 3 3 5-6"/></>,
  files: <path d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z"/>,
  plugins: <><path d="M21 8l-9-5-9 5v8l9 5 9-5zM3 8l9 5 9-5M12 13v9"/></>,
  players: <><circle cx="9" cy="8" r="3.5"/><path d="M3 19c0-3 2.7-5 6-5s6 2 6 5M16 5a3 3 0 010 6M16 14c3 0 5 2 5 5"/></>,
  schedules: <><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></>,
  backups: <><ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v6c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/></>,
  settings: <><circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2"/></>,
  cpu: <><rect x="7" y="7" width="10" height="10" rx="2"/><path d="M9 2v5M15 2v5M9 17v5M15 17v5M2 9h5M17 9h5M2 15h5M17 15h5"/></>,
  mem: <><rect x="3" y="7" width="18" height="10" rx="2"/><path d="M7 7V4M12 7V4M17 7V4M7 17v3M12 17v3M17 17v3"/></>,
  disk: <><ellipse cx="12" cy="5" rx="7" ry="3"/><path d="M5 5v7c0 1.7 3.1 3 7 3s7-1.3 7-3V5M5 12v7c0 1.7 3.1 3 7 3s7-1.3 7-3v-7"/></>,
  users: <><circle cx="9" cy="8" r="3"/><path d="M3 19c0-3 2.7-5 6-5s6 2 6 5M16 6a3 3 0 010 6M17 15c2.5.3 4 1.7 4 4"/></>,
  net: <><path d="M5 12h14M12 5l7 7-7 7"/></>,
  down: <><path d="M12 3v12M7 10l5 5 5-5M5 21h14"/></>,
  up: <><path d="M12 21V9M7 14l5-5 5 5M5 3h14"/></>,
  play: <path d="M8 5l11 7-11 7z"/>,
  restart: <><path d="M20 11a8 8 0 10-2.3 5.7"/><path d="M20 4v7h-7"/></>,
  stop: <rect x="7" y="7" width="10" height="10" rx="2"/>,
  gear: <><circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M18.4 5.6l-2.1 2.1M7.7 16.3l-2.1 2.1"/></>,
  power: <><path d="M12 3v9"/><path d="M6.2 6.2a8 8 0 1011.6 0"/></>,
  copy: <><rect x="8" y="8" width="11" height="11" rx="2"/><path d="M16 8V6a2 2 0 00-2-2H6a2 2 0 00-2 2v8a2 2 0 002 2h2"/></>,
  folder: <path d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z"/>,
  file: <><path d="M6 2h8l4 4v16H6z"/><path d="M14 2v5h5"/></>,
  alert: <><path d="M12 3L2 21h20z"/><path d="M12 9v5M12 18h.01"/></>,
  trash: <><path d="M4 7h16M9 7V4h6v3M7 7l1 14h8l1-14"/></>,
  check: <path d="M5 12l4 4L19 6"/>,
  lock: <><rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V7a4 4 0 018 0v3"/></>,
  x: <path d="M6 6l12 12M18 6L6 18"/>,
}

function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return <svg className="icon" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">{icons[name]}</svg>
}

const nav: { id: View; label: string }[] = [
  { id: 'console', label: 'Console' }, { id: 'performance', label: 'Performance' },
  { id: 'files', label: 'Files' }, { id: 'plugins', label: 'Plugins' },
  { id: 'players', label: 'Players' }, { id: 'schedules', label: 'Schedules' },
  { id: 'backups', label: 'Backups' }, { id: 'settings', label: 'Settings' },
]

function Sparkline({ color = '#e5584e' }: { color?: string }) {
  const points = Array.from({ length: 24 }, (_, i) => `${i * 8.7},${48 - ((i * 7) % 27) / 27 * 38}`)
  return <svg className="spark" viewBox="0 0 200 60" preserveAspectRatio="none"><polyline points={points.join(' ')} fill="none" stroke={color} strokeWidth="1.8" vectorEffect="non-scaling-stroke"/></svg>
}

function App() {
  const [view, setView] = useState<View>('console')
  const [server, setServer] = useState<Record<string, unknown>>({})
  const [metrics, setMetrics] = useState<Record<string, number>>({})
  const [logs, setLogs] = useState<string[]>([])
  const [toast, setToast] = useState('')

  useEffect(() => {
    Promise.all([
      fetch('/api/server').then(r => r.ok ? r.json() : {}),
      fetch('/api/metrics').then(r => r.ok ? r.json() : {}),
    ]).then(([serverData, metricData]) => {
      setServer(serverData)
      setMetrics(metricData)
    }).catch(() => undefined)
    const refresh = window.setInterval(() => {
      fetch('/api/metrics').then(r => r.ok ? r.json() : {}).then(setMetrics).catch(() => undefined)
    }, 1500)
    return () => window.clearInterval(refresh)
  }, [])

  useEffect(() => {
    if (!toast) return
    const timer = window.setTimeout(() => setToast(''), 2600)
    return () => window.clearTimeout(timer)
  }, [toast])

  const action = async (name: 'start' | 'restart' | 'stop') => {
    await fetch('/api/action', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ action: name }) })
    setToast(`Server ${name} requested`)
  }

  const serverName = String(server.name || 'Untitled Server')
  const motd = String(server.motd || 'No server description set')
  const address = String(server.address || '0.0.0.0:25565')

  const renderView = () => {
    if (view === 'performance') return <Performance />
    if (view === 'files') return <Files />
    if (view === 'plugins') return <Plugins />
    if (view === 'players') return <Players />
    if (view === 'schedules') return <Schedules />
    if (view === 'backups') return <Backups />
    if (view === 'settings') return <Settings />
    return (
      <><header className="heroHeader">
        <div className="serverIdentity"><span className={`led ${server.running ? '' : 'off'}`}/><div><div className="titleRow"><h1 className="title">{serverName}</h1><span className={`status ${server.running ? 'online' : ''}`}>{server.running ? 'Running' : 'Offline'}</span></div><p className="subtitle">{motd}</p><div className="meta"><button className="address" onClick={() => navigator.clipboard?.writeText(address)}><span>{address}</span><Icon name="copy" size={14}/></button></div></div></div>
        <div className="power"><button className="powerStart" onClick={() => action('start')} disabled={Boolean(server.running)}><Icon name="play"/>Start</button><button className="powerRestart" onClick={() => action('restart')} disabled={!server.running}><Icon name="restart"/>Restart</button><button className="powerStop" onClick={() => action('stop')} disabled={!server.running}><Icon name="stop"/>Stop</button></div>
      </header>
      <section className="kpis">
        <Kpi icon="cpu" label="CPU" value={`${Number(metrics.cpu || 0).toFixed(1)}%`} accent="#e5584e" progress={Number(metrics.cpu || 0)}/>
        <Kpi icon="mem" label="Memory" value={`${Number(metrics.memoryUsedGib || 0).toFixed(1)} / ${Number(metrics.memoryTotalGib || 0).toFixed(1)} GiB`} accent="#dfae52" progress={Number(metrics.memoryTotalGib) ? Number(metrics.memoryUsedGib) / Number(metrics.memoryTotalGib) * 100 : 0}/>
        <Kpi icon="disk" label="Disk" value={`${Number(metrics.diskUsedGib || 0).toFixed(1)} / ${Number(metrics.diskTotalGib || 0).toFixed(1)} GiB`} accent="#5b9bd5" progress={Number(metrics.diskTotalGib) ? Number(metrics.diskUsedGib) / Number(metrics.diskTotalGib) * 100 : 0}/>
        <Kpi icon="users" label="Players" value={`${Number(metrics.playersOnline || 0)} / ${Number(metrics.playersMax || 0)}`} accent="#9b86d9" progress={Number(metrics.playersMax) ? Number(metrics.playersOnline) / Number(metrics.playersMax) * 100 : 0}/>
        <div className="kpi network"><div className="kpiLabel"><Icon name="net"/><span>Network</span></div><div className="networkValues"><span><Icon name="down" size={14}/>{Number(metrics.networkInMib || 0).toFixed(1)} MiB/s</span><span><Icon name="up" size={14}/>{Number(metrics.networkOutMib || 0).toFixed(1)} MiB/s</span></div><div className="progress"><i style={{width:'20%'}}/></div></div>
      </section>
      <section className="consoleLayout">
        <div className="terminal"><div className="terminalHeader"><span><i className={server.running ? 'live' : ''}/> Console</span><span>container@redstone</span></div><div className="log">{logs.length ? logs.map((line, i) => <div key={i}>{line}</div>) : <div className="emptyLog">Waiting for console output…</div>}</div><form className="prompt" onSubmit={e => {e.preventDefault(); const input=e.currentTarget.elements.namedItem('command') as HTMLInputElement; if(input.value.trim()){setLogs(lines=>[...lines.slice(-1999), `$ ${input.value.trim()}`]); input.value=''}}}><span>$</span><input name="command" placeholder="Type a command…" autoComplete="off"/></form></div>
        <aside className="sparkStack">{[['CPU load','#f5a524'],['Memory usage','#e5584e'],['Disk I/O','#a78bfa'],['Network','#38bdf8']].map(([label, color]) => <div className="sparkCard" key={label}><h4>{label}</h4><Sparkline color={color}/></div>)}</aside>
      </section></>
    )
  }

  return <div className="app"><aside className="sidebar"><div className="brand"><div className="brandMark"><span>R</span></div><strong>Redstone</strong></div><div className="serverCard"><div className="serverMonogram">{serverName[0]?.toUpperCase() || 'R'}</div><div><b>{serverName}</b><small>{String(server.engine || 'Unconfigured')} {String(server.version || '')} · {String(server.node || 'local-node')}</small></div></div><span className="sectionLabel">Server</span><nav>{nav.map(item => <button key={item.id} className={view === item.id ? 'active' : ''} onClick={() => setView(item.id)}><Icon name={item.id}/><span>{item.label}</span></button>)}</nav><div className="profile"><div className="avatarFallback">A</div><div><b>Admin</b><small>Administrator</small></div><button title="Settings" onClick={() => setView('settings')}><Icon name="gear" size={16}/></button><button title="Logout"><Icon name="power" size={16}/></button></div></aside><main>{renderView()}</main>{toast && <div className="toast">{toast}</div>}</div>
}

function Kpi({ icon, label, value, accent, progress }: { icon: IconName; label: string; value: string; accent: string; progress: number }) {
  return <div className="kpi" style={{ '--accent': accent } as CSSProperties}><div className="kpiLabel"><Icon name={icon}/><span>{label}</span></div><b>{value}</b><div className="progress"><i style={{width:`${Math.max(0,Math.min(progress,100))}%`}}/></div></div>
}

function Performance() {
  const cards = [['TPS','20.0','Target 20.0'],['Tick time','0 ms','Limit 50 ms'],['GC pause','—','Last 5 minutes'],['Loaded chunks','0','No world selected'],['Entities','0','No world selected']]
  return <><div className="viewHeader"><div><h1 className="title">Performance</h1><p className="subtitle">Live health and resource telemetry</p></div><button className="button">Pause telemetry</button></div><section className="healthTiles">{cards.map(([label,value,meta]) => <div className="health" key={label}><div className="healthLabel"><i/> {label}</div><b>{value}</b><small>{meta}</small></div>)}</section><section className="chartGrid"><div className="panel"><h3>Ticks per second</h3><Sparkline/></div><div className="panel"><h3>Tick time</h3><Sparkline color="#f59e0b"/></div></section><section className="resourceGrid"><div className="panel"><h3>CPU, disk and network</h3><EmptyState text="Waiting for resource telemetry"/></div><div className="panel"><h3>Memory</h3><b className="bigMetric">—</b><EmptyState text="No memory metrics yet"/></div><div className="panel"><h3>Network and disk</h3><Sparkline color="#38bdf8"/><Sparkline color="#a78bfa"/></div></section></>
}

function Files() {
  return <><ViewHeader title="Files" action="New folder"/><div className="toolbar"><div className="crumb">container <span>/</span> <b>…</b></div><div><button className="button secondary">Upload</button><button className="button secondary">New file</button></div></div><div className="panel emptyDirectory"><Icon name="folder" size={28}/><p>No server directory configured</p><small>Select a server root in Settings</small></div></>
}
function Plugins() {return <><ViewHeader title="Plugins & Mods" action=""/><div className="toolbar"><input className="input" placeholder="Search plugins, mods, datapacks…"/><select className="input"><option>Paper / Purpur</option></select></div><EmptyState text="No plugins or mods detected"/></>}
function Players() {return <><ViewHeader title="Players" action=""/><div className="tabs"><button className="active">Online (0)</button><button>All (0)</button><button>Operators (0)</button><button>Whitelist (0)</button><button>Banned (0)</button></div><input className="input playerSearch" placeholder="Search username / UUID"/><EmptyState text="No players loaded"/></>}
function Schedules() {return <><ViewHeader title="Schedules" action="Create schedule"/><EmptyState text="No schedules configured"/></>}
function Backups() {return <><ViewHeader title="Backups" action="Create backup"/><div className="backupQuota">0 GiB / 0 GiB used · 0 backups</div><EmptyState text="No backups created"/></>}
function Settings() {return <><ViewHeader title="Settings" action=""/><section className="settingsGrid"><div className="panel"><h3>SFTP details</h3><label>Host<input className="input" placeholder="sftp://host:2022"/></label><label>Username<input className="input" placeholder="username"/></label><button className="button secondary">Launch SFTP</button></div><div className="panel"><h3>Server details</h3><label>Server name<input className="input" placeholder="Enter server name"/></label><label>Description<textarea className="input" placeholder="Enter server description"/></label><label>Start command<textarea className="input" placeholder="java -Xms4G -Xmx4G -jar server.jar --nogui"/></label><label>Server JAR<input className="input" placeholder="paper.jar"/></label><button className="button">Save changes</button></div></section></>}

function ViewHeader({ title, action }: { title:string; action:string }) {return <div className="viewHeader"><h1 className="title">{title}</h1>{action && <button className="button">{action}</button>}</div>}
function EmptyState({ text }: { text:string }) {return <div className="emptyState"><Icon name="folder" size={24}/><span>{text}</span></div>}

export default App
