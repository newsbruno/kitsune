'use strict';

const paths = {
  contacts: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/>',
  pipeline: '<rect x="3" y="4" width="5" height="16" rx="1.5"/><rect x="10" y="4" width="5" height="11" rx="1.5"/><rect x="17" y="4" width="4" height="7" rx="1.5"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  arrow: '<path d="M4 12h16m-6-6 6 6-6 6"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  x: '<path d="m6 6 12 12M6 18 18 6"/>',
  search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m16 16 4 4"/>',
  filter: '<path d="M4 7h16M7 12h10M10 17h4"/>',
  sort: '<path d="M8 4v16m-4-4 4 4 4-4M16 4h4m-4 5h3m-3 5h2"/>',
  chevron: '<path d="m7 10 5 5 5-5"/>',
  right: '<path d="m9 5 7 7-7 7"/>',
  trend: '<path d="m3 17 6-6 4 4 8-10m-6 0h6v6"/>',
  trophy: '<path d="M8 3h8v5a4 4 0 0 1-8 0V3Zm4 9v6m-4 3h8m-6-3h4M8 5H4v2a4 4 0 0 0 4 4m8-6h4v2a4 4 0 0 1-4 4"/>',
  lock: '<rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V6a4 4 0 0 1 8 0v4m-4 5v2"/>',
  check: '<path d="m5 12 4 4L19 6"/>',
  mail: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 6 9 7 9-7"/>',
  building: '<rect x="5" y="3" width="14" height="18" rx="1"/><path d="M9 7h1m4 0h1m-6 4h1m4 0h1m-5 10v-6h4v6"/>',
  dollar: '<path d="M12 2v20m5-16H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6"/>',
  calendar: '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M16 3v4M8 3v4M3 11h18m-14 4h2m4 0h2"/>',
  note: '<path d="M21 11.5a8.5 8.5 0 0 1-8.5 8.5 9 9 0 0 1-4-.9L3 21l1.9-5.5a9 9 0 0 1-.9-4A8.5 8.5 0 0 1 12.5 3H13a8.5 8.5 0 0 1 8 8v.5Z"/>',
  edit: '<path d="m15 5 4 4M4 20l4-1L20 7a2.8 2.8 0 0 0-4-4L4 15l-1 6"/>',
  alert: '<circle cx="12" cy="12" r="9"/><path d="M12 7v6m0 4h.01"/>'
};
const icon = (name) => `<svg class="icon" aria-hidden="true" viewBox="0 0 24 24">${paths[name] || paths.contacts}</svg>`;
document.querySelectorAll('[data-icon]').forEach(el => { el.innerHTML = icon(el.dataset.icon); });
const $ = (id) => document.getElementById(id);
const esc = (value) => String(value ?? '').replace(/[&<>"']/g, char => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]));
const money = (cents) => new Intl.NumberFormat('en-US', {style:'currency', currency:'USD', minimumFractionDigits:cents % 100 ? 2 : 0, maximumFractionDigits:2}).format(cents / 100);
const parseDate = (value) => new Date(`${value}T12:00:00`);
const formatDate = (value, year = false) => value ? parseDate(value).toLocaleDateString('en-US', {month:'short', day:'numeric', ...(year ? {year:'numeric'} : {})}) : 'Not contacted';
const initials = (name) => name.trim().split(/\s+/).filter(Boolean).map(part => [...part][0]).slice(0,2).join('').toUpperCase();
const avatar = (c) => `<span class="avatar tone-${c.id % 6}" aria-hidden="true">${esc(initials(c.name))}</span>`;
const stageClass = (stage) => `stage-${stage.toLowerCase()}`;
const badge = (stage) => `<span class="stage-badge ${stageClass(stage)}"><span class="stage-dot"></span>${esc(stage)}</span>`;
const stages = ['Lead','Qualified','Proposal','Won'];
let state = null;
let view = 'contacts';
let query = '';
let stageFilter = '';
let sortBy = 'name';
let selectedId = null;
let editingId = null;
let detailVersion = 0;
let toastTimer;
let pendingWrites = 0;
const noteDrafts = new Map();

function toast(message, error = false) {
  clearTimeout(toastTimer);
  $('toast').innerHTML = `${icon(error ? 'alert' : 'check')}<span>${esc(message)}</span>`;
  $('toast').classList.toggle('error', error);
  $('toast').hidden = false;
  toastTimer = setTimeout(() => { $('toast').hidden = true; }, error ? 6500 : 3800);
}

function saveStatus(label, error = false) {
  $('saved-status').innerHTML = `<span class="status-dot"></span>${esc(label)}`;
  $('saved-status').classList.toggle('error', error);
}

async function api(path, options = {}) {
  const writing = options.method && options.method !== 'GET';
  if (writing) { pendingWrites++; saveStatus('Saving changes…'); }
  try {
    const response = await fetch(path, {...options, headers:{'Content-Type':'application/json', ...options.headers}});
    const data = await response.json();
    if (!response.ok) {
      const error = new Error(data.error || 'Something went wrong. Please try again.');
      error.status = response.status;
      throw error;
    }
    if (writing) saveStatus('All changes saved');
    return data;
  } catch (error) {
    if (writing) saveStatus('Change not saved', true);
    if (error instanceof TypeError) throw new Error('Cannot reach your workspace. Make sure the Python app is running, then try again.');
    throw error;
  } finally {
    if (writing) { pendingWrites--; if (pendingWrites) saveStatus('Saving changes…'); }
  }
}

async function refresh() {
  state = await api('/api/state');
  $('load-error').hidden = true;
  render();
}

function visibleContacts() {
  if (!state) return [];
  const normalized = query.trim().toLocaleLowerCase();
  return state.contacts.filter(c =>
    (view !== 'followups' || c.overdue) &&
    (!stageFilter || c.stage === stageFilter) &&
    (!normalized || `${c.name} ${c.company} ${c.email}`.toLocaleLowerCase().includes(normalized))
  ).sort((a,b) => {
    if (sortBy === 'value') return b.value_cents - a.value_cents || a.name.localeCompare(b.name);
    if (sortBy === 'recent') return (b.last_contact || '').localeCompare(a.last_contact || '') || a.name.localeCompare(b.name);
    if (sortBy === 'newest') return b.id - a.id;
    return a.name.localeCompare(b.name);
  });
}

function dateLabel(c, short = false) {
  let label = c.last_contact ? (c.days_since_contact === 0 ? 'Today' : c.days_since_contact === 1 ? 'Yesterday' : formatDate(c.last_contact, !short)) : 'Not contacted';
  return `<span class="last-contact${c.overdue ? ' overdue' : ''}" title="${esc(c.last_contact ? `${c.days_since_contact} days since last contact` : 'No contact date recorded')}">${c.overdue ? icon('clock') : ''}${esc(label)}</span>`;
}

function render() {
  if (!state) return;
  const stats = state.stats;
  $('metric-open').textContent = money(stats.open_value_cents);
  $('metric-open-caption').innerHTML = `<strong>${stats.open_count} active ${stats.open_count === 1 ? 'opportunity' : 'opportunities'}</strong> with room to grow`;
  $('metric-won').innerHTML = `${stats.won_this_month}<span class="value-suffix">${stats.won_this_month === 1 ? 'deal' : 'deals'}</span>`;
  $('metric-won-caption').innerHTML = `<strong>${money(stats.won_value_cents)}</strong> in new business. Nice work.`;
  $('metric-overdue').innerHTML = `${stats.overdue_count}<span class="value-suffix">${stats.overdue_count === 1 ? 'contact' : 'contacts'}</span>`;
  $('month-label').textContent = parseDate(state.today).toLocaleDateString('en-US', {month:'short',year:'numeric'}).toUpperCase();
  $('nav-total').textContent = stats.total_contacts;
  $('nav-overdue').textContent = stats.overdue_count;
  $('tab-count').textContent = stats.total_contacts;
  renderContent();
}

function renderContent() {
  const contacts = visibleContacts();
  const pipeline = view === 'pipeline';
  document.querySelectorAll('.nav-item').forEach(button => button.classList.toggle('active', button.dataset.view === view));
  document.querySelectorAll('.tab').forEach(button => {
    const active = pipeline ? button.dataset.view === 'pipeline' : button.dataset.view === 'contacts';
    button.classList.toggle('active', active);
    button.setAttribute('aria-selected', String(active));
    button.tabIndex = active ? 0 : -1;
  });
  $('breadcrumb').textContent = pipeline ? 'Pipeline' : view === 'followups' ? 'Follow-ups' : 'Contacts';
  document.title = `${$('breadcrumb').textContent} · Gather`;
  $('page-title').textContent = pipeline ? 'A little momentum. Big possibilities.' : view === 'followups' ? 'A little hello goes a long way.' : 'Good people. Great possibilities.';
  $('page-description').textContent = pipeline ? 'From first hello to a new beginning. Keep every opportunity moving.' : view === 'followups' ? 'Pick up where you left off. Your next project could be one conversation away.' : 'Keep your relationships close and your next big project closer.';
  $('followup-banner').hidden = view !== 'followups';
  $('contacts-view').hidden = pipeline;
  $('pipeline-view').hidden = !pipeline;
  $('empty-state').hidden = contacts.length > 0 || pipeline || !state;
  $('empty-state').querySelector('h3').textContent = view === 'followups' && !query && !stageFilter ? 'All caught up. Nicely done.' : 'No contacts found';
  $('empty-state').querySelector('p').textContent = view === 'followups' && !query && !stageFilter ? 'Every relationship has had a little attention recently.' : 'Try another name, company, or stage.';
  $('clear-filters').textContent = view === 'followups' && !query && !stageFilter ? 'View all contacts' : 'Clear filters';
  $('contacts-body').innerHTML = contacts.map(c => `<tr data-contact-id="${c.id}">
    <td><div class="contact-cell">${avatar(c)}<button class="contact-name" data-open="${c.id}">${esc(c.name)}</button></div></td>
    <td><div class="company-cell"><span class="company-mark" aria-hidden="true">${esc([...c.company][0])}</span>${esc(c.company)}</div></td>
    <td class="email-cell">${esc(c.email)}</td>
    <td>${badge(c.stage)}</td><td class="deal-value">${money(c.value_cents)}</td><td>${dateLabel(c)}</td>
    <td><button class="row-chevron" data-open="${c.id}" aria-label="Open ${esc(c.name)}">${icon('right')}</button></td>
  </tr>`).join('');
  if (pipeline) renderPipeline(contacts);
  $('results-count').textContent = state ? `Showing ${contacts.length} of ${state.contacts.length} ${state.contacts.length === 1 ? 'contact' : 'contacts'}${query || stageFilter ? ' · Filtered view' : ''}` : 'Loading your workspace…';
  $('footer-hint').textContent = pipeline ? 'One small step closer to your next great project.' : 'Every great project starts with a conversation.';
}

function renderPipeline(contacts) {
  $('pipeline-board').innerHTML = stages.map((stage, index) => {
    const deals = contacts.filter(c => c.stage === stage);
    return `<section class="pipeline-column" aria-label="${stage} deals">
      <div class="pipeline-heading"><div class="pipeline-heading-top"><h2><span class="stage-dot ${stageClass(stage)}"></span>${stage}</h2><span class="pipeline-count">${deals.length}</span></div><div class="pipeline-total">${money(deals.reduce((sum,c) => sum+c.value_cents,0))}<span>total value</span></div></div>
      ${deals.map(c => `<article class="pipeline-card"><button class="deal-open" data-open="${c.id}" aria-label="Open ${esc(c.name)} at ${esc(c.company)}"><div class="company-cell"><span class="company-mark" aria-hidden="true">${esc([...c.company][0])}</span>${esc(c.company)}</div><div class="deal-person">${avatar(c)}${esc(c.name)}</div><div class="deal-amount">${money(c.value_cents)}</div><div class="deal-meta">${dateLabel(c,true)}<span class="note-count" aria-label="${c.note_count} notes">${icon('note')}${c.note_count}</span></div></button>${index < 3 ? `<button class="deal-next" data-advance="${c.id}" data-stage="${stage}" aria-label="Move ${esc(c.name)} to ${stages[index+1]}">Move to ${stages[index+1]} ${icon('arrow')}</button>` : `<div class="deal-won">${icon('check')}Won ${formatDate(c.won_at)}</div>`}</article>`).join('') || '<div class="column-empty">Room for the next opportunity.</div>'}
    </section>`;
  }).join('');
}

function setView(next) {
  view = next;
  if (next === 'followups') {
    query = ''; stageFilter = ''; $('search').value = ''; $('stage-filter').value = '';
  }
  renderContent();
}

async function openContact(id) {
  selectedId = Number(id);
  const version = ++detailVersion;
  $('contact-detail').innerHTML = `<div class="drawer-top"><span>Contact details</span><button class="icon-button" data-close-detail aria-label="Close contact details">${icon('x')}</button></div><div class="drawer-loading">Gathering the details…</div>`;
  if (!$('contact-dialog').open) $('contact-dialog').showModal();
  try {
    const data = await api(`/api/contacts/${selectedId}`);
    if (version !== detailVersion || !$('contact-dialog').open) return;
    renderDetail(data);
    $('contact-detail').querySelector('[data-close-detail]').focus();
  } catch (error) {
    if (version === detailVersion) { $('contact-dialog').close(); toast(error.message,true); }
  }
}

async function refreshDetail() {
  const id = selectedId;
  const version = ++detailVersion;
  if (!id || !$('contact-dialog').open) return;
  const data = await api(`/api/contacts/${id}`);
  if (version === detailVersion && selectedId === id && $('contact-dialog').open) renderDetail(data);
}

function renderDetail({contact:c, notes}) {
  const stageIndex = stages.indexOf(c.stage);
  const draft = noteDrafts.get(c.id) || '';
  $('contact-detail').innerHTML = `<div class="drawer-top"><div>${icon('contacts')}Your connections <span>/</span> Contact details</div><button class="icon-button" data-close-detail aria-label="Close contact details">${icon('x')}</button></div>
    <div class="detail-hero">${avatar(c)}<h2 id="detail-title">${esc(c.name)}</h2><div class="detail-company">${esc(c.company)}</div>${badge(c.stage)}</div>
    <div class="detail-actions"><button class="button secondary" data-edit="${c.id}">${icon('edit')}Edit contact</button><button class="button secondary" data-contacted="${c.id}" ${c.days_since_contact === 0 ? 'disabled' : ''}>${icon('check')}${c.days_since_contact === 0 ? 'Contacted today' : 'Mark contacted today'}</button></div>
    <dl class="detail-info"><div><dt>${icon('mail')}Email</dt><dd><a href="mailto:${esc(c.email)}">${esc(c.email)}</a></dd></div><div><dt>${icon('building')}Company</dt><dd>${esc(c.company)}</dd></div><div><dt>${icon('dollar')}Deal value</dt><dd>${money(c.value_cents)}</dd></div><div><dt>${icon('calendar')}Last contact</dt><dd>${dateLabel(c)}</dd></div></dl>
    <section class="detail-pipeline" aria-label="Deal progress"><div class="detail-pipeline-top"><strong>One conversation at a time</strong><span>${stageIndex+1} of 4 stages</span></div><div class="stage-steps" aria-hidden="true">${stages.map((s,i) => `<span class="stage-step${i <= stageIndex ? ' done' : ''}"></span>`).join('')}</div>${stageIndex < 3 ? `<button class="button secondary" data-advance="${c.id}" data-stage="${c.stage}">Move to ${stages[stageIndex+1]} ${icon('arrow')}</button>` : `<div class="won-message">${icon('trophy')}A new chapter. Deal won ${formatDate(c.won_at,true)}.</div>`}</section>
    <section class="notes-section"><div class="section-title"><h3>Notes & conversations</h3><span>${notes.length}</span></div><form id="note-form"><div class="note-compose"><label class="sr-only" for="note-body">Add a note for ${esc(c.name)}</label><textarea id="note-body" maxlength="5000" rows="3" placeholder="The little details worth remembering…" required>${esc(draft)}</textarea><div class="note-compose-footer"><span>Notes don’t change the last contact date.</span><button class="button primary" type="submit" id="save-note" ${draft.trim() ? '' : 'disabled'}>Add note ${icon('plus')}</button></div></div><p id="note-error" class="form-error" role="alert" hidden></p></form><div class="notes-list">${notes.map(n => `<article class="note-entry"><header><strong>Studio North</strong><time datetime="${esc(n.created_at)}">${new Date(n.created_at).toLocaleDateString('en-US',{month:'short',day:'numeric',year:'numeric'})}</time></header><p>${esc(n.body)}</p></article>`).join('') || '<p class="no-notes">A blank page for a new relationship.<br>Add your first note above.</p>'}</div></section>`;
}

async function advanceDeal(id, expected, button) {
  if (button.disabled) return;
  button.disabled = true;
  try {
    await api(`/api/contacts/${id}/advance`,{method:'POST',body:JSON.stringify({expected_stage:expected})});
    await refresh();
    if (selectedId === Number(id)) await refreshDetail();
    const next = stages[stages.indexOf(expected)+1];
    toast(next === 'Won' ? 'A new beginning. Your deal is won!' : `A step forward. Deal moved to ${next}.`);
  } catch (error) {
    toast(error.message,true);
    if (error.status === 409) { await refresh().catch(() => {}); await refreshDetail().catch(() => {}); }
  } finally { button.disabled = false; }
}

function openForm(contact = null) {
  if (!state) { toast('Your workspace is still loading. Please try again in a moment.',true); return; }
  editingId = contact ? contact.id : null;
  $('contact-form').reset();
  $('form-error').hidden = true;
  $('form-title').textContent = contact ? 'Keep the details close.' : 'A new connection.';
  $('form-subtitle').textContent = contact ? 'A little update keeps everyone on the same page.' : 'Every good relationship starts with a hello.';
  $('save-contact').innerHTML = `${contact ? 'Save changes' : 'Add contact'} ${icon('arrow')}`;
  $('save-contact').disabled = false;
  $('initial-note-field').hidden = Boolean(contact);
  $('contact-date').max = state.today;
  if (contact) {
    $('contact-name').value = contact.name;
    $('contact-company').value = contact.company;
    $('contact-email').value = contact.email;
    $('contact-stage').value = contact.stage;
    $('contact-value').value = (contact.value_cents / 100).toFixed(2);
    $('contact-date').value = contact.last_contact || '';
  }
  $('form-dialog').showModal();
  $('contact-name').focus();
}

document.querySelectorAll('[data-view]').forEach(button => button.addEventListener('click', () => setView(button.dataset.view)));
document.querySelector('.tabs').addEventListener('keydown', event => {
  if (!['ArrowLeft','ArrowRight','Home','End'].includes(event.key)) return;
  event.preventDefault();
  setView(event.key === 'Home' ? 'contacts' : event.key === 'End' ? 'pipeline' : view === 'pipeline' ? 'contacts' : 'pipeline');
  $(view === 'pipeline' ? 'pipeline-tab' : 'contacts-tab').focus();
});
$('review-followups').addEventListener('click', () => setView('followups'));
$('metric-followups').addEventListener('click', () => setView('followups'));
$('clear-followups').addEventListener('click', () => setView('contacts'));
$('add-contact').addEventListener('click', () => openForm());
$('search').addEventListener('input', event => { query = event.target.value; renderContent(); });
$('stage-filter').addEventListener('change', event => { stageFilter = event.target.value; renderContent(); });
$('sort').addEventListener('change', event => { sortBy = event.target.value; renderContent(); });
$('clear-filters').addEventListener('click', () => { query=''; stageFilter=''; $('search').value=''; $('stage-filter').value=''; if (view === 'followups') view='contacts'; renderContent(); $('search').focus(); });
$('contacts-body').addEventListener('click', event => { const row=event.target.closest('[data-contact-id]'); if(row) openContact(row.dataset.contactId); });
$('pipeline-board').addEventListener('click', event => {
  const open = event.target.closest('[data-open]');
  const advance = event.target.closest('[data-advance]');
  if (open) openContact(open.dataset.open);
  if (advance) advanceDeal(advance.dataset.advance, advance.dataset.stage, advance);
});
$('contact-detail').addEventListener('click', async event => {
  const close = event.target.closest('[data-close-detail]');
  const edit = event.target.closest('[data-edit]');
  const advance = event.target.closest('[data-advance]');
  const contacted = event.target.closest('[data-contacted]');
  if (close) $('contact-dialog').close();
  if (edit) openForm(state.contacts.find(c => c.id === Number(edit.dataset.edit)));
  if (advance) advanceDeal(advance.dataset.advance,advance.dataset.stage,advance);
  if (contacted) {
    contacted.disabled = true;
    try {
      await api(`/api/contacts/${contacted.dataset.contacted}/contacted`,{method:'POST',body:'{}'});
      await refresh(); await refreshDetail(); toast('A little hello, recorded. Last contact updated.');
    } catch (error) { contacted.disabled=false; toast(error.message,true); }
  }
});
$('contact-detail').addEventListener('input', event => {
  if (event.target.id === 'note-body') { noteDrafts.set(selectedId,event.target.value); $('save-note').disabled=!event.target.value.trim(); }
});
$('contact-detail').addEventListener('submit', async event => {
  if (event.target.id !== 'note-form') return;
  event.preventDefault();
  const body = $('note-body').value.trim();
  if (!body || $('save-note').disabled) return;
  const id = selectedId;
  $('save-note').disabled = true;
  $('note-body').readOnly = true;
  $('note-error').hidden = true;
  try {
    await api(`/api/contacts/${id}/notes`, {method:'POST',body:JSON.stringify({body})});
    noteDrafts.delete(id);
    await refresh();
    if (selectedId === id) { await refreshDetail(); $('note-body')?.focus(); }
    toast('A detail worth keeping. Note saved.');
  } catch (error) {
    if (selectedId === id && $('note-error')) { $('note-error').textContent=error.message; $('note-error').hidden=false; }
    else toast(error.message,true);
  } finally { if ($('save-note')) $('save-note').disabled=!$('note-body').value.trim(); if($('note-body')) $('note-body').readOnly=false; }
});

$('contact-form').addEventListener('submit', async event => {
  event.preventDefault();
  if ($('save-contact').disabled || !$('contact-form').reportValidity()) return;
  const data = Object.fromEntries(new FormData(event.target));
  const editId = editingId;
  $('save-contact').disabled = true;
  $('save-contact').textContent = 'Saving…';
  $('form-error').hidden = true;
  try {
    const result = await api(editId ? `/api/contacts/${editId}` : '/api/contacts', {method:editId ? 'PATCH' : 'POST', body:JSON.stringify(data)});
    if (!editId) { query=''; stageFilter=''; $('search').value=''; $('stage-filter').value=''; if(view==='followups') view='contacts'; }
    await refresh();
    $('form-dialog').close();
    if (editId && selectedId === editId) await refreshDetail();
    else if (!editId) await openContact(result.id);
    toast(editId ? 'All the details, up to date.' : `${data.name.trim().split(/\s+/)[0]} is now part of your connections.`);
  } catch (error) { $('form-error').textContent=error.message; $('form-error').hidden=false; }
  finally { $('save-contact').disabled=false; $('save-contact').innerHTML=`${editId ? 'Save changes' : 'Add contact'} ${icon('arrow')}`; }
});

function closeForm() { if (!$('save-contact').disabled) $('form-dialog').close(); }
$('cancel-form').addEventListener('click',closeForm);
$('close-form').addEventListener('click',closeForm);
$('form-dialog').addEventListener('cancel', event => { if($('save-contact').disabled) event.preventDefault(); });
$('contact-dialog').addEventListener('close', () => { selectedId=null; detailVersion++; });
for (const dialog of [$('contact-dialog'), $('form-dialog')]) {
  dialog.addEventListener('click', event => {
    const rect=dialog.getBoundingClientRect();
    if(event.target===dialog && (event.clientX<rect.left || event.clientX>rect.right || event.clientY<rect.top || event.clientY>rect.bottom)) {
      if(dialog.id==='form-dialog') closeForm(); else dialog.close();
    }
  });
}
document.addEventListener('keydown', event => {
  if(event.key==='/' && !['INPUT','TEXTAREA','SELECT'].includes(document.activeElement.tagName) && !document.querySelector('dialog[open]')) { event.preventDefault(); $('search').focus(); }
});
async function initialLoad() {
  try { await refresh(); }
  catch (error) { $('load-error-text').textContent=error.message; $('load-error').hidden=false; $('results-count').textContent='Workspace unavailable'; saveStatus('Connection interrupted',true); }
}
$('retry').addEventListener('click',async()=>{ await initialLoad(); if(state) saveStatus('All changes saved'); });
// Refresh date-sensitive metrics when the user returns, including after midnight.
window.addEventListener('focus', () => { if(state && !pendingWrites && !$('form-dialog').open) refresh().catch(()=>{}); });
initialLoad();
