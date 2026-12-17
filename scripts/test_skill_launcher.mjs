import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { assetFor } from '../skills/xiaoyuzhou/scripts/run.mjs';

// Approved one-install path: run the real release binary behind an isolated download transport.
test('the Skill verifies the release asset, preserves the CLI contract and reuses its cache offline', () => {
  const root = mkdtempSync(join(tmpdir(), 'xiaoyuzhou-launcher-'));
  try {
    const preload = join(root, 'transport.mjs');
    const asset = assetFor(process.platform, process.arch);
    const base = 'https://github.com/SueBwj/xiaoyuzhou-axi/releases/download/v1.0.0/';
    writeFileSync(preload, `
      import { readFileSync } from 'node:fs';
      if (process.env.MODE === 'unsupported') Object.defineProperty(process, 'arch', {value: 'ia32'});
      globalThis.fetch = async (url) => {
        if (process.env.MODE === 'offline' || process.env.MODE === 'unsupported') throw new Error('unexpected network');
        if (process.env.MODE === 'missing') return new Response(null, {status: 404});
        if (url === ${JSON.stringify(base + asset + '.sha256')}) {
          return new Response(process.env.MODE === 'bad' ? '0'.repeat(64) : readFileSync(${JSON.stringify(resolve('dist', asset + '.sha256'))}));
        }
        if (url === ${JSON.stringify(base + asset)}) return new Response(readFileSync(${JSON.stringify(resolve('dist', asset))}));
        throw new Error('unexpected asset URL: ' + url);
      };
    `);
    const launcher = resolve(process.env.TEST_INSTALLED_LAUNCHER ?? 'skills/xiaoyuzhou/scripts/run.mjs');
    const run = (mode, ...args) => {
      const home = join(root, mode === 'offline' ? 'good' : mode);
      mkdirSync(home, { recursive: true });
      const env = { SystemRoot: process.env.SystemRoot ?? '', HOME: home, USERPROFILE: home,
        LOCALAPPDATA: home, XDG_CACHE_HOME: home, PATH: home, MODE: mode };
      const result = spawnSync(process.execPath, ['--import', pathToFileURL(preload).href, launcher, ...args],
        { env, cwd: root, encoding: 'utf8' });
      assert.ifError(result.error);
      return result;
    };
    for (const [mode, error] of [['bad', /SHA-256 verification failed/], ['missing', /HTTP 404/],
      ['unsupported', /Unsupported platform/]]) {
      const result = run(mode, '--version');
      assert.equal(result.status, 1, result.stderr);
      assert.equal(result.stdout, '');
      assert.match(result.stderr, error);
      const home = join(root, mode);
      const cache = process.platform === 'darwin' ? join(home, 'Library', 'Caches') : home;
      assert.equal(existsSync(join(cache, 'xiaoyuzhou-axi')), false);
    }
    const first = run('good', '--version');
    assert.equal(first.status, 0, first.stderr);
    assert.equal(first.stdout.trim(), '1.0.0');
    assert.match(first.stderr, /downloading/);
    for (const flag of ['-v', '-V']) {
      const cached = run('offline', flag);
      assert.equal(cached.status, 0, cached.stderr);
      assert.equal(cached.stderr, '');
      assert.equal(cached.stdout.trim(), '1.0.0');
    }
    const help = run('offline', 'transcript', 'view', '--help', '--format', 'json');
    assert.equal(help.status, 0, help.stderr);
    assert.match(JSON.parse(help.stdout).usage, /transcript view/);
    const bad = run('offline', '--version', '--wrong', '--format', 'json');
    assert.equal(bad.status, 2, bad.stderr);
    assert.equal(JSON.parse(bad.stdout).error, 'Unknown or unsupported argument: --wrong');
    const text = 'And so, my fellow Americans:';
    writeFileSync(join(root, 'speech excerpt.json'), JSON.stringify([{ startMs: 0, text }]));
    const local = run('offline', 'transcript', 'view', '--input', 'speech excerpt.json', '--format', 'json');
    assert.equal(local.status, 0, local.stderr);
    assert.equal(JSON.parse(local.stdout).segments[0].text, text);
    // An installed launcher must be the checked-in Skill script, not a separate CLI.
    assert.deepEqual(readFileSync(launcher), readFileSync('skills/xiaoyuzhou/scripts/run.mjs'));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
