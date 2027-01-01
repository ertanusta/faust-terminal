'use strict';
const $ = (s) => document.querySelector(s);
const hash = new URLSearchParams(location.hash.slice(1));
if (hash.get('t')) localStorage.setItem('faust-token', hash.get('t'));
const token = localStorage.getItem('faust-token') || '';
const native = !!window.ipc;
history.replaceState(null, '', location.pathname);
if (native) document.body.classList.add('native');
const post = (m) => native && window.ipc.postMessage(m);

// ---- themes ----
// The first group goes to the page as CSS variables; `ansi` is red, green, yellow, blue, magenta, cyan.
const THEMES = {
  black: { name: 'Black', bg: '#000000', surface: '#0e0f13', line: '#23252d', text: '#d7d9e0', soft: '#aeb2bd', dim: '#7b7f8c', accent: '#ffb454', alert: '#ff7a85', select: '#3a4157' },
  dusty: { name: 'Dusty Blue', bg: '#33445a', surface: '#3d5069', line: '#4c617c', text: '#e0e8f1', soft: '#c4d1df', dim: '#a9bacd', accent: '#abcaea', alert: '#edb1b4', select: '#55708f',
    ansi: ['#edb1b4', '#b4d2b1', '#e3cda3', '#abcaea', '#c9bfe6', '#a8d3da'] },
  dusk: { name: 'Dusk', bg: '#1b2333', surface: '#242e41', line: '#313d54', text: '#cfd8e8', soft: '#acb8cd', dim: '#8391ab', accent: '#8aabdc', alert: '#df949f', select: '#364767',
    ansi: ['#df949f', '#9cc3a0', '#d9bd8b', '#8aabdc', '#ada3d8', '#88bdcd'] },
  mist: { name: 'Mist', bg: '#232c38', surface: '#2c3745', line: '#394656', text: '#d3dce6', soft: '#b2bfcd', dim: '#8d9db0', accent: '#93b4d4', alert: '#d99a9f', select: '#40536a',
    ansi: ['#d99a9f', '#a3c0a0', '#d6bf94', '#93b4d4', '#b3a8cf', '#93c0c6'] },
  iceberg: { name: 'Iceberg', bg: '#1d3044', surface: '#263c53', line: '#345069', text: '#d0dce8', soft: '#aebfd0', dim: '#889db3', accent: '#8fb8dc', alert: '#e69090', select: '#3a5878',
    ansi: ['#e69090', '#b4c894', '#e2b08a', '#8fb8dc', '#aea4d6', '#8fc6d2'] },
  harbor: { name: 'Harbor', bg: '#20383f', surface: '#2a454d', line: '#385862', text: '#d3e2e4', soft: '#b0c6ca', dim: '#8ba6ac', accent: '#8cc3cc', alert: '#e09c98', select: '#3d6370',
    ansi: ['#e09c98', '#a5c9a8', '#dcc08f', '#8cc3cc', '#b3aed6', '#93cfc6'] },
  storm: { name: 'Storm', bg: '#3b4654', surface: '#465262', line: '#566375', text: '#e0e5eb', soft: '#c5cdd7', dim: '#a9b4c1', accent: '#abc4dd', alert: '#e8b2b3', select: '#5f7189',
    ansi: ['#e8b2b3', '#b7ceb6', '#dfcca6', '#abc4dd', '#c8c0de', '#abcdd2'] },
  daylight: { name: 'Daylight', light: true, bg: '#dde6f0', surface: '#cfdbe8', line: '#b9c8d9', text: '#2c3a4e', soft: '#435368', dim: '#566579', accent: '#35608f', alert: '#a33f4b', select: '#b4c9e0',
    ansi: ['#a33f4b', '#3a693f', '#7d5a1c', '#35608f', '#67529b', '#24666f'] },
};
let theme = localStorage.getItem('faust-theme');
if (!Object.hasOwn(THEMES, theme)) theme = 'black';
function termTheme() {
  const t = THEMES[theme];
  const base = { background: t.bg, foreground: t.text, cursor: t.accent, cursorAccent: t.bg, selectionBackground: t.select, brightBlack: t.ansi ? t.dim : '#6b6f7b' };
  if (!t.ansi) return base;
  // Black and white are kept apart from the background, so they are readable in the light theme too.
  Object.assign(base, { black: t.line, white: t.soft, brightWhite: t.text });
  ['red', 'green', 'yellow', 'blue', 'magenta', 'cyan'].forEach((c, i) => {
    base[c] = base['bright' + c[0].toUpperCase() + c.slice(1)] = t.ansi[i];
  });
  return base;
}
// The same colors for Claude Code. The server writes them to ~/.claude/themes/faust.json.
function claudeTheme() {
  const t = THEMES[theme], out = { name: 'Faust', base: t.light ? 'light' : 'dark', overrides: {} };
  if (!t.ansi) return out;
  const [red, green, yellow, blue, magenta, cyan] = t.ansi;
  const rgb = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
  const mix = (a, b, part) => '#' + rgb(a).map((v, i) => Math.round(v + (rgb(b)[i] - v) * part).toString(16).padStart(2, '0')).join('');
  const lift = (c) => mix(c, t.text, .4), tint = (c, part) => mix(t.bg, c, part);
  out.overrides = {
    claude: blue, claudeShimmer: lift(blue), text: t.text, inverseText: t.bg, inactive: t.dim, inactiveShimmer: t.soft, subtle: tint(t.dim, .65),
    suggestion: blue, permission: blue, permissionShimmer: lift(blue), remember: magenta, ide: blue,
    success: green, error: red, warning: yellow, warningShimmer: lift(yellow), merged: magenta,
    promptBorder: tint(t.dim, .7), promptBorderShimmer: t.dim, planMode: cyan, autoAccept: magenta, bashBorder: yellow, fastMode: yellow, fastModeShimmer: lift(yellow),
    diffAdded: tint(green, .2), diffAddedDimmed: tint(green, .1), diffAddedWord: tint(green, .36),
    diffRemoved: tint(red, .2), diffRemovedDimmed: tint(red, .1), diffRemovedWord: tint(red, .36),
    userMessageBackground: t.surface, userMessageBackgroundHover: t.line, bashMessageBackgroundColor: t.surface, memoryBackgroundColor: t.surface, selectionBg: t.select,
    rate_limit_fill: blue, rate_limit_empty: t.line, briefLabelYou: blue, briefLabelClaude: cyan,
  };
  const agents = { red, blue, green, yellow, purple: magenta, cyan, orange: mix(red, yellow, .5), pink: mix(red, magenta, .4) };
  for (const [name, color] of Object.entries(agents)) out.overrides[name + '_FOR_SUBAGENTS_ONLY'] = color;
  return out;
}
const sendTheme = () => send({ t: 'theme', theme: claudeTheme() });
function applyTheme(next = theme) {
  theme = next;
  const t = THEMES[theme], css = document.documentElement.style;
  for (const k of ['bg', 'surface', 'line', 'text', 'soft', 'dim', 'accent', 'alert']) css.setProperty('--' + k, t[k]);
  $('#panel').style.colorScheme = t.light ? 'light' : 'dark';
  for (const p of panes.values()) p.term.options.theme = termTheme();
}

