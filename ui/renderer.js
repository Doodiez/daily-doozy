const HOUR = 3600e3, DAY = 24 * HOUR;
const uid = () => Math.random().toString(36).slice(2, 10);

// colors handed to newly added games, in turn
const PALETTE = ['#4fc3f7', '#b388ff', '#ffd54f', '#7ee0a1', '#ff8fa3', '#ffb07a', '#80deea', '#f48fb1'];

// history[gameId] = list of game days (cycle ids) on which that game's daily was done
let state = { games: [], history: {} };

/* ---------- reset-cycle math ----------
   A "cycle" is one game day, named by the server-local date on which it began.
   Cycle id = date of (now shifted into server time, minus the reset hour). */
function cycleId(game, t = Date.now()) {
  return new Date(t + game.utcOffset * HOUR - game.resetHour * HOUR).toISOString().slice(0, 10);
}
function shiftCycle(id, days) {
  return new Date(Date.parse(id) + days * DAY).toISOString().slice(0, 10);
}
function nextReset(game, t = Date.now()) {
  const start = Date.parse(cycleId(game, t)) + game.resetHour * HOUR - game.utcOffset * HOUR;
  return start + DAY;
}

const daysDone = (g) => new Set(state.history[g.id] || []);
const isDone = (g) => daysDone(g).has(cycleId(g));
function streak(g) {
  const hist = daysDone(g);
  let c = cycleId(g);
  if (!hist.has(c)) c = shiftCycle(c, -1); // today not done yet doesn't break the streak
  let n = 0;
  while (hist.has(c)) { n++; c = shiftCycle(c, -1); }
  return n;
}

function fmtLeft(ms) {
  const m = Math.max(0, Math.floor(ms / 60e3));
  const h = Math.floor(m / 60);
  return h ? `${h}h ${String(m % 60).padStart(2, '0')}m` : `${m}m`;
}

/* ---------- persistence ---------- */
const save = () => window.api.save({ games: state.games, history: state.history });

async function load() {
  const d = await window.api.load();
  if (d && Array.isArray(d.games)) state = { games: d.games, history: d.history || {} };
}

function setDone(g, done) {
  const hist = daysDone(g);
  done ? hist.add(cycleId(g)) : hist.delete(cycleId(g));
  state.history[g.id] = [...hist].sort().slice(-400);
}

/* ---------- rendering ---------- */
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

function render() {
  if (drag && drag.moved) { drag.renderLater = true; return; } // don't rebuild rows mid-drag
  const list = $('#list');
  const now = Date.now();
  $('#date').textContent = new Date(now).toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' });
  if (!state.games.length) {
    list.innerHTML = `
      <div class="empty">
        <p>No games yet</p>
        <button class="add-first" data-add>+ Add game</button>
        <small>Pick the game's .exe. Opening it marks that day done.</small>
      </div>`;
    $('#doneCount').textContent = '0';
    $('#totalCount').textContent = '0';
    $('#summary').textContent = '';
    return;
  }

  let doneGames = 0;
  list.innerHTML = state.games.map((g) => {
    const done = isDone(g);
    if (done) doneGames++;
    const s = streak(g);
    if (confirming === g.id) {
      return `
      <div class="game confirm" style="--c:${esc(g.color)}" data-game="${g.id}">
        ${g.icon ? `<img class="gicon" src="${esc(g.icon)}" alt="" />` : '<span class="swatch"></span>'}
        <span class="gname">Play ${esc(g.name)}?</span>
        <button class="pill" data-cancel>Cancel</button>
        <button class="pill go" data-play>Play</button>
      </div>`;
    }
    return `
      <div class="game ${done ? 'done' : ''} ${isRunning(g) ? 'running' : ''}" style="--c:${esc(g.color)}" data-game="${g.id}"
           title="${isRunning(g) ? 'Running now: counts as done' : done ? 'Done today. Click to undo' : 'Click to mark done'}">
        <span class="badge ${g.exe ? 'launch' : ''}" ${g.exe ? `data-launch title="Play ${esc(g.name)}"` : ''}>${g.icon ? `<img class="gicon" src="${esc(g.icon)}" alt="" />` : '<span class="swatch"></span>'}</span>
        <span class="gname">${esc(g.name)}</span>
        <span class="meta">
          ${s ? `<span class="streak" title="${s}-day streak">${s}d</span>` : ''}
          ${done ? '' : `<span title="Time until daily reset">${fmtLeft(nextReset(g, now) - now)}</span>`}
        </span>
        <span class="check"></span>
      </div>`;
  }).join('');

  $('#doneCount').textContent = doneGames;
  $('#totalCount').textContent = state.games.length;
  $('#summary').textContent = doneGames === state.games.length ? 'all clear' : 'cleared';
}

