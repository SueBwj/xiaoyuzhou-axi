import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { EventEmitter } from 'node:events';
import { PassThrough } from 'node:stream';
import vm from 'node:vm';

const source = (await readFile(new URL('../rust/xyz-axi/src/hook_plugin.js', import.meta.url), 'utf8'))
  .replace('__XYZ_AXI_EXECUTABLE__', JSON.stringify('fixture-xyz-axi'));
const calls = [];
const fakeSpawn = (command, args, options) => {
  calls.push({ command, args, options });
  const child = new EventEmitter();
  child.stdin = new PassThrough();
  calls.at(-1).stdin = child.stdin;
  child.stdout = new PassThrough();
  child.kill = () => {};
  process.nextTick(() => { child.stdout.end('synthetic home context\n'); child.emit('close', 0); });
  return child;
};
const context = vm.createContext({ setTimeout, clearTimeout, Map, Promise });
async function load(scope) {
  const module = new vm.SourceTextModule(source.replace('__XYZ_AXI_SCOPE__', JSON.stringify(scope)), { context });
  await module.link(() => new vm.SyntheticModule(['spawn'], function () { this.setExport('spawn', fakeSpawn); }, { context }));
  await module.evaluate();
  return module.namespace.default;
}
const plugin = await load(null);
let hook;
await plugin.setup({ location: { directory: '/scratch-project' }, session: { hook: async (name, fn) => { assert.equal(name, 'context'); hook = fn; } } });
const event = { sessionID: 'session-one', system: [] };
await hook(event);
await hook({ sessionID: 'session-one', system: [] });
assert.equal(event.system[0].text, 'synthetic home context');
assert.equal(calls.length, 1);
assert.equal(calls[0].command, 'fixture-xyz-axi');
assert.deepEqual(Array.from(calls[0].args), ['--xyz-axi-ambient-context']);
assert.equal(calls[0].options.cwd, '/scratch-project');
const server = await plugin.server({ directory: '/scratch-project' });
const output = { system: [] };
await server['experimental.chat.system.transform']({ sessionID: 'session-two' }, output);
assert.equal(output.system[0], 'synthetic home context');
assert.equal(calls.length, 2);
const live = await (await load('project')).server({ directory: '/scratch-project' });
for (let i = 0; i < 2; i++) {
  await live['experimental.chat.system.transform']({ sessionID: 'session-three' }, { system: [] });
}
assert.equal(calls.length, 3);
assert.deepEqual(Array.from(calls[2].args), ['--xyz-axi-ambient-context', '--xyz-axi-managed-hook', '--summary-project']);
assert.deepEqual(JSON.parse(calls[2].stdin.read().toString()), {
  hook_event_name: 'SessionStart', source: 'startup', session_id: 'session-three',
});
console.log('OpenCode session context delivered once per session');