const panes = new Map();           // id -> {term, fit, el, cwd}
let ws, state = { tabs: [], active: 0 }, home = '/';
let focused = 0, fontSize = +localStorage.getItem('faust-font') || 13;
const saved = JSON.parse(localStorage.getItem('faust-ui') || '{}');
let listings = new Map(), expanded = new Set(saved.expanded), treeRoot = '';
let wantFocusNew = false;
let wantName = false, renaming = 0;
let showHidden = !!saved.showHidden;
let full = saved.full !== false;
let claude = { on: false, sessions: [] };
let kept = [], asking = 0;       // sessions kept for later; the pane the closing question is about, or QUIT
let agents = false, quietUntil = 0;
const tiles = new Map();           // session id -> its tile on the agent page
focused = saved.focused || 0;
if (saved.noTree) document.body.classList.add('no-tree');

function remember() {
  const noTree = document.body.classList.contains('no-tree');
  localStorage.setItem('faust-ui', JSON.stringify({ focused, showHidden, noTree, full, expanded: [...expanded] }));
}

// False if there is no connection.
const send = (m) => ws?.readyState === 1 && (ws.send(JSON.stringify(m)), true);
const bytes = (b64) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
// A file name can hold control characters such as a newline; typed raw, they would run as a command.
const control = /[\x00-\x1f\x7f-\x9f]/g;
const quote = (p) => {
  if (/^[\w@%+=:,./-]+$/.test(p)) return p;
  if (p.search(control) < 0) return "'" + p.replaceAll("'", "'\\''") + "'";
  return "$'" + p.replace(/[\\']/g, '\\$&').replace(control, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')) + "'";
};
const activeTab = () => state.tabs.find((t) => t.id === state.active);

function note(text) {
  $('#note').textContent = text;
  clearTimeout(note.timer);
  note.timer = setTimeout(() => ($('#note').textContent = ''), 3500);
}

function connect() {
  ws = new WebSocket(`ws://${location.host}/ws`);
  ws.binaryType = 'arraybuffer';
  ws.onopen = () => {
    send({ t: 'auth', token });
    if (localStorage.getItem('faust-theme')) sendTheme();
  };
  ws.onclose = () => {
    if (file) file.saving = false; // its answer will not come
    note('Connection lost, retrying…');
    setTimeout(connect, 1200);
  };
  ws.onmessage = (e) => {
    if (typeof e.data !== 'string') return output(e.data);
    const m = JSON.parse(e.data);
    if (m.t === 'state') onState(m);
    else if (m.t === 'replay') replay(m);
    else if (m.t === 'ls') onList(m);
    else if (m.t === 'last') onLast(m);
    else if (m.t === 'file') onFile(m);
    else if (m.t === 'saved') onSaved(m);
    else if (m.t === 'markdown') onMarkdown(m);
    else if (m.t === 'claude') { claude = m; drawClaude(); }
    else if (m.t === 'closing') onClosing(m);
    else if (m.t === 'quitting') onQuitting(m);
    else if (m.t === 'kept_all') post('quit');
    else if (m.t === 'kept') { kept = m.sessions; drawKept(); }
    else if (m.t === 'error') { note(m.msg); drawSettings(); }
  };
}

// Past output is drawn in order at the widths it was written at, then fitted to the window.
// xterm's replies during this are not sent to the shell; new output waits until the end.
function replay(m) {
  const p = panes.get(m.id);
  if (!p) return;
  p.term.reset();
  p.start = p.end = null;
  p.pending = [];
  const next = (i) => {
    const part = m.parts[i];
    if (!part) {
      const pending = p.pending;
      p.pending = null;
      if (p.el.clientWidth) p.fit.fit();
      pending.forEach((d) => p.term.write(d));
      claimSize(p);
      return;
    }
    p.term.resize(part.cols, part.rows);
    p.term.write(bytes(part.d), () => next(i + 1));
  };
  next(0);
}

// The first 4 bytes are the pane number, the rest is raw output.
function output(frame) {
  const p = panes.get(new DataView(frame).getUint32(0)), data = new Uint8Array(frame, 4);
  if (!p) return;
  if (p.pending) p.pending.push(data);
  else p.term.write(data);
}

