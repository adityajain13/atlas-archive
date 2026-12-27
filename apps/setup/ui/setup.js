'use strict';

const { invoke } = window.__TAURI__.core;
const here = window.__TAURI__.window.getCurrentWindow();
const el = (id) => document.getElementById(id);
const OPTIONS = ['start_menu', 'desktop', 'with_windows'];
let folder = '';
let update = false;
let busy = false;

function showFolder(path) {
  folder = path;
  el('folder').textContent = path;
  el('folder').title = path;
}

function show(id) {
  for (const part of ['choose', 'working', 'done']) el(part).hidden = part !== id;
}

const leave = () => busy || invoke('finish', { open: null });

el('hide').onclick = () => here.minimize();
el('close').onclick = leave;
el('leave').onclick = leave;
el('open').onclick = () => invoke('finish', { open: folder });
addEventListener('keydown', (e) => e.key === 'Escape' && leave());
addEventListener("contextmenu", (e) => e.preventDefault());

el('change').onclick = async () => {
  const picked = await invoke('pick_folder', { now: folder });
  if (picked) showFolder(picked);
};

el('choose').onsubmit = async (e) => {
  e.preventDefault();
  busy = true;
  el('problem').textContent = '';
  show('working');
  try {
    const choices = { folder };
    for (const o of OPTIONS) choices[o] = el(o).checked;
    await invoke('install', { choices });
    show('done');
    el('open').focus();
  } catch (why) {
    el('problem').textContent = String(why);
    show('choose');
  }
  busy = false;
};

invoke('facts').then((f) => {
  showFolder(f.folder);
  for (const o of OPTIONS) el(o).checked = f[o];
  update = f.installed;
  if (update) {
    el('lead').textContent = 'You have it already. This updates it and keeps your library.';
    el('go').textContent = 'Update';
    el('done_title').textContent = 'Updated';
    // Moving an installed copy would leave the old one behind.
    el('change').hidden = true;
  }
  el('go').focus();
});
