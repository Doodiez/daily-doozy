// Bridge between the widget UI and the Rust side (replaces Electron's preload).
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

window.api = {
  load: () => invoke('load_data'),
  save: (data) => invoke('save_data', { data }),
  getState: () => invoke('get_state'),
  beginEdit: () => invoke('begin_edit'),
  editDone: () => invoke('edit_done'),
  listProcesses: () => invoke('list_processes'),
  pickGame: () => invoke('pick_game'),
  launchGame: (id) => invoke('launch_game', { id }),
  notify: (title, body, icon) => invoke('notify', { title, body, icon: icon || '' }),
  onState: (cb) => listen('state', (e) => cb(e.payload)),
  onOpenSettings: (cb) => listen('open-settings', () => cb()),
  onProcesses: (cb) => listen('procs', (e) => cb(e.payload)),
};

// Drag the widget by its header, unless the position is locked.
document.addEventListener('mousedown', (e) => {
  if (e.button !== 0 || document.body.classList.contains('locked')) return;
  if (!e.target.closest('.bar')) return;
  window.__TAURI__.window.getCurrentWindow().startDragging();
});