function onState(m) {
  // A terminal that closes elsewhere must not take the cursor out of the file you are typing in.
  const keep = inFile() && m.active === state.active;
  const first = 'home' in m;
  if (first) home = m.home;
  const before = new Set(panes.keys());
  state = m;
  const live = new Set(m.tabs.flatMap((t) => t.panes));
  for (const [id, p] of panes) if (!live.has(id)) { p.term.dispose(); p.el.remove(); panes.delete(id); }
  for (const [id, t] of tiles) if (!live.has(t.pane)) dropTile(id);
  if (asking > 0 && !live.has(asking)) stopAsking();
  // The tab being named was closed; its name box goes with it.
  if (renaming && !m.tabs.some((t) => t.id === renaming)) renaming = 0;

  for (const tab of m.tabs) {
    let grid = document.getElementById('grid-' + tab.id);
    if (!grid) {
      grid = Object.assign(document.createElement('div'), { id: 'grid-' + tab.id, className: 'grid' });
      $('#grids').append(grid);
    }
    const n = tab.panes.length;
    grid.dataset.n = n;
    grid.style.gridTemplateColumns = `repeat(${[1, 1, 2, 3, 2, 3, 3][n]}, minmax(0,1fr))`;
    grid.classList.toggle('on', tab.id === m.active);
    for (const id of tab.panes) if (!panes.has(id)) createPane(id, grid);
  }
  for (const grid of [...$('#grids').children]) if (!m.tabs.some((t) => 'grid-' + t.id === grid.id)) grid.remove();

  drawTabs();
  drawSettings();
  if (first) shown = '';
  tellShown();

  if (first && !m.tabs.length) { newTab(); wantName = false; return; }
  const fresh = [...panes.keys()].filter((id) => !before.has(id));
  const tab = activeTab();
  requestAnimationFrame(() => {
    fitActive();
    if (wantFocusNew && fresh.length) {
      focus(fresh.at(-1));
      wantFocusNew = false;
      if (wantName) { wantName = false; startRename(state.active); }
    }
    else if (tab && !agents && !renaming && !asking) focus(tab.panes.includes(focused) ? focused : tab.panes[0], keep);
  });
}

// On every scroll xterm redraws all rows for the selection, even when there is none and the terminal
// is hidden. That was most of the CPU use. Rows that really change are drawn by a separate path.
function skipEmptySelection(term) {
  const render = term._core?._renderService;
  if (!render?.handleSelectionChanged) return; // a private part of xterm; it may change in an update
  const draw = render.handleSelectionChanged.bind(render);
  let had = false;
  render.handleSelectionChanged = (start, end, column) => {
    const has = !!(start && end);
    if (has || had) draw(start, end, column);
    had = has;
  };
}

// Programs that scroll by themselves, such as Claude Code in full screen, are told about the wheel.
// xterm counts only 30% of a slow trackpad movement and at most one line per event, so scrolling
// came in jumps. Here the program is told once for every line the fingers move.
function wheelByLine(term) {
  const core = term._core, mouse = core?._mouseService, reports = core?.coreMouseService;
  if (!mouse?.getMouseReportCoords || !reports?.triggerMouseEvent) return; // private parts of xterm
  let rest = 0;
  term.attachCustomWheelEventHandler((e) => {
    const height = core._renderService?.dimensions?.css?.cell?.height;
    // Programs that do not ask for the wheel, wheels that count in lines and Shift (sideways) stay with xterm.
    if (['none', 'x10'].includes(term.modes.mouseTrackingMode) || e.deltaMode || e.shiftKey || !height) return true;
    if (rest * e.deltaY < 0) rest = 0; // turning back answers at once
    rest += e.deltaY / height;
    const lines = Math.trunc(rest), at = lines && mouse.getMouseReportCoords(e, core.screenElement);
    rest -= lines;
    if (!at) return false;
    const report = { col: at.col, row: at.row, x: at.x, y: at.y, button: 4, action: lines < 0 ? 0 : 1, ctrl: e.ctrlKey, alt: e.altKey, shift: false };
    for (let i = Math.abs(lines); i > 0; i--) reports.triggerMouseEvent(report);
    return false;
  });
}

// A click on a web address opens it in the browser. Programs can also put a link behind other text (OSC 8).
function openLink(e, url) {
  if (e.button || !/^https?:/i.test(url)) return;
  if (native) post('open ' + url);
  else window.open(url, '_blank', 'noopener');
}
function clickableLinks(term, id) {
  let over = false;
  const hover = (_, url) => { over = true; term.element.title = url; };
  const leave = () => { over = false; term.element.title = ''; };
  // Dragging over an address selects it instead of opening it.
  const activate = (e, url) => term.hasSelection() || openLink(e, url);
  term.options.linkHandler = { activate, hover, leave };
  term.loadAddon(new WebLinksAddon.WebLinksAddon(activate, { hover, leave }));
  // Programs that follow the mouse, such as Claude Code in full screen, are not told about this click;
  // otherwise they could open the link a second time. xterm's own link code has already seen it here.
  term.element.querySelector('.xterm-screen').addEventListener('mousedown', (e) => {
    if (!over || e.button || term.modes.mouseTrackingMode === 'none') return;
    e.preventDefault();
    e.stopPropagation();
    focus(id);
  });
}

function createPane(id, grid) {
  const el = document.createElement('div');
  el.className = 'pane';
  const host = document.createElement('div');
  host.className = 'term';
  el.append(host);
  grid.append(el);
  const term = new Terminal({
    fontFamily: 'ui-monospace, "SF Mono", Menlo, monospace', fontSize, scrollback: 2000,
    theme: termTheme(),
  });
  const fit = new FitAddon.FitAddon();
  term.loadAddon(fit);
  term.open(host);
  skipEmptySelection(term);
  wheelByLine(term);
  clickableLinks(term, id);
  const p = { id, term, fit, el, cwd: '' };
  panes.set(id, p);
  // Shift+Enter: Esc and Enter, which Claude Code and faust.zsh take as a new line. In a full-screen program such as
  // vim, Esc would leave insert mode; there it is Ctrl+J, a new line for both vim and Claude Code.
  term.attachCustomKeyEventHandler((e) => {
    if (e.key !== 'Enter' || !e.shiftKey || e.metaKey || e.ctrlKey || e.altKey || e.isComposing) return true;
    e.preventDefault();
    if (e.type === 'keydown') term.input(term.buffer.active.type === 'alternate' ? '\n' : '\x1b\r');
    return false;
  });
  term.onData((d) => !p.pending && performance.now() > quietUntil && send({ t: 'in', id, d }));
  // Drawing past output switches to old sizes; the running program is not told about them.
  term.onResize(() => !p.pending && claimSize(p));
  term.parser.registerOscHandler(7, (url) => {
    p.cwd = url.replace(/^file:\/\/[^/]*/, '');
    if (id === focused) showTree(p.cwd);
    drawTabs();
    return true;
  });
  // faust.zsh reports where the output of a command starts (C) and ends (D).
  term.parser.registerOscHandler(133, (mark) => {
    if (mark[0] === 'C') {
      p.start?.dispose();
      p.end?.dispose();
      p.start = term.registerMarker(0);
      p.end = null;
    } else if (mark[0] === 'D' && p.start && !p.end) {
      p.end = term.registerMarker(0);
      p.endColumn = term.buffer.active.cursorX;
    }
    return true;
  });
  el.addEventListener('mousedown', () => focus(id));
  if (el.clientWidth) fit.fit();
}

