import { useEffect, useState, type CSSProperties, type ReactNode } from 'react'
import './App.css'

type View = 'console' | 'performance' | 'files' | 'plugins' | 'players' | 'schedules' | 'backups' | 'settings'
type IconName = 'console' | 'performance' | 'files' | 'plugins' | 'players' | 'schedules' | 'backups' | 'settings' | 'cpu' | 'mem' | 'disk' | 'users' | 'net' | 'down' | 'up' | 'play' | 'restart' | 'stop' | 'gear' | 'power' | 'copy' | 'folder' | 'file' | 'alert' | 'trash' | 'check' | 'lock' | 'x'
type ServerInfo = { id: string; name: string; state: string; running: boolean; engine: string; version: string; node: string; address: string; uptimeSeconds: number; onlinePlayers: string[] }

async function api<T>(url: string, init?: RequestInit): Promise<T> {
  const response = await fetch(url, init)
  if (!response.ok) {
    const body = await response.json().catch(() => ({})) as { error?: string }
    throw new Error(body.error || `Request failed (${response.status})`)
  }
  if (response.status === 204) return undefined as T
  return response.json() as Promise<T>
}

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
  const [servers, setServers] = useState<ServerInfo[]>([])
  const [serverId, setServerId] = useState('')
  const [server, setServer] = useState<Partial<ServerInfo>>({})
  const [metrics, setMetrics] = useState<Record<string, number>>({})
  const [logs, setLogs] = useState<string[]>([])
  const [toast, setToast] = useState('')

  useEffect(() => {
    api<ServerInfo[]>('/api/servers').then(list => {
      setServers(list)
      setServerId(current => current || list[0]?.id || '')
    }).catch(error => setToast(error.message))
  }, [])

  useEffect(() => {
    if (!serverId) { setLogs([]); return }
    let active = true
    let retry: number | undefined
    let socket: WebSocket | undefined
    const connect = () => {
      if (!active) return
      const scheme = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
      socket = new WebSocket(`${scheme}//${window.location.host}/api/console/ws?serverId=${encodeURIComponent(serverId)}`)
      socket.onmessage = event => {
        try {
          const item = JSON.parse(String(event.data)) as { line?: string }
          const line = item.line
          if (line) setLogs(lines => [...lines.slice(-1999), line])
        } catch { setToast('Received invalid console event') }
      }
      socket.onclose = () => { if (active) retry = window.setTimeout(connect, 2000) }
      socket.onerror = () => socket?.close()
    }
    connect()
    return () => { active = false; if (retry) window.clearTimeout(retry); socket?.close() }
  }, [serverId])

  useEffect(() => {
    if (!serverId) { setServer({}); return }
    const refresh = () => Promise.all([
      api<ServerInfo>(`/api/server?serverId=${encodeURIComponent(serverId)}`),
      api<Record<string, number>>(`/api/metrics?serverId=${encodeURIComponent(serverId)}`),
    ]).then(([serverData, metricData]) => {
      setServer(serverData)
      setMetrics(metricData)
    }).catch(error => setToast(error.message))
    refresh()
    const timer = window.setInterval(refresh, 1500)
    return () => window.clearInterval(timer)
  }, [serverId])

  useEffect(() => {
    if (!toast) return
    const timer = window.setTimeout(() => setToast(''), 2600)
    return () => window.clearTimeout(timer)
  }, [toast])

  const refreshServers = async () => {
    const list = await api<ServerInfo[]>('/api/servers')
    setServers(list)
    if (!serverId && list.length) setServerId(list[0].id)
  }
  const action = async (name: 'start' | 'restart' | 'stop') => {
    try {
      await api('/api/action', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ action: name, serverId }) })
      setToast(`Server ${name} requested`)
    } catch (error) { setToast(error instanceof Error ? error.message : 'Server action failed') }
  }

  const serverName = server.name || 'Untitled Server'
  const address = server.address || '0.0.0.0:25565'

  const renderView = () => {
    if (view === 'performance') return <Performance />
    if (view === 'files') return <Files serverId={serverId} notify={setToast}/>
    if (view === 'plugins') return <Plugins serverId={serverId} notify={setToast}/>
    if (view === 'players') return <Players serverId={serverId}/>
    if (view === 'schedules') return <Schedules serverId={serverId} notify={setToast}/>
    if (view === 'backups') return <Backups serverId={serverId} notify={setToast}/>
    if (view === 'settings') return <Settings serverId={serverId} onCreated={async id => {await refreshServers();setServerId(id)}} notify={setToast}/>
    return (
      <><header className="heroHeader">
        <div className="serverIdentity"><span className={`led ${server.running ? '' : 'off'}`}/><div><div className="titleRow"><h1 className="title">{serverName}</h1><span className={`status ${server.running ? 'online' : ''}`}>{server.state || 'Unconfigured'}</span></div><p className="subtitle">{serverId ? 'Managed locally' : 'Add a server in Settings to get started'}</p><div className="meta"><button className="address" onClick={() => navigator.clipboard?.writeText(address)}><span>{address}</span><Icon name="copy" size={14}/></button></div></div></div>
        <div className="power"><button className="powerStart" onClick={() => action('start')} disabled={!serverId || Boolean(server.running)}><Icon name="play"/>Start</button><button className="powerRestart" onClick={() => action('restart')} disabled={!server.running}><Icon name="restart"/>Restart</button><button className="powerStop" onClick={() => action('stop')} disabled={!server.running}><Icon name="stop"/>Stop</button></div>
      </header>
      <section className="kpis">
        <Kpi icon="cpu" label="CPU" value={`${Number(metrics.cpu || 0).toFixed(1)}%`} accent="#e5584e" progress={Number(metrics.cpu || 0)}/>
        <Kpi icon="mem" label="Memory" value={`${Number(metrics.memoryUsedGib || 0).toFixed(1)} / ${Number(metrics.memoryTotalGib || 0).toFixed(1)} GiB`} accent="#dfae52" progress={Number(metrics.memoryTotalGib) ? Number(metrics.memoryUsedGib) / Number(metrics.memoryTotalGib) * 100 : 0}/>
        <Kpi icon="disk" label="Disk" value={`${Number(metrics.diskUsedGib || 0).toFixed(1)} / ${Number(metrics.diskTotalGib || 0).toFixed(1)} GiB`} accent="#5b9bd5" progress={Number(metrics.diskTotalGib) ? Number(metrics.diskUsedGib) / Number(metrics.diskTotalGib) * 100 : 0}/>
        <Kpi icon="users" label="Players" value={`${Number(metrics.playersOnline || 0)} / ${Number(metrics.playersMax || 0)}`} accent="#9b86d9" progress={Number(metrics.playersMax) ? Number(metrics.playersOnline) / Number(metrics.playersMax) * 100 : 0}/>
        <div className="kpi network"><div className="kpiLabel"><Icon name="net"/><span>Network</span></div><div className="networkValues"><span><Icon name="down" size={14}/>{Number(metrics.networkInMib || 0).toFixed(1)} MiB/s</span><span><Icon name="up" size={14}/>{Number(metrics.networkOutMib || 0).toFixed(1)} MiB/s</span></div><div className="progress"><i style={{width:'20%'}}/></div></div>
      </section>
      <section className="consoleLayout">
        <div className="terminal"><div className="terminalHeader"><span><i className={server.running ? 'live' : ''}/> Console</span><span>container@redstone</span></div><div className="log">{logs.length ? logs.map((line, i) => <div key={i}>{line}</div>) : <div className="emptyLog">Waiting for console output…</div>}</div><form className="prompt" onSubmit={async e => {e.preventDefault(); const input=e.currentTarget.elements.namedItem('command') as HTMLInputElement; if(input.value.trim()){try{await api('/api/console',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({serverId,command:input.value.trim()})});input.value=''}catch(error){setToast(error instanceof Error?error.message:'Command failed')}}}}><span>$</span><input name="command" placeholder="Type a command…" autoComplete="off" disabled={!server.running}/></form></div>
        <aside className="sparkStack">{[['CPU load','#f5a524'],['Memory usage','#e5584e'],['Disk I/O','#a78bfa'],['Network','#38bdf8']].map(([label, color]) => <div className="sparkCard" key={label}><h4>{label}</h4><Sparkline color={color}/></div>)}</aside>
      </section></>
    )
  }

  return <div className="app"><aside className="sidebar"><div className="brand"><div className="brandMark"><span>R</span></div><strong>Redstone</strong></div><div className="serverCard"><div className="serverMonogram">{serverName[0]?.toUpperCase() || 'R'}</div><div className="serverSelect"><select aria-label="Select server" value={serverId} onChange={e=>setServerId(e.target.value)}><option value="">Select server…</option>{servers.map(item=><option key={item.id} value={item.id}>{item.name}</option>)}</select><small>{server.engine || 'Unconfigured'} {server.version || ''} · {server.node || 'local-node'}</small></div></div><span className="sectionLabel">Server</span><nav>{nav.map(item => <button key={item.id} className={view === item.id ? 'active' : ''} onClick={() => setView(item.id)}><Icon name={item.id}/><span>{item.label}</span></button>)}</nav><div className="profile"><div className="avatarFallback">A</div><div><b>Admin</b><small>Administrator</small></div><button title="Settings" onClick={() => setView('settings')}><Icon name="gear" size={16}/></button><button title="Logout"><Icon name="power" size={16}/></button></div></aside><main>{renderView()}</main>{toast && <div className="toast">{toast}</div>}</div>
}

