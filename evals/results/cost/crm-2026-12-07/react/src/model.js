export const STORAGE_KEY = 'folio-crm-v1';
export const STAGES = ['Lead', 'Qualified', 'Proposal', 'Won'];
export const money = value => new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }).format(value);
export const initials = name => name.trim().split(/\s+/).map(part => part[0]).slice(0, 2).join('').toUpperCase();
export const localDate = (date = new Date()) => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
export function daysSince(value, today = new Date()) {
  if (!value) return Infinity;
  const [year, month, day] = value.split('-').map(Number);
  return Math.floor((Date.UTC(today.getFullYear(), today.getMonth(), today.getDate()) - Date.UTC(year, month - 1, day)) / 86400000);
}
export const needsAttention = contact => daysSince(contact.lastContact) > 30;
export const wonThisMonth = (contact, today = new Date()) => contact.stage === 'Won' && Boolean(contact.wonAt?.startsWith(localDate(today).slice(0, 7)));
export function contactAge(value) { const days = daysSince(value); return !Number.isFinite(days) ? 'Never contacted' : days === 0 ? 'Today' : days === 1 ? 'Yesterday' : `${days} days ago`; }
export function displayDate(value, options = {}) {
  if (!value) return 'Not yet contacted';
  return new Date(value.length === 10 ? `${value}T12:00:00` : value).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric', ...options });
}
export function getStats(contacts) {
  const open = contacts.filter(c => c.stage !== 'Won'), won = contacts.filter(c => wonThisMonth(c));
  return { openValue: open.reduce((sum, c) => sum + c.value, 0), openCount: open.length, wonCount: won.length, wonValue: won.reduce((sum, c) => sum + c.value, 0), staleCount: contacts.filter(needsAttention).length };
}
export function changeStage(contact, stage) { return { ...contact, stage, wonAt: stage === 'Won' ? (contact.stage === 'Won' && contact.wonAt ? contact.wonAt : localDate()) : null }; }
export function seedData() {
  const ago = days => { const date = new Date(); date.setDate(date.getDate() - days); return localDate(date); };
  const people = [
    ['Sophie Chen', 'Bloom Studio', 'sophie@bloomstudio.co', 'Proposal', 18000, 2, 'rose', 'Brand identity & website', 'Loved the initial creative direction. Sending the full brand and website proposal this week.'],
    ['Marcus Johnson', 'Northstar Labs', 'marcus@northstarlabs.io', 'Qualified', 24000, 5, 'blue', 'Product launch campaign', 'Discovery call went well. They are planning a new product launch and need a creative partner.'],
    ['Olivia Parker', 'Forma Health', 'olivia@formahealth.co', 'Lead', 8500, 35, 'lilac', 'Website refresh', 'Met at the design meetup. Interested in a more approachable website for their growing team.'],
    ['Noah Williams', 'Lumina', 'noah@lumina.design', 'Proposal', 24000, 1, 'sand', 'Digital experience', 'Proposal shared with the team. Noah will review the scope with their co-founder on Friday.'],
    ['Emma Thompson', 'Gather & Co.', 'emma@gatherandco.com', 'Qualified', 16000, 8, 'sage', 'Brand strategy', 'Looking for a brand strategy partner for their next stage of growth. Budget is confirmed.'],
    ['Liam Patel', 'Fieldwork', 'liam@fieldwork.studio', 'Qualified', 14500, 12, 'peach', 'E-commerce design', 'They want a thoughtful shopping experience. Follow up with relevant e-commerce case studies.'],
    ['Ava Robinson', 'Sunday Supply', 'ava@sundaysupply.co', 'Lead', 12500, 42, 'pink', 'Seasonal campaign', 'Reached out about a spring campaign. Waiting for their internal planning meeting.'],
    ['Lucas Martin', 'Goodkind', 'lucas@goodkind.co', 'Lead', 7500, 4, 'teal', 'Packaging design', 'Exploring new packaging for their sustainable home goods range. Introductory call booked.'],
    ['Isabella Rossi', 'Aperture', 'isabella@aperture.studio', 'Won', 12000, 16, 'mauve', 'Visual identity', 'Contract signed! Kickoff is scheduled and the first milestone is a brand workshop.'],
    ['Ethan Brooks', 'Wayfarer', 'ethan@wayfarer.travel', 'Won', 7500, 55, 'slate', 'Content strategy', 'Project approved. The team is excited to build a more consistent editorial voice.'],
  ];
  const contacts = people.map((p, index) => ({ id: `contact-${index + 1}`, name: p[0], company: p[1], email: p[2], stage: p[3], value: p[4], lastContact: ago(p[5]), color: p[6], project: p[7], wonAt: p[3] === 'Won' ? localDate(new Date(new Date().getFullYear(), new Date().getMonth(), Math.max(1, new Date().getDate() - index + 6))) : null, createdAt: `${ago(65)}T09:00:00`, notes: [{ id: `note-${index}`, text: p[8], createdAt: `${ago(p[5])}T10:30:00`, author: 'Alex Morgan' }] }));
  return { contacts, workspace: 'Studio North', owner: 'Alex Morgan', events: contacts.slice(0, 4).map((contact, index) => ({ id: `event-${index}`, contactId: contact.id, name: contact.name, company: contact.company, text: 'Added a relationship note', type: 'note', createdAt: contact.notes[0].createdAt })).sort((a, b) => b.createdAt.localeCompare(a.createdAt)) };
}
export function loadData() {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    if (!stored) return seedData();
    const data = JSON.parse(stored);
    if (!Array.isArray(data.contacts) || !data.contacts.every(c => typeof c.id === 'string' && typeof c.name === 'string' && typeof c.company === 'string' && typeof c.email === 'string' && STAGES.includes(c.stage) && Number.isFinite(c.value) && Array.isArray(c.notes))) throw new Error('Invalid data');
    return { ...data, events: data.events || [], workspace: data.workspace || 'Studio North', owner: data.owner || 'Alex Morgan' };
  } catch {
    return { ...seedData(), storageWarning: 'Your saved workspace could not be read. Changes will not overwrite it. Please check your browser storage settings.' };
  }
}