// With `keep` the cursor stays where it is, such as in the open file.
function focus(id, keep = false) {
  const p = panes.get(id);
  if (!p) return;
  focused = id;
  send({ t: 'focus', id });
  for (const other of panes.values()) other.el.classList.toggle('focus', other === p);
  if (!keep) p.term.focus();
  showTree(p.cwd || home);
  drawTabs();
  remember();
}

// ---- copying the last output ----
// Nothing is kept for this: Claude's reply is read from its record, a command's output from the terminal's history.
const copyLast = () => panes.has(focused) && send({ t: 'last', id: focused });
function onLast(m) {
  const p = panes.get(m.id);
  if (!p) return;
  const text = m.claude ? m.text : lastOutput(p);
  if (!text) return toast(p, 'Nothing to copy');
  // The window writes to the clipboard; WebKit allows a page to do it only right after a key press.
  if (native) post('copy ' + text);
  else navigator.clipboard?.writeText(text);
  toast(p, '✓ Copied');
}
function lastOutput(p) {
  const buffer = p.term.buffer.normal;
  if (!p.start || p.end?.isDisposed) return '';
  // If the start is gone, it was cleared or pushed out of the history: what is left starts at the top.
  const from = p.start.isDisposed ? 0 : p.start.line;
  const to = p.end ? p.end.line : buffer.baseY + buffer.cursorY;
  const column = p.end ? p.endColumn : buffer.cursorX;
  let text = '';
  for (let y = from; y <= to; y++) {
    const line = buffer.getLine(y);
    if (!line) break;
    // A long line continues on the next row; it is put back together.
    const wraps = y < to && buffer.getLine(y + 1)?.isWrapped;
    if (y > from && !line.isWrapped) text += '\n';
    text += line.translateToString(!wraps, 0, y === to ? column : undefined);
  }
  return text.replace(/^\n+|\s+$/g, '');
}
function toast(p, text) {
  p.el.querySelector('.toast')?.remove();
  const t = el('div', 'toast', text);
  p.el.append(t);
  setTimeout(() => t.remove(), 1200);
}

const visiblePanes = () => agents ? [...tiles.values()].map((t) => t.pane) : activeTab()?.panes || [];
// The server holds back the output of the rest and sends it once a second.
let shown = '';
function tellShown() {
  const open = !document.hidden && (!native || document.body.classList.contains('open'));
  const ids = open ? visiblePanes() : [];
  if (shown !== (shown = JSON.stringify(ids))) send({ t: 'show', ids });
}
document.addEventListener('visibilitychange', tellShown);
function fitActive() {
  for (const id of visiblePanes()) {
    const p = panes.get(id);
    if (p && p.el.clientWidth) p.fit.fit();
  }
}
// The terminal's size follows the visible pane.
function claimSize(p) {
  if (p.el.clientWidth) send({ t: 'resize', id: p.id, cols: p.term.cols, rows: p.term.rows });
}
function claimActive() {
  fitActive();
  for (const id of visiblePanes()) if (panes.has(id)) claimSize(panes.get(id));
}
document.addEventListener('visibilitychange', () => !document.hidden && !native && claimActive());
const resized = new ResizeObserver(() => fitActive());
resized.observe($('#grids'));
resized.observe($('#tiles'));

function tabLabel(tab, i) {
  if (tab.name) return tab.name;
  const id = tab.panes.includes(focused) ? focused : tab.panes[0];
  const cwd = panes.get(id)?.cwd;
  return cwd && cwd !== home ? cwd.split('/').pop() || '/' : `Tab ${i + 1}`;
}

function drawTabs() {
  if (renaming) return; // keep the name being typed
  $('#tabs').replaceChildren(...state.tabs.map((tab, i) => {
    const b = document.createElement('button');
    b.textContent = tabLabel(tab, i);
    b.title = `⌘${i + 1} · click twice to rename`;
    b.dataset.tab = tab.id;
    b.style.setProperty('--tab', sheet?.colors[tab.color % sheet.colors.length][0] || 'transparent');
    b.className = tab.id === state.active && !agents ? 'on' : '';
    b.onclick = () => clickTab(tab.id);
    return b;
  }));
}

// The second click may come later than that of a double click; on the same tab it can mean nothing else.
let clicked = { id: 0, at: 0 };
function clickTab(id) {
  const now = performance.now(), again = clicked.id === id && now - clicked.at < 1000;
  clicked = { id: again ? 0 : id, at: now };
  if (again) startRename(id);
  else goToTab(id);
}

// Puts a name box in place of the tab button. Enter or a click outside saves, Esc cancels.
function startRename(id) {
  const button = $(`#tabs [data-tab="${id}"]`);
  const tab = state.tabs.find((t) => t.id === id);
  if (!button || !tab) return;
  renaming = id;
  const label = button.textContent;
  const input = Object.assign(document.createElement('input'), {
    className: 'tab-name', value: label, placeholder: 'Tab name', maxLength: 40, spellcheck: false,
  });
  const finish = (save) => {
    if (renaming !== id) return;
    renaming = 0;
    if (save) {
      // An unnamed tab goes by its folder or number; that is not made its name unless it was typed.
      const name = !tab.name && input.value === label ? '' : input.value.trim();
      tab.name = name || null;
      send({ t: 'rename', tab: id, name });
    }
    drawTabs();
  };
  input.onkeydown = (e) => {
    if (e.key !== 'Enter' && e.key !== 'Escape') return;
    e.preventDefault();
    finish(e.key === 'Enter');
    panes.get(focused)?.term.focus();
  };
  input.onblur = () => finish(true);
  button.replaceWith(input);
  input.focus();
  input.select();
}