function Kpi({ icon, label, value, accent, progress }: { icon: IconName; label: string; value: string; accent: string; progress: number }) {
  return <div className="kpi" style={{ '--accent': accent } as CSSProperties}><div className="kpiLabel"><Icon name={icon}/><span>{label}</span></div><b>{value}</b><div className="progress"><i style={{width:`${Math.max(0,Math.min(progress,100))}%`}}/></div></div>
}

function Performance() {
  const cards = [['TPS','20.0','Target 20.0'],['Tick time','0 ms','Limit 50 ms'],['GC pause','—','Last 5 minutes'],['Loaded chunks','0','No world selected'],['Entities','0','No world selected']]
  return <><div className="viewHeader"><div><h1 className="title">Performance</h1><p className="subtitle">Live health and resource telemetry</p></div><button className="button">Pause telemetry</button></div><section className="healthTiles">{cards.map(([label,value,meta]) => <div className="health" key={label}><div className="healthLabel"><i/> {label}</div><b>{value}</b><small>{meta}</small></div>)}</section><section className="chartGrid"><div className="panel"><h3>Ticks per second</h3><Sparkline/></div><div className="panel"><h3>Tick time</h3><Sparkline color="#f59e0b"/></div></section><section className="resourceGrid"><div className="panel"><h3>CPU, disk and network</h3><EmptyState text="Waiting for resource telemetry"/></div><div className="panel"><h3>Memory</h3><b className="bigMetric">—</b><EmptyState text="No memory metrics yet"/></div><div className="panel"><h3>Network and disk</h3><Sparkline color="#38bdf8"/><Sparkline color="#a78bfa"/></div></section></>
}

