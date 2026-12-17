import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { assetFor, digest } from '../skills/xiaoyuzhou/scripts/run.mjs';

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'xiaoyuzhou-launcher-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const preload = join(root, 'transport.mjs');
  const asset = assetFor(process.platform, process.arch);
  const base = 'https://github.com/SueBwj/xiaoyuzhou-axi/releases/download/v1.0.0/';
  const assetFile = resolve('dist', asset);
  const checksumFile = resolve('dist', asset + '.sha256');
  const launcher = resolve(process.env.TEST_INSTALLED_LAUNCHER ?? 'skills/xiaoyuzhou/scripts/run.mjs');
  writeFileSync(preload, `
    import { appendFileSync, readFileSync } from 'node:fs';
    import childProcess from 'node:child_process';
    import { syncBuiltinESMExports } from 'node:module';
    const { MODE, TRACE } = process.env;
    const record = (event) => appendFileSync(TRACE, event + '\\n');
    const { spawnSync } = childProcess;
    childProcess.spawnSync = (...args) => {
      record('spawn');
      return spawnSync(...args);
    };
    syncBuiltinESMExports();
    if (MODE === 'unsupported') Object.defineProperty(process, 'arch', { value: 'ia32' });
    globalThis.fetch = async (url) => {
      record('fetch');
      if (MODE === 'offline' || MODE === 'unsupported') throw new Error('unexpected network');
      if (url === ${JSON.stringify(base + asset + '.sha256')}) {
        if (MODE === 'missing') return new Response('private response body', {status: 404});
        if (MODE === 'stream-error') return new Response(new ReadableStream({
          start(controller) { controller.error(new Error('private stream diagnostic')); }
        }));
        const checksum = readFileSync(${JSON.stringify(checksumFile)}, 'utf8');
        if (MODE === 'large-checksum') return new Response(checksum.repeat(4));
        return new Response(MODE === 'bad' ? '0'.repeat(64) : checksum);
      }
      if (url === ${JSON.stringify(base + asset)}) {
        const bytes = readFileSync(${JSON.stringify(assetFile)});
        if (MODE === 'large-binary') {
          let sent = 0;
          return new Response(new ReadableStream({
            pull(controller) {
              controller.enqueue(bytes);
              sent += bytes.length;
              if (sent > 64 * 1024 * 1024) controller.close();
            }
          }));
        }
        return new Response(bytes);
      }
      throw new Error('unexpected asset URL: ' + url);
    };
  `);
  const binaryName = process.platform === 'win32' ? 'xyz-axi.exe' : 'xyz-axi';
  const home = (name) => join(root, name);
  const cache = (name) => join(home(name), ...(process.platform === 'darwin' ? ['Library', 'Caches'] : []), 'xiaoyuzhou-axi');
  const entry = (name) => join(cache(name), 'v1.0.0', `${process.platform}-${process.arch}`);
  const binary = (name) => join(entry(name), binaryName);
  let invocation = 0;
  function run(name, mode, ...args) {
    mkdirSync(home(name), { recursive: true });
    const trace = join(root, `trace-${++invocation}`);
    const env = { SystemRoot: process.env.SystemRoot ?? '', HOME: home(name), USERPROFILE: home(name),
      LOCALAPPDATA: home(name), XDG_CACHE_HOME: home(name), PATH: home(name), MODE: mode, TRACE: trace };
    const result = spawnSync(process.execPath, ['--import', pathToFileURL(preload).href, launcher, ...args],
      { env, cwd: root, encoding: 'utf8' });
    assert.ifError(result.error);
    return { ...result, name, events: existsSync(trace) ? readFileSync(trace, 'utf8').trim().split('\n') : [], cwd: root };
  }
  return { root, run, cache, entry, binary, assetFile, launcher };
}