// ---- file tree ----
const treeShown = () => !agents && !document.body.classList.contains('no-tree');
const inTree = (dir) => dir === treeRoot || (expanded.has(dir) && dir.startsWith(treeRoot === '/' ? '/' : treeRoot + '/'));
function showTree(path) {
  if (!path) return;
  const moved = path !== treeRoot;
  treeRoot = path;
  // Do not keep the listing of every visited directory in memory.
  for (const dir of listings.keys()) if (!inTree(dir)) listings.delete(dir);
  if (!treeShown()) return;
  if (moved) drawTree();
  // When the directory changes several times in a row, only the last one is read.
  clearTimeout(showTree.timer);
  showTree.timer = setTimeout(() => {
    send({ t: 'ls', path: treeRoot });
    for (const dir of expanded) if (dir !== treeRoot && inTree(dir)) send({ t: 'ls', path: dir });
  }, 60);
}
// The listing is requested after every command; the tree is redrawn only if it changed.
function onList(m) {
  if (!inTree(m.path)) return;
  const old = listings.get(m.path);
  if (old && JSON.stringify(old) === JSON.stringify(m.entries)) return;
  listings.set(m.path, m.entries);
  drawTree();
}

function type(text) {
  send({ t: 'in', id: focused, d: text });
  panes.get(focused)?.term.focus();
}

let treeRows = [];
function drawTree() {
  if ($('#root-name').title !== treeRoot) {
    $('#root-name').textContent = treeRoot.split('/').pop() || '/';
    $('#root-name').title = treeRoot;
  }
  // The old one stays until the new directory's listing arrives.
  if (!listings.has(treeRoot)) return;
  treeRows = [];
  const walk = (dir, depth) => {
    for (const entry of listings.get(dir) || []) {
      if (!showHidden && entry.name.startsWith('.')) continue;
      const path = `${dir === '/' ? '' : dir}/${entry.name}`;
      treeRows.push({ path, name: entry.name, dir: entry.dir, depth });
      if (entry.dir && expanded.has(path)) walk(path, depth + 1);
    }
  };
  walk(treeRoot, 0);
  // Rows are reused instead of recreated: every redraw used to throw away hundreds of buttons.
  const files = $('#files');
  while (files.children.length > treeRows.length) files.lastChild.remove();
  treeRows.forEach((r, i) => {
    const b = files.children[i] || files.appendChild(document.createElement('button'));
    const text = (r.dir ? (expanded.has(r.path) ? '▾ ' : '▸ ') : '  ') + r.name.replace(control, '\ufffd');
    if (b.textContent === text && b.depth === r.depth) return;
    b.depth = r.depth;
    b.className = 'row ' + (r.dir ? 'dir' : 'file');
    b.style.paddingLeft = 10 + r.depth * 13 + 'px';
    b.textContent = text;
    b.title = r.dir ? 'Click: open/close · Double-click: type cd' : 'Click: open · ⌘-click: type the path in the terminal';
  });
}
$('#files').onclick = (e) => {
  const r = treeRows[[...$('#files').children].indexOf(e.target.closest('.row'))];
  if (!r) return;
  if (!r.dir) return e.metaKey ? type(quote(r.path) + ' ') : openFile(r.path);
  if (e.detail === 2) return type('cd ' + quote(r.path));
  if (expanded.has(r.path)) expanded.delete(r.path);
  else { expanded.add(r.path); send({ t: 'ls', path: r.path }); }
  remember();
  drawTree();
};

// ---- agent page ----
const MAX_TILES = 6;
const RANK = { waiting: 0, working: 1, background: 2, idle: 3 };
const STATUS = { working: 'Working', background: 'Running a background task', idle: 'Done' };

function ago(ms) {
  const m = Math.max(0, Math.floor((Date.now() - ms) / 60000));
  return m < 1 ? 'now' : m < 60 ? m + 'm' : m < 1440 ? Math.floor(m / 60) + 'h' : Math.floor(m / 1440) + 'd';
}
function el(tag, className, text) {
  return Object.assign(document.createElement(tag), { className, textContent: text || '' });
}
const setText = (node, text) => { if (node.textContent !== text) node.textContent = text; };

function statusText(s) {
  if (s.status !== 'waiting') return STATUS[s.status];
  const why = s.waiting_for || '';
  return /permission|approval/.test(why) ? 'Needs your approval' : /question|input/.test(why) ? 'Has a question for you' : 'Needs you';
}

// Sessions often share a directory, so the tab comes first and the directory is left out if it says the same.
const dirOf = (s) => s.project === s.tab ? '' : s.project;

function drawClaude() {
  const list = claude.sessions;
  const count = (s) => list.filter((x) => x.status === s).length;
  const waiting = count('waiting'), working = count('working'), background = count('background');
  const badge = $('#b-claude');
  badge.hidden = !claude.on;
  badge.className = [waiting ? 'waiting' : working ? 'working' : '', agents ? 'on' : ''].join(' ').trim();
  setText(badge, `Claude ${list.length}` + (waiting ? ` · ${waiting} waiting` : working ? ` · ${working} working` : background ? ` · ${background} background` : list.length ? ' · idle' : ''));
  drawSettings();
  drawUsage();
  if (agents) claude.on ? drawAgents() : closeAgents();
}

// Waiting ones come first. Their places stay fixed while the page is open, so a tile never moves while you type.
function openAgents() {
  if (!claude.on) return;
  for (const id of [...tiles.keys()]) dropTile(id);
  agents = true;
  // If the page opens while you are typing in a terminal, that Enter must not approve a command.
  quietUntil = performance.now() + 500;
  document.body.classList.add('agents');
  drawClaude();
  drawKept();
  drawTabs();
  const first = tiles.values().next().value;
  if (first) focus(first.pane);
  animate();
}
function closeAgents() {
  if (!agents) return;
  agents = false;
  for (const id of [...tiles.keys()]) dropTile(id);
  document.body.classList.remove('agents');
  $('#rest').replaceChildren();
  $('#rest').dataset.looks = '';
  animate();
  tellShown();
  fitActive();
  drawClaude();
  const tab = activeTab();
  if (tab) focus(tab.panes.includes(focused) ? focused : tab.panes[0]);
}
const toggleAgents = () => agents ? closeAgents() : openAgents();