$('#list').addEventListener('click', (e) => {
  if (justDragged) { justDragged = false; return; } // the click that ends a drag
  if (e.target.closest('[data-add]')) return addGameFromPicker();
  const row = e.target.closest('[data-game]');
  if (!row) return;
  const g = state.games.find((x) => x.id === row.dataset.game);
  if (e.target.closest('[data-launch]')) return askToPlay(g.id);
  if (e.target.closest('[data-cancel]')) return askToPlay(null);
  if (e.target.closest('[data-play]')) return play(g);
  if (confirming === g.id) return; // clicks elsewhere on the confirm row do nothing
  if (isDone(g) && isRunning(g)) return; // it's open right now, so today counts
  setDone(g, !isDone(g));
  save();
  render();
});

/* ---------- drag to reorder ----------
   Hold a row and move it up or down. The other rows slide out of the way as you pass
   their middle, and the new order is saved when you let go. A short press that
   doesn't move is still a normal click. */
let drag = null;
let justDragged = false;

function slideRows(list, change) {
  // FLIP: note where rows are, move them in the DOM, then animate from old to new spot
  const rows = [...list.children];
  const before = new Map(rows.map((r) => [r, r.getBoundingClientRect().top]));
  change();
  for (const r of rows) {
    const dy = before.get(r) - r.getBoundingClientRect().top;
    if (!dy || r === drag.row) continue;
    r.style.transition = 'none';
    r.style.transform = `translateY(${dy}px)`;
    requestAnimationFrame(() => { r.style.transition = 'transform 0.16s ease'; r.style.transform = ''; });
  }
}

$('#list').addEventListener('pointerdown', (e) => {
  if (e.button !== 0 || state.games.length < 2) return;
  const row = e.target.closest('[data-game]');
  if (!row || confirming || e.target.closest('[data-launch], button')) return;
  drag = { row, startY: e.clientY, offset: 0, moved: false };
  row.setPointerCapture(e.pointerId);
});

$('#list').addEventListener('pointermove', (e) => {
  if (!drag) return;
  const list = $('#list');
  const { row } = drag;
  if (!drag.moved) {
    if (Math.abs(e.clientY - drag.startY) < 5) return;
    drag.moved = true;
    row.classList.add('dragging');
    list.classList.add('sorting');
  }
  // move past a neighbour's middle → swap places with it
  const rows = [...list.children];
  const i = rows.indexOf(row);
  const y = e.clientY;
  const prev = rows[i - 1], next = rows[i + 1];
  if (prev && y < prev.getBoundingClientRect().top + prev.offsetHeight / 2) {
    slideRows(list, () => list.insertBefore(row, prev));
  } else if (next && y > next.getBoundingClientRect().top + next.offsetHeight / 2) {
    slideRows(list, () => list.insertBefore(next, row));
  }
  // keep the dragged row under the pointer, but inside the list
  const box = list.getBoundingClientRect();
  const home = row.getBoundingClientRect().top - drag.offset;
  const top = Math.max(box.top - 4, Math.min(y - row.offsetHeight / 2, box.bottom - row.offsetHeight + 4));
  drag.offset = top - home;
  row.style.transform = `translateY(${drag.offset}px)`;
});

function endDrag() {
  if (!drag) return;
  const { row, moved, renderLater } = drag;
  drag = null;
  if (!moved) return;
  justDragged = true;
  setTimeout(() => { justDragged = false; }, 0); // only swallow the click from this release
  row.classList.remove('dragging');
  $('#list').classList.remove('sorting');
  row.style.transform = '';
  const order = [...$('#list').children].map((r) => r.dataset.game);
  const before = state.games.map((g) => g.id).join();
  state.games.sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
  if (state.games.map((g) => g.id).join() !== before) save();
  if (renderLater) render();
}
$('#list').addEventListener('pointerup', endDrag);
$('#list').addEventListener('pointercancel', endDrag);