function Files({ serverId, notify }: { serverId: string; notify: (message:string)=>void }) {
  const [path,setPath]=useState('')
  const [entries,setEntries]=useState<{name:string;isDir:boolean;size:number;modified:number|null}[]>([])
  const [editing,setEditing]=useState('')
  const [content,setContent]=useState('')
  const load=()=>api<typeof entries>(`/api/files?serverId=${encodeURIComponent(serverId)}&path=${encodeURIComponent(path)}`).then(setEntries).catch(e=>notify(e.message))
  useEffect(()=>{setEditing('');if(serverId)load();else setEntries([])},[path,serverId])
  const full=(name:string)=>path?`${path}/${name}`:name
  const open=async(name:string)=>{const file=full(name);try{const result=await api<{content:string}>(`/api/files/content?serverId=${encodeURIComponent(serverId)}&path=${encodeURIComponent(file)}`);setEditing(file);setContent(result.content)}catch(e){notify(e instanceof Error?e.message:'Could not open file')}}
  const createFolder=async()=>{const name=window.prompt('Folder name');if(!name)return;try{await api('/api/files',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({serverId,path:full(name)})});load()}catch(e){notify(e instanceof Error?e.message:'Could not create folder')}}
  const createFile=async()=>{const name=window.prompt('File name');if(!name)return;try{await api('/api/files/content',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify({serverId,path:full(name),content:''})});load()}catch(e){notify(e instanceof Error?e.message:'Could not create file')}}
  const remove=async(name:string)=>{if(!window.confirm(`Delete ${name}?`))return;try{await api(`/api/files?serverId=${encodeURIComponent(serverId)}&path=${encodeURIComponent(full(name))}`,{method:'DELETE'});load()}catch(e){notify(e instanceof Error?e.message:'Could not delete file')}}
  const save=async()=>{try{await api('/api/files/content',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify({serverId,path:editing,content})});notify('File saved atomically');setEditing('');load()}catch(e){notify(e instanceof Error?e.message:'Could not save file')}}
  if(editing)return <><ViewHeader title={editing} action=""/><div className="panel editorPanel"><textarea className="input editor" spellCheck={false} value={content} onChange={e=>setContent(e.target.value)}/><div className="editorActions"><button className="button secondary" onClick={()=>setEditing('')}>Cancel</button><button className="button" onClick={save}>Save changes</button></div></div></>
  return <><div className="viewHeader"><h1 className="title">Files</h1><div><button className="button secondary" onClick={createFolder}>New folder</button> <button className="button" onClick={createFile}>New file</button></div></div><div className="toolbar"><div className="crumb">container {path.split('/').filter(Boolean).map(part=><span key={part}> / {part}</span>)}</div>{path&&<button className="button secondary" onClick={()=>setPath(path.split('/').slice(0,-1).join('/'))}>Parent folder</button>}</div>{entries.map(item=><div className="fileRow" key={item.name} onClick={()=>item.isDir?setPath(full(item.name)):open(item.name)}><Icon name={item.isDir?'folder':'file'}/><b>{item.name}</b><small>{item.isDir?'Folder':`${(item.size/1024).toFixed(1)} KB`}</small><button className="button dangerSmall" onClick={e=>{e.stopPropagation();remove(item.name)}}>Delete</button></div>)}{!entries.length&&<EmptyState text={serverId?'Directory is empty':'Add a server in Settings first'}/>}</>
}
function Plugins({ notify }: { serverId:string; notify:(message:string)=>void }) {
  const [query,setQuery]=useState('')
  const [hits,setHits]=useState<{project_id:string;title:string;description:string;downloads:number;icon_url?:string}[]>([])
  useEffect(()=>{if(!query.trim()){setHits([]);return}const timer=window.setTimeout(()=>api<{hits:typeof hits}>(`/api/plugins/search?query=${encodeURIComponent(query)}`).then(r=>setHits(r.hits||[])).catch(e=>notify(e.message)),350);return()=>window.clearTimeout(timer)},[query])
  return <><ViewHeader title="Plugins & Mods" action=""/><div className="toolbar"><input className="input" placeholder="Search plugins, mods, datapacks…" value={query} onChange={e=>setQuery(e.target.value)}/><select className="input" aria-label="Platform"><option>Paper / Purpur</option><option>Fabric</option><option>Forge</option></select></div>{hits.map(hit=><div className="fileRow pluginRow" key={hit.project_id}><div className="pluginIcon">{hit.icon_url?<img src={hit.icon_url} alt=""/>:hit.title[0]}</div><div><b>{hit.title}</b><small>{hit.description}</small></div><span>{hit.downloads.toLocaleString()} downloads</span></div>)}{!hits.length&&<EmptyState text={query?'No matching plugins':'Search Modrinth for server plugins'}/>}</>
}
function Players({ serverId }: {serverId:string}) {
  const [players,setPlayers]=useState<{name:string;uuid:string|null}[]>([])
  useEffect(()=>{if(serverId)api<typeof players>(`/api/players?serverId=${encodeURIComponent(serverId)}`).then(setPlayers).catch(()=>setPlayers([]))},[serverId])
  return <><ViewHeader title="Players" action=""/><div className="tabs"><button className="active">Online ({players.length})</button><button>All</button><button>Operators</button><button>Whitelist</button><button>Banned</button></div><input className="input playerSearch" placeholder="Search username / UUID"/>{players.map(player=><div className="fileRow" key={player.name}><div className="avatarFallback">{player.name[0]}</div><b>{player.name}</b><small>{player.uuid||'UUID unavailable'}</small><span className="status online">Online</span></div>)}{!players.length&&<EmptyState text="No players are currently connected"/>}</>
}
function Schedules({ serverId, notify }: {serverId:string;notify:(message:string)=>void}) {
  const [enabled,setEnabled]=useState(false)
  const [hours,setHours]=useState(24)
  useEffect(()=>{if(serverId)api<{server:{scheduledRestart?:{enabled:boolean;intervalHours:number}}}>(`/api/settings?serverId=${encodeURIComponent(serverId)}`).then(r=>{setEnabled(Boolean(r.server.scheduledRestart?.enabled));setHours(r.server.scheduledRestart?.intervalHours||24)}).catch(e=>notify(e.message))},[serverId])
  const save=async()=>{try{const {server}=await api<{server:Record<string,unknown>}>(`/api/settings?serverId=${encodeURIComponent(serverId)}`);server.scheduledRestart={enabled,intervalHours:hours};await api(`/api/server?serverId=${encodeURIComponent(serverId)}`,{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(server)});notify('Scheduled restart saved')}catch(e){notify(e instanceof Error?e.message:'Could not save schedule')}}
  return <><ViewHeader title="Schedules" action=""/><div className="panel schedulePanel"><h3>Scheduled server restart</h3><p className="subtitle">Warn players 60 seconds before the restart.</p><label className="checkLabel"><input type="checkbox" checked={enabled} onChange={e=>setEnabled(e.target.checked)}/> Enable scheduled restart</label><label>Interval in hours<input className="input" type="number" min="1" value={hours} onChange={e=>setHours(Number(e.target.value))}/></label><button className="button" onClick={save} disabled={!serverId}>Save schedule</button></div></>
}
function Backups({ serverId, notify }: {serverId:string;notify:(message:string)=>void}) {
  const [items,setItems]=useState<{name:string;sizeBytes:number;sha256:string}[]>([])
  const load=()=>{if(serverId)api<typeof items>(`/api/backups?serverId=${encodeURIComponent(serverId)}`).then(setItems).catch(e=>notify(e.message))}
  useEffect(()=>{load()},[serverId])
  const create=async()=>{try{await api('/api/backups/create',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({serverId})});notify('Backup created');load()}catch(e){notify(e instanceof Error?e.message:'Backup failed')}}
  const restore=async(name:string)=>{if(!window.confirm(`Restore ${name}? The current world will be moved aside first.`))return;try{await api('/api/backups/restore',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({serverId,name})});notify('Backup restored')}catch(e){notify(e instanceof Error?e.message:'Restore failed')}}
  const remove=async(name:string)=>{if(!window.confirm(`Delete ${name}?`))return;try{await api(`/api/backups/${encodeURIComponent(name)}?serverId=${encodeURIComponent(serverId)}`,{method:'DELETE'});load()}catch(e){notify(e instanceof Error?e.message:'Delete failed')}}
  return <><div className="viewHeader"><h1 className="title">Backups</h1><button className="button" disabled={!serverId} onClick={create}>Create backup</button></div><div className="backupQuota">{items.length} backup{items.length===1?'':'s'} · includes world data and server.properties</div>{items.map(item=><div className="fileRow" key={item.name}><Icon name="check"/><div><b>{item.name}</b><small>{item.sha256.slice(0,20)}…</small></div><span>{(item.sizeBytes/1024/1024).toFixed(1)} MiB</span><button className="button secondary" onClick={()=>restore(item.name)}>Restore</button><button className="button dangerSmall" onClick={()=>remove(item.name)}>Delete</button></div>)}{!items.length&&<EmptyState text={serverId?'No backups created yet':'Add a server in Settings first'}/>}</>
}
function Settings({ serverId, onCreated, notify }: {serverId:string;onCreated:(id:string)=>void;notify:(message:string)=>void}) {
  const empty={name:'',directory:'',serverJar:'',javaExecutable:'java',serverType:'Vanilla',minecraftVersion:'',minMemoryMb:1024,maxMemoryMb:2048,port:25565,autoRestart:false,autoBackup:false,autoStartOnAppLaunch:false,extraJvmArgs:'',extraServerArgs:'',autoBackupIntervalMinutes:60,backupRetention:10,stopTimeoutSeconds:30}
  const [form,setForm]=useState<Record<string,unknown>>(empty)
  const [busy,setBusy]=useState(false)
  useEffect(()=>{if(!serverId){setForm(empty);return}api<{server:Record<string,unknown>}>(`/api/settings?serverId=${encodeURIComponent(serverId)}`).then(r=>setForm(r.server)).catch(e=>notify(e.message))},[serverId])
  const change=(key:string,value:unknown)=>setForm(current=>({...current,[key]:value}))
  const save=async()=>{setBusy(true);try{if(serverId){await api(`/api/server?serverId=${encodeURIComponent(serverId)}`,{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(form)});notify('Server settings saved')}else{const created=await api<ServerInfo>('/api/servers',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(form)});notify('Server added');onCreated(created.id)}}catch(e){notify(e instanceof Error?e.message:'Could not save server settings')}finally{setBusy(false)}}
  return <><ViewHeader title="Settings" action=""/><section className="settingsGrid"><div className="panel"><h3>Server details</h3><label>Server name<input className="input" placeholder="Enter server name" value={String(form.name||'')} onChange={e=>change('name',e.target.value)}/></label><label>Server directory<input className="input" placeholder="Absolute server folder path" value={String(form.directory||'')} onChange={e=>change('directory',e.target.value)}/></label><label>Server JAR<input className="input" placeholder="paper.jar or absolute path" value={String(form.serverJar||'')} onChange={e=>change('serverJar',e.target.value)}/></label><label>Java executable<input className="input" placeholder="java" value={String(form.javaExecutable||'')} onChange={e=>change('javaExecutable',e.target.value)}/></label><label>Server type<input className="input" placeholder="Vanilla, Paper, Fabric…" value={String(form.serverType||'')} onChange={e=>change('serverType',e.target.value)}/></label><label>Minecraft version<input className="input" placeholder="e.g. 1.21.4" value={String(form.minecraftVersion||'')} onChange={e=>change('minecraftVersion',e.target.value)}/></label></div><div className="panel"><h3>Startup and automation</h3><label>Minimum memory (MB)<input className="input" type="number" min="1" value={Number(form.minMemoryMb||1024)} onChange={e=>change('minMemoryMb',Number(e.target.value))}/></label><label>Maximum memory (MB)<input className="input" type="number" min="1" value={Number(form.maxMemoryMb||2048)} onChange={e=>change('maxMemoryMb',Number(e.target.value))}/></label><label>Port<input className="input" type="number" min="1" max="65535" value={Number(form.port||25565)} onChange={e=>change('port',Number(e.target.value))}/></label><label>Extra JVM arguments<input className="input" placeholder="-XX:+UseG1GC" value={String(form.extraJvmArgs||'')} onChange={e=>change('extraJvmArgs',e.target.value)}/></label><label>Extra server arguments<input className="input" placeholder="Server arguments" value={String(form.extraServerArgs||'')} onChange={e=>change('extraServerArgs',e.target.value)}/></label><label className="checkLabel"><input type="checkbox" checked={Boolean(form.autoRestart)} onChange={e=>change('autoRestart',e.target.checked)}/> Restart after unexpected exit</label><label className="checkLabel"><input type="checkbox" checked={Boolean(form.autoBackup)} onChange={e=>change('autoBackup',e.target.checked)}/> Automatic world backups</label><button className="button" disabled={busy} onClick={save}>{serverId?'Save changes':'Add server'}</button></div></section></>
}

function ViewHeader({ title, action }: { title:string; action:string }) {return <div className="viewHeader"><h1 className="title">{title}</h1>{action && <button className="button">{action}</button>}</div>}
function EmptyState({ text }: { text:string }) {return <div className="emptyState"><Icon name="folder" size={24}/><span>{text}</span></div>}

export default App