function goToTab(id) {
  const same = id === state.active;
  closeAgents();
  if (!same) send({ t: 'activate', tab: id });
}

// The terminal itself is moved; no copy is opened.
function addTile(s) {
  const p = panes.get(s.pane);
  if (!p || [...tiles.values()].some((t) => t.pane === s.pane)) return;
  const t = { pane: s.pane, root: el('section', 'tile'), face: sprite(3), name: el('b'), dir: el('small'), title: el('span'), status: el('div', 't-status'), time: el('time') };
  const header = el('header'), words = el('div'), top = el('div', 't-top'), open = el('button', '', 'Go to tab');
  open.onclick = () => {
    const tab = state.tabs.find((x) => x.panes.includes(s.pane));
    if (tab) { focused = s.pane; goToTab(tab.id); }
  };
  top.append(t.name, t.dir, t.title);
  words.append(top, t.status);
  header.append(t.face, words, t.time, open);
  t.root.append(header, p.el);
  tiles.set(s.id, t);
  $('#tiles').append(t.root);
}
// Removes the tile and puts the terminal back in its tab.
function dropTile(id) {
  const t = tiles.get(id);
  tiles.delete(id);
  const tab = state.tabs.find((x) => x.panes.includes(t.pane)), grid = tab && document.getElementById('grid-' + tab.id);
  if (grid && panes.has(t.pane)) {
    const after = tab.panes.slice(tab.panes.indexOf(t.pane) + 1).map((x) => panes.get(x)?.el).find((x) => x?.parentNode === grid);
    grid.insertBefore(panes.get(t.pane).el, after || null);
  }
  t.root.remove();
}

function drawAgents() {
  const list = claude.sessions, before = tiles.size;
  for (const [id, t] of tiles) if (!list.some((s) => s.id === id && s.pane === t.pane)) dropTile(id);
  const wanted = list.filter((s) => s.status !== 'idle' && !tiles.has(s.id)).sort((a, b) => RANK[a.status] - RANK[b.status] || a.since - b.since);
  for (const s of wanted) if (tiles.size < MAX_TILES) addTile(s);

  for (const s of list) {
    const t = tiles.get(s.id);
    if (!t) continue;
    t.root.className = 'tile ' + s.status;
    setText(t.name, s.tab);
    setText(t.dir, dirOf(s));
    setText(t.title, s.name);
    setText(t.status, statusText(s));
    setText(t.time, ago(s.since));
    pose(t.face, s);
  }
  const n = tiles.size;
  $('#tiles').style.gridTemplateColumns = `repeat(${[1, 1, 2, 3, 2, 3, 3][n]}, minmax(0,1fr))`;
  tellShown();
  if (n !== before) requestAnimationFrame(claimActive);

  const rest = list.filter((s) => !tiles.has(s.id));
  const looks = rest.map((s) => [s.id, s.pane, s.tab, s.project, s.color, s.status, ago(s.since)].join()).join(';');
  if ($('#rest').dataset.looks !== looks) drawRest(rest);
  $('#rest').dataset.looks = looks;
  setText($('#calm'), n ? '' : list.length ? 'Nothing needs you. Pick a session below to open it.' : 'No Claude sessions in Faust yet. Run claude in a tab.');
}
function drawRest(rest) {
  $('#rest').replaceChildren(...rest.map((s) => {
    const b = el('button'), face = sprite(2), words = el('span');
    words.append(el('b', '', s.tab), el('small', '', dirOf(s)), `${statusText(s)} ${ago(s.since)}`);
    b.title = s.name;
    b.append(face, words);
    b.onclick = () => { if (tiles.size >= MAX_TILES) dropTile([...tiles.keys()].at(-1)); addTile(s); drawAgents(); focus(s.pane); };
    pose(face, s);
    return b;
  }));
}

// ---- kept sessions ----
function drawKept() {
  $('#kept').hidden = !kept.length;
  $('#kept').replaceChildren(el('h2', '', 'Saved'), ...kept.map((k) => {
    const row = el('div'), open = el('button'), x = el('button', 'x', '✕');
    open.append(el('b', '', k.title || k.project), el('small', '', [k.title && k.project, ago(k.at)].filter(Boolean).join(' · ')));
    open.title = `Continue in ${k.cwd}`;
    open.onclick = () => { const s = size(); closeAgents(); wantFocusNew = true; wantName = false; send({ t: 'resume', session: k.id, ...s }); };
    x.title = 'Take off this list';
    x.setAttribute('aria-label', `Take ${k.title || k.project} off this list`);
    x.onclick = () => twice('k' + k.id, 'Press again to take it off the list', () => send({ t: 'forget', session: k.id }));
    row.append(open, x);
    return row;
  }));
}