/* ---------- launching ----------
   Clicking a game's icon asks "Play X?" in that row first, so a stray click never
   starts a game. The question goes away by itself after a few seconds. */
let confirming = null;
let confirmTimer = null;
function askToPlay(id) {
  confirming = id;
  clearTimeout(confirmTimer);
  if (id) confirmTimer = setTimeout(() => askToPlay(null), 6000);
  render();
}
async function play(g) {
  askToPlay(null);
  try {
    await window.api.launchGame(g.id);
  } catch (err) {
    window.api.notify(`Couldn't open ${g.name}`, String(err), g.icon);
  }
}
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && confirming) askToPlay(null); });

/* ---------- game editor ---------- */
/* Reset times are entered in your computer's time. Each game is stored as an hour plus
   the UTC offset it was saved in (your PC's), so the reset math stays the same; a game
   saved in another zone is shown converted to your time. */
const localOffset = () => -new Date().getTimezoneOffset() / 60;
const localResetHour = (g) => (((g.resetHour - g.utcOffset + localOffset()) % 24) + 24) % 24;
function hourOptions(sel) {
  return Array.from({ length: 24 }, (_, h) =>
    `<option value="${h}" ${h === sel ? 'selected' : ''}>${String(h).padStart(2, '0')}:00</option>`).join('');
}
const fileName = (p) => String(p || '').split(/[\\/]/).pop();
function appRow(exe, icon) {
  return `
    <div class="app-row" data-app>
      <input type="hidden" name="exe" value="${esc(exe || '')}" />
      <input type="hidden" name="icon" value="${esc(icon || '')}" />
      ${icon ? `<img class="appicon" src="${esc(icon)}" alt="" />` : '<span class="appicon none"></span>'}
      <span class="appname" title="${esc(exe || '')}">${exe ? esc(fileName(exe)) : 'No app linked'}</span>
      <button class="mini" data-pick>${exe ? 'Change' : 'Choose .exe'}</button>
      ${exe ? '<button class="mini" data-unlink title="Unlink app">✕</button>' : ''}
    </div>`;
}
function editorBlock(g) {
  return `
    <div class="edit" data-id="${g.id || ''}">
      <div class="row">
        <input type="color" name="color" value="${esc(g.color)}" />
        <input class="grow" name="name" placeholder="Game name" value="${esc(g.name)}" />
      </div>
      <div class="row">
        <label>Resets daily at</label>
        <select name="resetHour">${hourOptions(localResetHour(g))}</select>
        <span class="opt">your time</span>
      </div>
      ${appRow(g.exe, g.icon)}
      <button class="del" data-del>Remove game</button>
    </div>`;
}

function openSettings() {
  window.api.beginEdit();
  $('#editor').innerHTML = state.games.map(editorBlock).join('');
  document.body.classList.add('editing');
  $('#list').classList.add('hidden');
  $('#settings').classList.remove('hidden');
}

function saveSettings() {
  const blocks = [...document.querySelectorAll('#editor .edit')];
  state.games = blocks.map((el) => {
    const v = (n) => el.querySelector(`[name="${n}"]`).value;
    const old = state.games.find((g) => g.id === el.dataset.id);
    return {
      id: old ? old.id : uid(),
      name: v('name').trim() || 'Untitled game',
      color: v('color'),
      resetHour: Number(v('resetHour')),
      utcOffset: localOffset(),
      exe: v('exe').trim(),
      icon: v('icon'),
      autoCycle: old ? old.autoCycle : undefined,
      remindedCycle: old ? old.remindedCycle : undefined,
    };
  });
  const ids = new Set(state.games.map((g) => g.id));
  for (const k of Object.keys(state.history)) if (!ids.has(k)) delete state.history[k];

  save();
  closeSettings();
}

function closeSettings() {
  document.body.classList.remove('editing');
  $('#settings').classList.add('hidden');
  $('#list').classList.remove('hidden');
  window.api.editDone();
  render();
}

window.api.onOpenSettings(openSettings);
$('#cancelBtn').onclick = closeSettings;
$('#doneBtn').onclick = saveSettings;

