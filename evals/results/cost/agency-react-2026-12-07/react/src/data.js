export const STORAGE_KEY = 'studioflow-workspace-v1';
export const TEAM = [
  { id: 'alex', name: 'Alex Morgan', role: 'Creative director', rate: 125, initials: 'AM', color: '#dce7dc' },
  { id: 'maya', name: 'Maya Chen', role: 'Brand designer', rate: 110, initials: 'MC', color: '#eadff0' },
  { id: 'liam', name: 'Liam Foster', role: 'Developer', rate: 95, initials: 'LF', color: '#e0e8f5' },
  { id: 'sophie', name: 'Sophie Bennett', role: 'Project manager', rate: 105, initials: 'SB', color: '#f5e5cf' },
];
export const localDate = (date = new Date()) => `${date.getFullYear()}-${String(date.getMonth()+1).padStart(2,'0')}-${String(date.getDate()).padStart(2,'0')}`;
export function dateOffset(days) { const date = new Date(); date.setDate(date.getDate() + days); return localDate(date); }
export function uid(prefix) { return `${prefix}-${globalThis.crypto?.randomUUID?.() || Date.now() + '-' + Math.random().toString(36).slice(2)}`; }
export const money = (amount, compact = false) => new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: compact ? 0 : 2, minimumFractionDigits: compact ? 0 : 2 }).format(amount || 0);
export const hours = value => Number(value.toFixed(2)).toLocaleString('en-US');
export const prettyDate = (value, options = {}) => new Date(value + 'T12:00:00').toLocaleDateString('en-US', { month: 'short', day: 'numeric', ...options });
export function daysUntil(value) { return Math.round((new Date(value + 'T12:00:00') - new Date(localDate() + 'T12:00:00')) / 86400000); }
export const entryCost = entry => Math.round(entry.hours * entry.rate * 100) / 100;
export const invoiceTotal = (invoice, data) => data.timeEntries.filter(entry => entry.invoiceId === invoice.id).reduce((sum, entry) => sum + entryCost(entry), 0);
export function projectStats(project, data) {
  const entries = data.timeEntries.filter(entry => entry.projectId === project.id);
  const tasks = data.tasks.filter(task => task.projectId === project.id);
  return { hours: entries.reduce((sum, entry) => sum + entry.hours, 0), cost: entries.reduce((sum, entry) => sum + entryCost(entry), 0), tasks: tasks.length, done: tasks.filter(task => task.done).length };
}
export function weekRange() {
  const start = new Date(); const day = start.getDay(); start.setDate(start.getDate() - (day === 0 ? 6 : day - 1));
  const end = new Date(start); end.setDate(end.getDate() + 6);
  return { start: localDate(start), end: localDate(end) };
}
export function createSeed() {
  const clients = [
    { id: 'c1', name: 'Olive & Earth', email: 'hello@oliveandearth.co', status: 'Active', initials: 'oe', color: '#e8ecda', industry: 'Lifestyle & wellness' },
    { id: 'c2', name: 'Layers', email: 'james@layers.design', status: 'Active', initials: 'la', color: '#e7e1f1', industry: 'Architecture & interiors' },
    { id: 'c3', name: 'Northstar', email: 'sarah@northstar.io', status: 'Active', initials: 'n', color: '#dfe8f5', industry: 'Technology' },
    { id: 'c4', name: 'Sunday Coffee', email: 'jules@sundaycoffee.co', status: 'Paused', initials: 'sc', color: '#f3e5d6', industry: 'Food & beverage' },
    { id: 'c5', name: 'Forma Health', email: 'emily@formahealth.com', status: 'Past', initials: 'fh', color: '#e3ebe6', industry: 'Health & wellbeing' },
  ];
  const projects = [
    { id: 'p1', clientId: 'c1', name: 'A fresh identity', description: 'A thoughtful brand identity for a more grounded way of living.', budget: 8500, deadline: dateOffset(3), status: 'Active', color: '#dce6d2' },
    { id: 'p2', clientId: 'c2', name: 'Spaces, reimagined', description: 'An editorial website that brings beautiful spaces to life.', budget: 12000, deadline: dateOffset(8), status: 'Active', color: '#e7ddf0' },
    { id: 'p3', clientId: 'c3', name: 'The next chapter', description: 'Product strategy and a new digital home for Northstar.', budget: 15000, deadline: dateOffset(17), status: 'Active', color: '#dce7f2' },
    { id: 'p4', clientId: 'c4', name: 'A better morning', description: 'Packaging and a seasonal campaign, brewed with care.', budget: 3000, deadline: dateOffset(-2), status: 'Active', color: '#f3e2cf' },
    { id: 'p5', clientId: 'c1', name: 'The everyday collection', description: 'Art direction and launch assets for the new essentials collection.', budget: 6200, deadline: dateOffset(24), status: 'Planned', color: '#e4e9d7' },
    { id: 'p6', clientId: 'c3', name: 'Launch into tomorrow', description: 'A cohesive campaign across social, email, and paid media.', budget: 4800, deadline: dateOffset(12), status: 'Active', color: '#e2eaf5' },
    { id: 'p7', clientId: 'c5', name: 'Wellness, made simple', description: 'A clear, welcoming visual language for better health.', budget: 10000, deadline: dateOffset(-12), status: 'Done', color: '#dce8e1' },
    { id: 'p8', clientId: 'c2', name: 'Built to inspire', description: 'A brand strategy and identity system for an ambitious studio.', budget: 5600, deadline: dateOffset(-8), status: 'Done', color: '#e7dff0' },
  ];
  const taskSeeds = [
    ['p1','Refine the final logo concepts','maya',0,false],['p1','Send brand guidelines for review','alex',2,false],['p1','Gather client feedback','sophie',-1,false],['p1','Explore the visual direction','maya',0,true],
    ['p2','Build the project detail page','liam',1,false],['p2','Review homepage designs','alex',3,false],['p2','Finalize the type system','maya',1,true],['p2','Prepare website handoff','sophie',6,false],
    ['p3','Map the onboarding journey','alex',4,false],['p3','Design dashboard components','maya',7,false],['p3','Set up the component library','liam',2,false],['p3','Discovery workshop','sophie',-7,true],
    ['p4','Export print-ready packaging','maya',-2,false],['p4','Approve the campaign copy','sophie',-1,false],['p4','Explore packaging concepts','alex',-6,true],
    ['p5','Schedule the project kickoff','sophie',8,false],['p5','Create the art direction moodboard','maya',10,false],
    ['p6','Design launch email templates','maya',5,false],['p6','Develop the campaign landing page','liam',9,false],
    ['p7','Deliver final brand assets','maya',-12,true],['p7','Run website quality checks','liam',-13,true],['p8','Present the brand strategy','alex',-10,true],
  ];
  const tasks = taskSeeds.map((row, i) => ({ id: `t${i+1}`, projectId: row[0], title: row[1], ownerId: row[2], dueDate: dateOffset(row[3]), done: row[4] }));
  const invoices = [
    { id: 'inv1', number: 'INV-001', clientId: 'c5', date: localDate(new Date(new Date().getFullYear(), new Date().getMonth(), 1)), status: 'Paid' },
    { id: 'inv2', number: 'INV-002', clientId: 'c2', date: localDate(), status: 'Sent' },
    { id: 'inv3', number: 'INV-003', clientId: 'c1', date: localDate(), status: 'Draft' },
  ];
  const logs = [
    ['p7','alex',8,-16,'Brand strategy and creative direction','inv1'],['p7','maya',8,-15,'Visual identity design','inv1'],['p7','maya',8,-14,'Brand guidelines and final assets','inv1'],['p7','liam',8,-13,'Website development and QA','inv1'],['p7','sophie',4,-12,'Final delivery and client handoff','inv1'],
    ['p8','alex',7,-11,'Strategy workshop and brand positioning','inv2'],['p8','maya',8,-10,'Identity explorations','inv2'],['p8','maya',8,-9,'Brand system and guidelines','inv2'],['p8','sophie',5,-8,'Project management and handoff','inv2'],
    ['p1','alex',6,-6,'Discovery and creative direction','inv3'],['p1','maya',8,-5,'Visual direction and identity concepts','inv3'],['p1','maya',7,-4,'Logo explorations','inv3'],
    ['p1','maya',4,-1,'Logo refinement and color studies',null],['p1','sophie',2,0,'Weekly client check-in',null],
    ['p2','liam',8,-4,'Website foundation and navigation',null],['p2','liam',7,-3,'Responsive homepage development',null],['p2','maya',6,-2,'Editorial layouts and typography',null],['p2','alex',3,-1,'Design review and direction',null],
    ['p3','alex',7,-5,'Product strategy workshop',null],['p3','maya',8,-3,'Product design explorations',null],['p3','liam',6,-1,'Component library foundations',null],
    ['p4','maya',8,-6,'Packaging design explorations',null],['p4','maya',8,-5,'Packaging revisions',null],['p4','alex',7,-4,'Art direction and photography planning',null],['p4','sophie',6,-2,'Campaign coordination',null],
    ['p6','maya',5,0,'Campaign visual concepts',null],['p6','sophie',2,0,'Launch planning session',null],
  ];
  const timeEntries = logs.map((row,i) => ({ id: `e${i+1}`, projectId: row[0], personId: row[1], hours: row[2], date: dateOffset(row[3]), note: row[4], invoiceId: row[5], rate: TEAM.find(person => person.id === row[1]).rate }));
  return { version: 1, workspaceName: 'Forma Studio', clients, projects, tasks, timeEntries, invoices };
}
export function loadData() {
  try { const stored = JSON.parse(localStorage.getItem(STORAGE_KEY)); if (stored?.version === 1 && ['clients','projects','tasks','timeEntries','invoices'].every(key => Array.isArray(stored[key]))) return stored; } catch { /* Start fresh when storage is unavailable or malformed. */ }
  return createSeed();
}