// ---- Mefisto ----
// The frames are in ui/mefisto.txt; the bubble at the notch uses the same file.
const INK = { W: '#ffffff', K: '#14161c', S: '#c9ccd6', z: '#c9ccd6', G: '#8b90a0', g: '#4b4f5c', C: '#7a4a2a', R: '#ff5c6a' };
let sheet = null, beat = 0, beating = 0;
async function loadSheet() {
  const lines = (await (await fetch('/mefisto.txt')).text()).split('\n');
  const colors = lines.filter((l) => l.startsWith('color ')).map((l) => l.split(' ').slice(1).map((c) => '#' + c));
  const frames = {};
  lines.forEach((l, i) => { if (l.startsWith('frame ')) (frames[l.slice(6)] ??= []).push(lines.slice(i + 1, i + 20)); });
  sheet = { colors, frames };
  paintAll();
  drawTabs();
}
function sprite(zoom) {
  const c = Object.assign(document.createElement('canvas'), { width: 22, height: 19 });
  c.style.width = 22 * zoom + 'px';
  c.style.height = 19 * zoom + 'px';
  return c;
}
function pose(c, s) {
  const fresh = Date.now() - s.since < 10 * 60000;
  const next = { waiting: 'waiting', working: 'working', background: 'working', idle: fresh ? 'done' : 'sleep' }[s.status];
  if (c.dataset.pose === next && c.dataset.color === String(s.color)) return;
  Object.assign(c.dataset, { pose: next, color: s.color });
  paint(c);
}
function paint(c) {
  if (!sheet || !c.dataset.pose) return;
  const g = c.getContext('2d'), name = c.dataset.pose, [body, shade] = sheet.colors[c.dataset.color % sheet.colors.length];
  g.clearRect(0, 0, 22, 19);
  sheet.frames[name][beat % 2].forEach((row, y) => [...row].forEach((ch, x) => {
    if (ch === '.') return;
    g.globalAlpha = name === 'sleep' && ch !== 'z' ? .6 : 1;
    g.fillStyle = ch === 'B' ? body : ch === 'D' ? shade : INK[ch];
    g.fillRect(x, y, 1, 1);
  }));
}
const paintAll = () => document.querySelectorAll('#agents canvas').forEach(paint);
// The characters move only while the page is really visible.
function animate() {
  const on = agents && !document.hidden && (!native || document.body.classList.contains('open')) && !matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (on === !!beating) return;
  if (on) { beating = setInterval(() => { beat ^= 1; paintAll(); }, 420); }
  else { clearInterval(beating); beating = 0; }
}
document.addEventListener('visibilitychange', animate);

// The account's usage. Once a window has reset its new value is unknown, so it is hidden.
function drawUsage() {
  const u = claude.usage || {}, now = Date.now(), box = $('#usage');
  const windows = [['5h', '5-hour limit', u.five_hour], ['Week', 'Weekly limit', u.seven_day]]
    .filter(([, , w]) => w && w.resets_at * 1000 > now);
  box.hidden = !claude.on || !windows.length;
  if (box.hidden) return;
  box.classList.toggle('old', now - u.at > 30 * 60000);
  box.replaceChildren(...windows.map(([short, , w]) => {
    const item = el('span', w.used >= 85 ? 'low' : '', short + ' ');
    item.append(el('b', '', w.used + '%'));
    return item;
  }), 'used');
  const when = (s) => new Date(s * 1000).toLocaleString('en-GB', { weekday: 'short', hour: '2-digit', minute: '2-digit' });
  const age = ago(u.at);
  box.title = ['Claude usage', ...windows.map(([, name, w]) => `${name}: ${w.used}% used, resets ${when(w.resets_at)}`),
    age === 'now' ? 'Updated just now' : `Updated ${age} ago`].join('\n');
}

// Elapsed times are refreshed only while the window is visible.
setInterval(() => claude.on && !document.hidden && (!native || document.body.classList.contains('open')) && drawClaude(), 30000);

// ---- settings ----
function drawSettings() {
  $('#s-claude').checked = claude.on;
  $('#s-alerts').checked = !!claude.alerts;
  $('#s-voice').checked = !!claude.voice;
}
$('#themes').append(...Object.entries(THEMES).map(([id, t]) => {
  const label = el('label'), radio = Object.assign(document.createElement('input'), { type: 'radio', name: 'theme', value: id, checked: id === theme });
  label.style.cssText = `background:${t.bg};color:${t.text};--dot:${t.accent}`;
  radio.onchange = () => { applyTheme(id); localStorage.setItem('faust-theme', id); sendTheme(); };
  label.append(radio, t.name);
  return label;
}));
function toggleSettings(open = $('#settings').hidden) {
  $('#settings').hidden = !open;
  $('#b-settings').classList.toggle('on', open);
  if (!open) panes.get(focused)?.term.focus();
}
$('#b-settings').onclick = () => toggleSettings();
$('#s-claude').onchange = (e) => send({ t: 'claude', on: e.target.checked });
$('#s-alerts').onchange = (e) => send({ t: 'alerts', on: e.target.checked });
$('#s-voice').onchange = (e) => send({ t: 'voice', on: e.target.checked });
$('#b-claude').onclick = toggleAgents;

// ---- actions ----
const size = () => { const t = panes.get(focused)?.term; return { cols: t?.cols || 100, rows: t?.rows || 30 }; };
const newTab = () => { closeAgents(); wantFocusNew = wantName = true; send({ t: 'new_tab', ...size(), cwd: panes.get(focused)?.cwd || null }); };
const split = () => { closeAgents(); wantFocusNew = true; wantName = false; send({ t: 'split', tab: state.active, ...size(), cwd: panes.get(focused)?.cwd || null }); };

let armed = 0;
function twice(key, message, action) {
  if (armed === key) { armed = 0; return action(); }
  armed = key;
  note(message);
  setTimeout(() => (armed = 0), 2000);
}
const closeTwice = (id) => twice('w' + id, 'Press ⌘W again to close', () => send({ t: 'close', id }));
// The server knows whether Claude Code runs there, also when the agent page is off.
const closePane = () => armed === 'w' + focused ? closeTwice(focused) : send({ t: 'closing', id: focused });
function onClosing(m) {
  if (m.id !== focused || asking) return;
  if (!m.claude) return closeTwice(m.id);
  ask(m.id, 'Save this Claude session?', 'Close without saving', 'Save and close');
  const tab = state.tabs.find((t) => t.panes.includes(m.id));
  setText($('#k-about'), (m.busy ? 'Claude is not done here yet; closing stops it. ' : '') + 'You can open a saved session again from the agent page.');
  $('#k-note').value = tab?.name || '';
  $('#k-note').placeholder = m.name || 'A few words to remember it by';
  $('#k-note').focus();
  $('#k-note').select();
}
const QUIT = -1;
function ask(about, title, drop, save) {
  asking = about;
  setText($('#k-title'), title);
  $('#keep').setAttribute('aria-label', title);
  setText($('#k-drop'), drop);
  setText($('#k-save'), save);
  $('#k-note').hidden = about === QUIT;
  $('#keep').hidden = false;
}
const quitTwice = () => twice('q', dirty() ? 'The open file is not saved. Press again to quit.' : 'This closes every terminal. Press again.', () => post('quit'));
function onQuitting(m) {
  if (asking) return;
  const names = m.sessions, n = names.length;
  if (!n) return quitTwice();
  ask(QUIT, n > 1 ? `Save ${n} open Claude sessions?` : 'Save the open Claude session?', 'Quit without saving', 'Save and quit');
  const list = names.slice(0, 6).join(', ') + (n > 6 ? ` and ${n - 6} more` : '');
  setText($('#k-about'), `${list}. Quitting closes every terminal.` + (dirty() ? ' The open file is not saved.' : ''));
  $('#k-save').focus();
}
function stopAsking() {
  asking = 0;
  $('#keep').hidden = true;
  panes.get(focused)?.term.focus();
}
$('#keep').onsubmit = (e) => {
  e.preventDefault();
  // Faust quits once the server says they are saved.
  if (asking === QUIT) { send({ t: 'keep_all' }); return stopAsking(); }
  send({ t: 'keep', id: asking, note: $('#k-note').value });
  note(claude.on ? 'Saved. It is on the agent page (⌘J).' : 'Saved. Turn on the agent page in the settings to see it.');
  stopAsking();
};
$('#k-drop').onclick = () => { if (asking === QUIT) post('quit'); else send({ t: 'close', id: asking }); stopAsking(); };
$('#k-cancel').onclick = stopAsking;