/* "Add game": pick the .exe first, then fill in a new editor block from it */
async function addGameFromPicker() {
  const picked = await window.api.pickGame();
  if (!picked) return;
  if ($('#settings').classList.contains('hidden')) openSettings();
  const used = document.querySelectorAll('#editor .edit').length;
  $('#editor').insertAdjacentHTML('beforeend', editorBlock({
    name: picked.name, exe: picked.exe, icon: picked.icon,
    color: PALETTE[used % PALETTE.length], resetHour: 4, utcOffset: localOffset(),
  }));
  const block = $('#editor').lastElementChild;
  block.scrollIntoView({ block: 'start' });
  block.querySelector('[name="name"]').select();
}
$('#addGameBtn').onclick = addGameFromPicker;

$('#editor').addEventListener('click', async (e) => {
  if (e.target.closest('[data-del]')) return e.target.closest('.edit').remove();
  const row = e.target.closest('[data-app]');
  if (!row) return;
  if (e.target.closest('[data-unlink]')) return (row.outerHTML = appRow('', ''));
  if (e.target.closest('[data-pick]')) {
    const picked = await window.api.pickGame();
    if (picked) row.outerHTML = appRow(picked.exe, picked.icon);
  }
});

/* ---------- game detection ----------
   Main sends the running programs every 15 s. A game's app is the full .exe path you
   picked; it matches a running program at that path or anywhere inside the same folder
   (so picking a launcher still catches the real game it starts from a subfolder).
   Games running as admin (e.g. Genshin) hide their path, so for those the exe file
   name is compared instead.
   Whenever a game is seen running, today is marked done, and it can't be unmarked
   while the game is still open. */
let running = [];
const isRunning = (g) => {
  const exe = (g.exe || '').trim().toLowerCase();
  if (!exe) return false;
  const name = fileName(exe);
  const dir = exe.slice(0, exe.length - name.length); // keeps the trailing backslash
  // folder matching only for a dedicated game folder, never a shared one like D:\Games\ or C:\Windows\
  const folderOk = dir.split(/[\\/]/).filter(Boolean).length >= 3 && !/^[a-z]:[\\/]windows[\\/]/.test(dir);
  return running.some((p) => {
    if (!p.path) return p.name.toLowerCase() === name;
    const path = p.path.toLowerCase();
    return path === exe || (folderOk && path.startsWith(dir));
  });
};
function autoComplete() {
  let changed = false;
  for (const g of state.games) {
    const cycle = cycleId(g);
    if (!isRunning(g) || isDone(g)) continue;
    g.autoCycle = cycle; // last game day it was seen running
    setDone(g, true);
    changed = true;
  }
  if (changed) save();
  render();
}
let loaded = false;
window.api.onProcesses((list) => { running = list; if (loaded) autoComplete(); });

/* ---------- reminders ----------
   When a game isn't done and its reset is closer than the chosen time, send one
   Windows notification for that game day. */
let remindBefore = 0; // minutes, from the tray menu; 0 = off
function checkReminders() {
  if (!remindBefore) return;
  const now = Date.now();
  let changed = false;
  for (const g of state.games) {
    const cycle = cycleId(g, now);
    const left = nextReset(g, now) - now;
    if (isDone(g) || g.remindedCycle === cycle || left > remindBefore * 60e3) continue;
    g.remindedCycle = cycle;
    window.api.notify(`${g.name} isn't done yet`, `Daily resets in ${fmtLeft(left)}.`, g.icon || '');
    changed = true;
  }
  if (changed) save();
}

/* ---------- window state from the tray menu ---------- */
function applyState({ locked, opacity, theme, remindBefore: rb }) {
  remindBefore = rb || 0;
  if (loaded) checkReminders();
  document.body.classList.toggle('locked', locked);
  document.body.classList.toggle('light', theme === 'light');
  document.documentElement.style.setProperty('--bg-a', opacity / 100);
}
window.api.onState(applyState);

(async () => {
  await load();
  running = await window.api.listProcesses();
  loaded = true;
  applyState(await window.api.getState());
  autoComplete();
  checkReminders();
  // refresh countdowns, roll over to the new day and check reminders
  setInterval(() => {
    if ($('#settings').classList.contains('hidden')) render();
    checkReminders();
  }, 30e3);
})();