// Keep linked record creation atomic, especially the invoice and its billed hours.
export function addRecord(data, kind, values) {
  if (kind === 'client') return { ...data, clients: [...data.clients, { id: uid('c'), name: values.name, email: values.email, status: values.status, initials: values.name.split(' ').map(word => word[0]).slice(0,2).join('').toLowerCase(), color: '#e3ebe1', industry: 'Your next great partnership' }] };
  if (kind === 'project') return { ...data, projects: [...data.projects, { id: uid('p'), clientId: values.clientId, name: values.name, description: values.description, budget: Number(values.budget), deadline: values.deadline, status: values.status, color: '#e2e9dd' }] };
  if (kind === 'task') return { ...data, tasks: [...data.tasks, { id: uid('t'), projectId: values.projectId, title: values.title, ownerId: values.ownerId, dueDate: values.dueDate, done: false }] };
  if (kind === 'time') return { ...data, timeEntries: [...data.timeEntries, { id: uid('e'), projectId: values.projectId, personId: values.personId, hours: Number(values.hours), date: values.date, note: values.note, rate: TEAM.find(person => person.id === values.personId).rate, invoiceId: null }] };
  if (kind === 'invoice') {
    const projectIds = data.projects.filter(project => project.clientId === values.clientId).map(project => project.id);
    if (!data.timeEntries.some(entry => projectIds.includes(entry.projectId) && !entry.invoiceId)) return data;
    const id = uid('inv');
    const number = `INV-${String(Math.max(0, ...data.invoices.map(invoice => Number(invoice.number.split('-')[1]) || 0)) + 1).padStart(3, '0')}`;
    return { ...data, invoices: [...data.invoices, { id, number, clientId: values.clientId, date: localDate(), status: 'Draft' }], timeEntries: data.timeEntries.map(entry => projectIds.includes(entry.projectId) && !entry.invoiceId ? { ...entry, invoiceId: id } : entry) };
  }
  return data;
}
