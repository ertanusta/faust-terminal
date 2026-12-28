'use strict';
// ---- open file ----
// One file at a time. Its text box is created on opening and dropped on closing, together with its undo history.
let file = null;                   // {path, box, stamp, crlf, locked, edits, savedAt, saving, formatted}
let wanted = '';                   // the file that was clicked and has not arrived yet
const dirty = () => !!file && file.edits !== file.savedAt;
const inFile = () => !!document.activeElement?.closest('#file');
const isMarkdown = (path) => /\.(md|markdown|mdown|mkd)$/i.test(path);
const isPage = (path) => /\.html?$/i.test(path);
const baseName = (path) => path.split('/').pop().replace(control, '\ufffd');

function openFile(path) {
  if (file?.path === path) { refreshFile(); return focusFile(); }
  const open = () => { wanted = path; send({ t: 'open', path }); };
  if (dirty()) twice('o' + path, `${baseName(file.path)} is not saved. Click again to drop the changes.`, open);
  else open();
}
// Claude or another program may have changed it. The text is sent only if it did.
function refreshFile() {
  if (file && !dirty() && !file.saving) send({ t: 'open', path: file.path, stamp: file.stamp });
}
function focusFile() {
  if (file) (file.formatted ? $('#f-view') : file.box).focus({ preventScroll: true });
}

function onFile(m) {
  if (m.path === wanted) {
    wanted = '';
    dropFile();
    showFile(m.path, m.file);
    focusFile();
  } else if (file?.path === m.path && !dirty() && !file.saving) {
    const { box } = file, { scrollTop, scrollLeft, selectionStart } = box;
    Object.assign(file, { stamp: m.file.stamp, crlf: m.file.crlf, locked: m.file.locked });
    box.value = m.file.text;
    box.setSelectionRange(selectionStart, selectionStart);
    Object.assign(box, { scrollTop, scrollLeft });
    if (file.formatted) format();
    drawFile();
  }
}
function showFile(path, { text, stamp, crlf, locked }) {
  const box = Object.assign(el('textarea'), { value: text, spellcheck: false, autocomplete: 'off' });
  box.setAttribute('autocorrect', 'off');
  box.setAttribute('autocapitalize', 'off');
  box.setAttribute('aria-label', baseName(path));
  box.classList.toggle('prose', isMarkdown(path) || /\.(txt|log)$/i.test(path));
  box.oninput = () => {
    const before = dirty();
    file.edits++;
    if (!before) drawFile();
  };
  box.onkeydown = (e) => {
    if (e.key !== 'Tab' || e.shiftKey || e.metaKey || e.ctrlKey || e.altKey || box.readOnly) return;
    e.preventDefault();
    const indent = /^\t/m.test(box.value) ? '\t' : /^ {2}\S/m.test(box.value) ? '  ' : '    ';
    document.execCommand('insertText', false, indent); // keeps the undo history
  };
  $('#file').append(box);
  box.setSelectionRange(0, 0);
  file = { path, box, stamp, crlf, locked, edits: 0, savedAt: 0, saving: false, formatted: false };
  $('#file').hidden = false;
  setFormatted(isMarkdown(path));
}
function dropFile() {
  file?.box.remove();
  file = null;
  $('#f-view').replaceChildren();
  $('#f-changed').hidden = true;
  $('#file').hidden = true;
}
function closeFile() {
  if (!file) return;
  const close = () => { wanted = ''; dropFile(); panes.get(focused)?.term.focus(); };
  if (dirty()) twice('f' + file.path, 'Not saved. Close again to drop the changes.', close);
  else close();
}

function drawFile() {
  $('#f-name').textContent = (dirty() ? '● ' : '') + baseName(file.path);
  $('#f-name').title = file.path;
  $('#f-locked').textContent = file.locked || '';
  file.box.readOnly = !!file.locked;
  $('#f-save').hidden = !!file.locked;
  $('#f-save').disabled = !dirty();
  $('#f-browse').hidden = !isPage(file.path);
  $('#f-format').hidden = !isMarkdown(file.path);
  $('#f-format').textContent = file.formatted ? 'Raw' : 'Formatted';
}
function setFormatted(on) {
  file.formatted = on;
  file.box.hidden = on;
  $('#f-view').hidden = !on;
  // The formatted copy is not kept while the raw text is shown.
  if (on) format();
  else $('#f-view').replaceChildren();
  drawFile();
}
const format = () => send({ t: 'markdown', path: file.path, text: file.box.value });
function onMarkdown(m) {
  // Made by src/editor.rs, which lets no HTML from the file through.
  if (file?.formatted && file.path === m.path) $('#f-view').innerHTML = m.html;
}

function saveFile(force = false) {
  if (!file || file.locked || file.saving || !(dirty() || force)) return;
  file.saving = true;
  file.sent = file.edits;
  const sent = send({ t: 'save', path: file.path, text: file.box.value, crlf: file.crlf, stamp: force ? null : file.stamp });
  if (!sent) { file.saving = false; note('Not connected, not saved'); }
}
function onSaved(m) {
  if (file?.path !== m.path) return;
  file.saving = false;
  if (m.error) return note(m.error);
  $('#f-changed').hidden = !m.changed;
  if (m.changed) return;
  file.stamp = m.stamp;
  file.savedAt = file.sent;
  drawFile();
  note('Saved');
}

$('#f-close').onclick = closeFile;
$('#f-save').onclick = () => saveFile();
$('#f-format').onclick = () => { setFormatted(!file.formatted); focusFile(); };
$('#f-browse').onclick = () => { if (dirty()) note('Showing the saved version'); post('browse ' + file.path); };
$('#f-mine').onclick = () => saveFile(true);
$('#f-theirs').onclick = () => { wanted = file.path; send({ t: 'open', path: file.path }); };
$('#f-view').onclick = (e) => {
  const link = e.target.closest('a[title]');
  if (link && getSelection().isCollapsed) openLink(e, link.title);
};
// A click on the buttons leaves the cursor in the file, so ⌘W does not go to the terminal.
$('#file').onmousedown = (e) => {
  if (e.target.closest('textarea, #f-view')) return;
  e.preventDefault();
  focusFile();
};
$('#file').addEventListener('focusin', (e) => e.relatedTarget?.closest?.('#file') || refreshFile());
