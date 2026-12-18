// No packages: exercise filtering, rendering, and escaping with Node's built-ins.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

class Element {
  constructor() {
    this.innerHTML = '';
    this.textContent = '';
    this.value = '';
    this.hidden = false;
    this.disabled = false;
    this.open = false;
    this.children = new Map();
    this.listeners = new Map();
    this.classes = new Set();
    this.classList = {toggle: (key, on) => on ? this.classes.add(key) : this.classes.delete(key)};
  }
  addEventListener(name, listener) { this.listeners.set(name, listener); }
  querySelector(key) { if (!this.children.has(key)) this.children.set(key, new Element()); return this.children.get(key); }
  setAttribute() {}
  focus() {}
  showModal() { this.open = true; }
  close() { this.open = false; }
}

const elements = new Map();
const get = id => { if (!elements.has(id)) elements.set(id, new Element()); return elements.get(id); };
const context = vm.createContext({
  document: {
    getElementById: get,
    querySelectorAll: () => [],
    querySelector: get,
    addEventListener() {},
  },
  window: {addEventListener() {}},
  fetch: () => new Promise(() => {}),
  setTimeout: () => 0,
  clearTimeout() {},
  console,
  Intl,
});

const source = fs.readFileSync(path.join(__dirname, '../static/app.js'), 'utf8');
vm.runInContext(source, context);

const contacts = [
  {id:1,name:'Olivia Bennett',company:'Forma Studio',email:'olivia@forma.co',stage:'Lead',value_cents:480000,last_contact:'2026-12-05',days_since_contact:2,overdue:false,note_count:1},
  {id:2,name:'Marcus Chen',company:'Layer Labs',email:'marcus@layer.io',stage:'Proposal',value_cents:1850000,last_contact:'2026-10-31',days_since_contact:37,overdue:true,note_count:2},
  {id:3,name:'Zoë <script>alert(1)</script>',company:'Cedar & Pine',email:'zoe@cedar.co',stage:'Won',value_cents:1234567,last_contact:null,days_since_contact:null,overdue:true,note_count:0,won_at:'2026-12-01'},
];
context.fixture = {
  contacts, today:'2026-12-07',
  stats:{open_value_cents:2330000,open_count:2,won_this_month:1,won_value_cents:1234567,overdue_count:2,total_contacts:3},
};
const run = code => vm.runInContext(code, context);
const ids = () => Array.from(run('visibleContacts().map(c=>c.id)'));

run('state=fixture; render()');
assert.equal(get('metric-open').textContent, '$23,300');
assert.equal(get('nav-total').textContent, 3);
assert.match(get('contacts-body').innerHTML, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
assert.doesNotMatch(get('contacts-body').innerHTML, /<script>/);
assert.match(get('contacts-body').innerHTML, /Cedar &amp; Pine/);

run("query='oLiViA'; renderContent()");
assert.deepEqual(ids(), [1]);
assert.equal(get('results-count').textContent, 'Showing 1 of 3 contacts · Filtered view');
assert.equal(get('metric-open').textContent, '$23,300', 'Headline stays global while filtering');
run("query='layer labs'; renderContent()");
assert.deepEqual(ids(), [2]);
run("query='@cedar.co'; renderContent()");
assert.deepEqual(ids(), [3]);
run("query='not present'; renderContent()");
assert.deepEqual(ids(), []);
assert.equal(get('empty-state').hidden, false);
run("query=''; stageFilter='Proposal'; renderContent()");
assert.deepEqual(ids(), [2]);
run("stageFilter=''; sortBy='value'; renderContent()");
assert.deepEqual(ids(), [2, 3, 1]);
run("setView('followups')");
assert.deepEqual(ids(), [2, 3]);
assert.equal(get('followup-banner').hidden, false);
run("sortBy='name'; setView('pipeline')");
assert.equal(get('pipeline-view').hidden, false);
assert.equal(get('contacts-view').hidden, true);
assert.equal((get('pipeline-board').innerHTML.match(/class="pipeline-column"/g) || []).length, 4);
assert.match(get('pipeline-board').innerHTML, /\$18,500/);
assert.match(get('pipeline-board').innerHTML, /Move to Qualified/);
assert.match(get('pipeline-board').innerHTML, /Move to Won/);
assert.match(get('pipeline-board').innerHTML, /Won Dec 1/);
assert.doesNotMatch(get('pipeline-board').innerHTML, /<script>/);

context.detail = {contact:contacts[2],notes:[{body:'<img src=x onerror=alert(1)>\nA note & more',created_at:'2026-12-07T14:00:00Z'}]};
run('renderDetail(detail)');
assert.match(get('contact-detail').innerHTML, /&lt;img src=x onerror=alert\(1\)&gt;/);
assert.doesNotMatch(get('contact-detail').innerHTML, /<img src=x/);
assert.match(get('contact-detail').innerHTML, /A note &amp; more/);
assert.match(get('contact-detail').innerHTML, /\$12,345.67/);

console.log('Frontend checks passed: live search, stage and follow-up filters, sorting, global metrics, four-stage board, and safe contact/note rendering.');