function applyFull() {
  document.body.classList.toggle('full', full);
  $('#b-full').textContent = full ? 'Shrink' : 'Full screen';
  post(full ? 'full' : 'window');
}
function toggleFull() {
  full = !full;
  applyFull();
  remember();
}
function toggleTree() {
  if (agents) return;
  document.body.classList.toggle('no-tree');
  remember();
  showTree(treeRoot);
  requestAnimationFrame(fitActive);
}
function applyFont() {
  document.documentElement.style.setProperty('--font', fontSize + 'px');
  for (const p of panes.values()) p.term.options.fontSize = fontSize;
}
function zoom(step) {
  fontSize = Math.max(9, Math.min(24, fontSize + step));
  localStorage.setItem('faust-font', fontSize);
  applyFont();
  fitActive();
}

$('#b-tree').onclick = toggleTree;
$('#b-hidden').classList.toggle('on', showHidden);
$('#b-hidden').onclick = () => {
  showHidden = !showHidden;
  $('#b-hidden').classList.toggle('on', showHidden);
  remember();
  drawTree();
};
$('#b-tab').onclick = newTab;
$('#b-split').onclick = split;
$('#b-full').onclick = toggleFull;
$('#b-quit').onclick = () => armed === 'q' ? quitTwice() : send({ t: 'quitting' });

window.addEventListener('keydown', (e) => {
  post('engaged');
  if (e.key === 'Escape' && !e.metaKey && !$('#settings').hidden) { e.preventDefault(); e.stopPropagation(); return toggleSettings(false); }
  if (asking) {
    if (e.key === 'Escape') { e.preventDefault(); stopAsking(); }
    // Only editing keys; ⌘W pressed twice out of habit must not close anything.
    if (e.metaKey && !/^([acvxz]|arrow.*|backspace)$/i.test(e.key)) e.preventDefault();
    e.stopPropagation();
    return;
  }
  if (!e.metaKey || e.ctrlKey || e.altKey) return;
  const k = e.key.toLowerCase();
  const step = (d) => { const list = visiblePanes(); if (list.length) focus(list[(list.indexOf(focused) + d + list.length) % list.length]); };
  const actions = {
    t: newTab, d: split, enter: toggleFull, escape: () => post('hide'), w: closePane, b: toggleTree,
    j: toggleAgents,
    // On some layouts, such as Turkish Q, 1Password takes ⌘, for itself (it is ⌘\ there); hence ⌘S.
    s: () => toggleSettings(), ',': () => toggleSettings(),
    k: () => panes.get(focused)?.term.clear(),
    '[': () => step(-1), ']': () => step(1),
    '+': () => zoom(1), '=': () => zoom(1), '-': () => zoom(-1),
  };
  let action = actions[k];
  if (inFile()) action = { s: () => saveFile(), w: closeFile }[k] || action;
  // xterm does not handle ⌘⌫, ⌘← and ⌘→. Text fields such as the name box keep the browser's own editing.
  const edit = { backspace: '\x15', arrowleft: '\x01', arrowright: '\x05' }[k];
  if (edit && e.target.matches?.('.xterm-helper-textarea')) action = () => send({ t: 'in', id: focused, d: edit });
  if (k === 'c' && e.shiftKey) action = copyLast; // plain ⌘C is left to the Edit menu
  if (/^[1-9]$/.test(k)) action = () => state.tabs[k - 1] && goToTab(state.tabs[k - 1].id);
  if (!action) return;
  e.preventDefault();
  e.stopPropagation();
  action();
}, true);
window.addEventListener('mousedown', (e) => {
  post('engaged');
  if (!$('#settings').hidden && !e.target.closest('#settings, #b-settings')) toggleSettings(false);
  if (asking && !e.target.closest('#keep')) stopAsking();
}, true);

// The native window calls these.
window.faust = {
  // `toAgents`: the bubble at the notch was clicked.
  open(notchWidth, barHeight, toAgents) {
    document.documentElement.style.setProperty('--notch-w', notchWidth + 'px');
    document.documentElement.style.setProperty('--bar-h', barHeight + 'px');
    requestAnimationFrame(() => {
      document.body.classList.add('open');
      tellShown();
      if (claude.on && (toAgents || agents || claude.sessions.some((s) => s.status === 'waiting'))) return openAgents();
      claimActive();
      drawClaude();
      if (!renaming && !asking) focus(focused, inFile());
      refreshFile();
    });
  },
  close() { document.body.classList.remove('open'); animate(); tellShown(); },
};

applyTheme();
applyFont();
// Both use functions from file.js, which is read after this script.
addEventListener('DOMContentLoaded', () => { connect(); post('ready'); });
loadSheet();
applyFull();