function failure(t, result, { code, status = 1, format = 'toon', help, events, downloads = false }) {
  assert.equal(result.status, status, result.stderr);
  let record;
  if (format === 'json') {
    record = JSON.parse(result.stdout);
    assert.deepEqual(Object.keys(record).sort(), ['code', 'error', 'help']);
  } else {
    const fields = /^code: ([A-Z_]+)\nerror: ([^\r\n]+)\nhelp: ([^\r\n]+)\n$/.exec(result.stdout);
    assert.ok(fields, `Expected one TOON error record on stdout, got ${JSON.stringify(result.stdout)}`);
    record = { code: fields[1], error: fields[2], help: fields[3] };
  }
  assert.equal(record.code, code);
  assert.ok(record.error.trim());
  assert.match(record.help, help);
  assert.ok(!result.stdout.includes(result.cwd));
  assert.doesNotMatch(result.stdout, /private response body|private stream diagnostic|unexpected network|unexpected asset URL/);
  assert.equal(result.stderr, downloads ? `xiaoyuzhou: downloading ${assetFor(process.platform, process.arch)} from https://github.com/SueBwj/xiaoyuzhou-axi/releases/download/v1.0.0\n` : '');
  assert.deepEqual(result.events, events);
  t.diagnostic(JSON.stringify({ case: result.name, status: result.status, format, stdout: result.stdout,
    stderr: result.stderr, events: result.events }));
}

// Approved launcher failure contract, including the requirement to reject an executable before spawn.
test('launcher failures report one structured error and never start an unverified asset', (t) => {
  const f = fixture(t);
  const cases = [
    ['unsupported', 'UNSUPPORTED_PLATFORM', /Apple Silicon macOS/, [], false],
    ['missing', 'DOWNLOAD_FAILED', /Check your connection/, ['fetch'], true],
    ['stream-error', 'DOWNLOAD_FAILED', /Check your connection/, ['fetch'], true],
    ['large-checksum', 'DOWNLOAD_TOO_LARGE', /do not bypass the limit/, ['fetch'], true],
    ['large-binary', 'DOWNLOAD_TOO_LARGE', /do not bypass the limit/, ['fetch', 'fetch'], true],
    ['bad', 'INTEGRITY_FAILED', /Check the binary and its SHA-256 file/, ['fetch', 'fetch'], true],
  ];
  for (const [mode, code, help, events, downloads] of cases) {
    for (const format of ['toon', 'json']) {
      const args = format === 'json' ? ['--format', 'json'] : [];
      failure(t, f.run(mode, mode, '--version', ...args), { code, help, events, downloads, format });
      assert.equal(existsSync(f.cache(mode)), false);
    }
  }

  mkdirSync(f.entry('corrupt'), { recursive: true });
  writeFileSync(f.binary('corrupt'), readFileSync(f.assetFile), { mode: 0o700 });
  const wrongChecksum = `${'0'.repeat(64)}\n`;
  const checksum = join(f.entry('corrupt'), 'sha256');
  writeFileSync(checksum, wrongChecksum);
  failure(t, f.run('corrupt', 'offline', '--version', '--format', 'json'), {
    code: 'CACHE_INTEGRITY_FAILED', format: 'json', help: /Remove this version/, events: [],
  });
  assert.equal(readFileSync(checksum, 'utf8'), wrongChecksum);

  mkdirSync(join(f.entry('cache-read'), 'sha256'), { recursive: true });
  writeFileSync(f.binary('cache-read'), readFileSync(f.assetFile));
  failure(t, f.run('cache-read', 'offline', '--version'), {
    code: 'CACHE_IO_FAILED', help: /write permissions and free space/, events: [],
  });

  const entry = f.entry('cache-write');
  // A nonempty target with only one cache file cannot be replaced by an atomic directory rename.
  mkdirSync(entry, { recursive: true });
  writeFileSync(join(entry, 'sha256'), wrongChecksum);
  failure(t, f.run('cache-write', 'good', '--version'), {
    code: 'CACHE_IO_FAILED', help: /file blocking its directory/, events: ['fetch', 'fetch'], downloads: true,
  });
  assert.equal(existsSync(f.binary('cache-write')), false);
  assert.deepEqual(readdirSync(join(f.cache('cache-write'), 'v1.0.0')), [`${process.platform}-${process.arch}`]);

  const bytes = readFileSync(f.assetFile);
  const unlaunchable = process.platform === 'win32' ? bytes.subarray(0, 64) : bytes;
  mkdirSync(f.entry('spawn'), { recursive: true });
  writeFileSync(f.binary('spawn'), unlaunchable);
  if (process.platform !== 'win32') chmodSync(f.binary('spawn'), 0o600);
  writeFileSync(join(f.entry('spawn'), 'sha256'), `${digest(unlaunchable)}\n`);
  failure(t, f.run('spawn', 'offline', '--version'), {
    code: 'SPAWN_FAILED', help: /execution is allowed/, events: ['spawn'],
  });
});

