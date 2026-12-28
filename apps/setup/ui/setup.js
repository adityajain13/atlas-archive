'use strict';

const { invoke } = window.__TAURI__.core;
const here = window.__TAURI__.window.getCurrentWindow();
const el = (id) => document.getElementById(id);
const OPTIONS = ['start_menu', 'desktop', 'with_windows'];
let folder = '';
let busy = false;
const STAYS = el('remove_lead').textContent;

function showFolder({ folder: path, asks }) {
  folder = path;
  el('asks').hidden = !asks;
  el('folder').textContent = path;
  el('folder').title = path;
}

function show(id) {
  for (const part of ['choose', 'remove', 'working', 'done']) el(part).hidden = part !== id;
}

const leave = () => busy || invoke('finish', { open: null });

el('hide').onclick = () => here.minimize();
el('close').onclick = leave;
el('leave').onclick = leave;
el('keep').onclick = leave;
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

// The library goes only when it is asked for twice: the box, and then a button that says so.
el('delete_library').onchange = () => {
  const all = el('delete_library').checked;
  el('danger').hidden = !all;
  el('remove_lead').textContent = all ? 'This takes the app and your library off this PC.' : STAYS;
  el('remove_go').textContent = all ? 'Uninstall and delete library' : 'Uninstall';
  el('remove_go').className = all ? 'bad' : 'main';
};

el('remove').onsubmit = async (e) => {
  e.preventDefault();
  busy = true;
  el('remove_problem').textContent = '';
  show('working');
  const deleteLibrary = el('delete_library').checked;
  try {
    await invoke('uninstall', { deleteLibrary });
    el('done_lead').textContent = deleteLibrary ? 'The app and its library are gone from this PC.' : 'Your library is still on this PC. Install the app again to go on with it.';
    show('done');
    el('leave').focus();
  } catch (why) {
    el('remove_problem').textContent = String(why);
    show('remove');
  }
  busy = false;
};

invoke('facts').then((f) => {
  showFolder(f.folder);
  for (const o of OPTIONS) el(o).checked = f[o];
  el('version').textContent = `Version ${f.version}`;
  if (f.uninstaller) {
    el('working_title').textContent = 'Uninstalling';
    el('done_title').textContent = 'Uninstalled';
    el('open').hidden = true;
    show('remove');
    el('keep').focus();
    return;
  }
  show('choose');
  if (f.installed) {
    el('lead').textContent = 'You have it already. This updates it and keeps your library.';
    el('go').textContent = 'Update';
    el('done_title').textContent = 'Updated';
  }
  el('go').focus();
});
