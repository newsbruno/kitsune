import test from 'node:test';
import assert from 'node:assert/strict';
import { createSeed, addRecord, projectStats, invoiceTotal, entryCost, TEAM, localDate, weekRange, daysUntil, loadData, STORAGE_KEY } from './data.js';

test('seed has the requested data and every relationship resolves', () => {
  const d = createSeed();
  assert.equal(d.clients.length,5); assert.equal(d.projects.length,8); assert.equal(d.tasks.length,22); assert.equal(d.invoices.length,3); assert.equal(TEAM.length,4);
  for (const p of d.projects) assert.ok(d.clients.some(c => c.id === p.clientId));
  for (const t of d.tasks) { assert.ok(d.projects.some(p => p.id === t.projectId)); assert.ok(TEAM.some(p => p.id === t.ownerId)); }
  for (const e of d.timeEntries) {
    const project = d.projects.find(p => p.id === e.projectId); assert.ok(project);
    assert.ok(TEAM.some(p => p.id === e.personId));
    if (e.invoiceId) assert.equal(d.invoices.find(i => i.id === e.invoiceId).clientId, project.clientId);
  }
  assert.equal(d.invoices.reduce((sum, i) => sum + invoiceTotal(i,d), 0),9500);
  assert.equal(d.invoices.filter(i => i.status !== 'Paid').reduce((sum,i) => sum + invoiceTotal(i,d),0),5560);
  const coffee = d.projects.find(p => p.id === 'p4');
  assert.equal(projectStats(coffee,d).cost,3265); assert.ok(projectStats(coffee,d).cost > coffee.budget);
});

test('new client → project → task → time → invoice keeps totals and billing connected', () => {
  let d = createSeed();
  d = addRecord(d,'client',{ name:'Test Studio', email:'test@example.com', status:'Active' }); const clientId = d.clients.at(-1).id;
  d = addRecord(d,'project',{ name:'Small launch', clientId, budget:'20', deadline:localDate(), status:'Active', description:'' }); const project = d.projects.at(-1);
  d = addRecord(d,'task',{ title:'Build the launch page', projectId:project.id, ownerId:'liam', dueDate:localDate() });
  assert.equal(d.tasks.at(-1).done,false); assert.equal(projectStats(project,d).tasks,1);
  d = addRecord(d,'time',{ projectId:project.id, personId:'liam', hours:'.25', date:localDate(), note:'First build' });
  assert.equal(projectStats(project,d).hours,.25); assert.equal(projectStats(project,d).cost,23.75); assert.ok(projectStats(project,d).cost > project.budget);
  const originalIds = d.timeEntries.filter(e => e.invoiceId).map(e => [e.id,e.invoiceId]);
  d = addRecord(d,'invoice',{ clientId }); const invoice = d.invoices.at(-1);
  assert.equal(invoice.status,'Draft'); assert.equal(invoice.number,'INV-004'); assert.equal(invoiceTotal(invoice,d),23.75);
  assert.equal(d.timeEntries.at(-1).invoiceId,invoice.id);
  assert.deepEqual(d.timeEntries.filter(e => originalIds.some(([id]) => id === e.id)).map(e => [e.id,e.invoiceId]),originalIds);
  assert.equal(addRecord(d,'invoice',{clientId}),d,'same hours cannot be billed twice');
  d = addRecord(d,'time',{ projectId:project.id, personId:'maya', hours:'2', date:localDate(), note:'Design update' });
  assert.equal(d.timeEntries.at(-1).invoiceId,null); assert.equal(invoiceTotal(invoice,d),23.75,'existing invoice stays fixed');
  d = addRecord(d,'invoice',{clientId}); assert.equal(invoiceTotal(d.invoices.at(-1),d),220); assert.equal(projectStats(project,d).cost,243.75);
});

test('one client invoice gathers all its projects, excludes billed hours and other clients', () => {
  const before = createSeed(); const projectIds = before.projects.filter(p => p.clientId === 'c3').map(p => p.id);
  const expected = before.timeEntries.filter(e => projectIds.includes(e.projectId) && !e.invoiceId);
  const after = addRecord(before,'invoice',{ clientId:'c3' }); const invoice = after.invoices.at(-1);
  assert.equal(invoiceTotal(invoice,after),expected.reduce((sum,e) => sum+entryCost(e),0));
  assert.equal(after.timeEntries.filter(e => e.invoiceId === invoice.id).length,expected.length);
  for(const entry of before.timeEntries.filter(e => !projectIds.includes(e.projectId))) assert.deepEqual(after.timeEntries.find(e => e.id === entry.id),entry);
  assert.equal(before.invoices.length,3,'input state was not mutated');
});

test('dates are local, and the week is Monday through Sunday', () => {
  const {start,end}=weekRange(); assert.ok(start<=localDate() && end>=localDate());
  assert.equal(new Date(start+'T12:00:00').getDay(),1); assert.equal(new Date(end+'T12:00:00').getDay(),0);
  assert.equal(daysUntil(localDate()),0);
});

test('saved records reload, and corrupt or unavailable storage falls back safely', () => {
  const d=createSeed(); d.workspaceName='Saved studio'; d.tasks[0].done=true;
  globalThis.localStorage={getItem:key => { assert.equal(key,STORAGE_KEY); return JSON.stringify(d); }};
  assert.deepEqual(loadData(),d);
  globalThis.localStorage={getItem:()=>'broken json'}; assert.equal(loadData().clients.length,5);
  globalThis.localStorage={getItem:()=>{throw new Error('Blocked');}}; assert.equal(loadData().projects.length,8);
  delete globalThis.localStorage;
});