// Approved one-install path: exercise the real binary and compare the Rust format contract directly.
test('the Skill installs once and preserves the CLI contract on verified offline cache hits', (t) => {
  const f = fixture(t);
  const first = f.run('good', 'good', '--version');
  assert.equal(first.status, 0, first.stderr);
  assert.equal(first.stdout, '1.0.0\n');
  assert.match(first.stderr, /downloading/);
  assert.deepEqual(first.events, ['fetch', 'fetch', 'spawn']);
  assert.deepEqual(readFileSync(f.binary('good')), readFileSync(f.assetFile));
  t.diagnostic(JSON.stringify({ status: first.status, stdout: first.stdout, events: first.events, installed: 'packaged bytes match cache' }));
  for (const flag of ['-v', '-V', '--version']) {
    const cached = f.run('good', 'offline', flag);
    assert.equal(cached.status, 0, cached.stderr);
    assert.equal(cached.stderr, '');
    assert.equal(cached.stdout, '1.0.0\n');
    assert.deepEqual(cached.events, ['spawn']);
    t.diagnostic(JSON.stringify({ flag, status: cached.status, stdout: cached.stdout, events: cached.events }));
  }
  for (const args of [['--format'], ['--format', 'JSON'], ['--format', 'json', '--format', 'toon']]) {
    const rejected = f.run('invalid-format', 'offline', ...args);
    const direct = spawnSync(f.binary('good'), args, { encoding: 'utf8' });
    assert.ifError(direct.error);
    failure(t, rejected, { code: 'VALIDATION_ERROR', status: 2, help: /^Use --format toon or --format json$/, events: [] });
    assert.equal(rejected.stdout, direct.stdout);
    assert.equal(rejected.status, direct.status);
    assert.equal(existsSync(f.cache('invalid-format')), false);
  }
  const help = f.run('good', 'offline', 'transcript', 'view', '--help', '--format', 'json');
  assert.equal(help.status, 0, help.stderr);
  assert.match(JSON.parse(help.stdout).usage, /transcript view/);
  const args = ['--version', '--wrong', '--format', 'json'];
  const bad = f.run('good', 'offline', ...args);
  const direct = spawnSync(f.binary('good'), args, { encoding: 'utf8' });
  assert.ifError(direct.error);
  assert.equal(bad.status, 2, bad.stderr);
  assert.equal(bad.stdout, direct.stdout);
  assert.equal(bad.stderr, direct.stderr);
  assert.deepEqual(bad.events, ['spawn']);
  assert.equal(JSON.parse(bad.stdout).error, 'Unknown or unsupported argument: --wrong');
  t.diagnostic(JSON.stringify({ status: bad.status, stdout: JSON.parse(bad.stdout), events: bad.events }));
  const text = 'And so, my fellow Americans:';
  writeFileSync(join(f.root, 'speech excerpt.json'), JSON.stringify([{ startMs: 0, text }]));
  const local = f.run('good', 'offline', 'transcript', 'view', '--input', 'speech excerpt.json', '--format', 'json');
  assert.equal(local.status, 0, local.stderr);
  assert.equal(JSON.parse(local.stdout).segments[0].text, text);
  assert.deepEqual(readFileSync(f.launcher), readFileSync('skills/xiaoyuzhou/scripts/run.mjs'));
});
