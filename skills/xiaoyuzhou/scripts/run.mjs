import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { realpathSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { pathToFileURL } from 'node:url';

export const tag = 'v1.0.0';
const release = `https://github.com/SueBwj/xiaoyuzhou-axi/releases/download/${tag}`;
const maxBinaryBytes = 64 * 1024 * 1024;

const failures = {
  UNSUPPORTED_PLATFORM: ['No release binary for this platform', 'Use Apple Silicon macOS or x64 Linux or Windows'],
  DOWNLOAD_FAILED: ['Could not download the pinned release asset', 'Check your connection and the pinned GitHub release assets before retrying'],
  DOWNLOAD_TOO_LARGE: ['The release asset exceeded its download limit', 'Check the pinned release assets before retrying and do not bypass the limit'],
  INTEGRITY_FAILED: ['The downloaded asset failed SHA-256 verification', 'Check the binary and its SHA-256 file on the pinned release before retrying'],
  CACHE_INTEGRITY_FAILED: ['The cached binary failed SHA-256 verification', 'Remove this version of xiaoyuzhou-axi from the launcher cache and rerun to download a verified copy'],
  HASH_UNAVAILABLE: ['Could not compute the SHA-256 digest', 'Use Node.js 22 or later with SHA-256 enabled and rerun'],
  CACHE_IO_FAILED: ['Could not read or install the cached binary', 'Restore read access to the binary and checksum or remove the affected version. Check cache write access and free space and clear any file blocking the cache directory before retrying'],
  SPAWN_FAILED: ['Could not start the verified binary', 'Check that execution is allowed from the launcher cache and that the binary matches your platform'],
};

class LauncherError extends Error {
  constructor(code) {
    super(failures[code][0]);
    this.record = { code, error: this.message, help: failures[code][1] };
  }
}

export function assetFor(platform, arch) {
  const target = `${platform}-${arch}`;
  if (!['darwin-arm64', 'linux-x64', 'win32-x64'].includes(target)) {
    throw new LauncherError('UNSUPPORTED_PLATFORM');
  }
  return `xyz-axi-${target}${platform === 'win32' ? '.exe' : ''}`;
}

function cacheRoot() {
  let home;
  try {
    home = homedir();
  } catch {
    throw new LauncherError('CACHE_IO_FAILED');
  }
  if (process.platform === 'darwin') return join(home, 'Library', 'Caches');
  const override = process.platform === 'win32' ? process.env.LOCALAPPDATA : process.env.XDG_CACHE_HOME;
  if (override && isAbsolute(override)) return override;
  return process.platform === 'win32' ? join(home, 'AppData', 'Local') : join(home, '.cache');
}

export function digest(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

function verify(bytes, checksum, code) {
  const expected = checksum.trim();
  if (!/^[0-9a-f]{64}$/.test(expected)) throw new LauncherError(code);
  let actual;
  try {
    actual = digest(bytes);
  } catch {
    throw new LauncherError('HASH_UNAVAILABLE');
  }
  if (actual !== expected) throw new LauncherError(code);
}

async function download(name, limit) {
  try {
    const signal = AbortSignal.timeout(60_000);
    const response = await fetch(`${release}/${name}`, { signal });
    if (!response.ok || !response.body) throw new LauncherError('DOWNLOAD_FAILED');
    const chunks = [];
    let length = 0;
    for await (const chunk of response.body) {
      length += chunk.length;
      if (length > limit) throw new LauncherError('DOWNLOAD_TOO_LARGE');
      chunks.push(chunk);
    }
    return Buffer.concat(chunks, length);
  } catch (error) {
    if (error instanceof LauncherError) throw error;
    throw new LauncherError('DOWNLOAD_FAILED');
  }
}

async function executable() {
  const asset = assetFor(process.platform, process.arch);
  const root = join(cacheRoot(), 'xiaoyuzhou-axi', tag);
  const entry = join(root, `${process.platform}-${process.arch}`);
  const binary = join(entry, process.platform === 'win32' ? 'xyz-axi.exe' : 'xyz-axi');
  const checksumPath = join(entry, 'sha256');
  async function verifyCache() {
    verify(await readFile(binary), await readFile(checksumPath, 'utf8'), 'CACHE_INTEGRITY_FAILED');
  }
  try {
    await verifyCache();
    return binary;
  } catch (error) {
    if (error instanceof LauncherError) throw error;
    if (error.code !== 'ENOENT') throw new LauncherError('CACHE_IO_FAILED');
  }

  console.error(`xiaoyuzhou: downloading ${asset} from ${release}`);
  const checksum = (await download(`${asset}.sha256`, 256)).toString('utf8');
  const bytes = await download(asset, maxBinaryBytes);
  verify(bytes, checksum, 'INTEGRITY_FAILED');
  try {
    await mkdir(root, { recursive: true, mode: 0o700 });
    const staged = await mkdtemp(join(root, '.download-'));
    try {
      await writeFile(join(staged, process.platform === 'win32' ? 'xyz-axi.exe' : 'xyz-axi'), bytes, { mode: 0o700 });
      await writeFile(join(staged, 'sha256'), checksum, { mode: 0o600 });
      try {
        await rename(staged, entry);
      } catch (error) {
        // A simultaneous invocation may have installed this version first.
        if (!['EEXIST', 'ENOTEMPTY', 'EPERM'].includes(error.code)) throw error;
        await verifyCache();
      }
    } finally {
      await rm(staged, { recursive: true, force: true });
    }
  } catch (error) {
    if (error instanceof LauncherError) throw error;
    throw new LauncherError('CACHE_IO_FAILED');
  }
  return binary;
}

function outputFormat(args) {
  let format;
  // Match the Rust CLI's format-only scan without modifying the child's arguments.
  for (let i = 0; i < args.length; i++) {
    if (args[i] !== '--format') continue;
    if (format) return { error: '--format may be specified only once' };
    format = args[++i];
    if (format !== 'toon' && format !== 'json') return { error: '--format requires toon or json' };
  }
  return { format: format ?? 'toon' };
}

async function reportFailure(record, format, { status = 1, brokenPipeStatus = 1 } = {}) {
  // Records contain only fixed strings; the format errors starting with '-' need TOON quotes.
  const output = format === 'json' ? JSON.stringify(record)
    : Object.entries(record).map(([key, value]) => `${key}: ${value.startsWith('-') ? JSON.stringify(value) : value}`).join('\n');
  // Node emits the write error even after calling the callback with it.
  process.exitCode = await new Promise((resolve) => {
    const writeFailed = (error) => resolve(error.code === 'EPIPE' ? brokenPipeStatus : 1);
    process.stdout.once('error', writeFailed);
    process.stdout.write(`${output}\n`, (error) => error ? writeFailed(error) : resolve(status));
  });
}

async function main(args) {
  const { error, format } = outputFormat(args);
  if (error) {
    // Match the Rust CLI's successful write outcome when the format diagnostic has no reader.
    await reportFailure({ code: 'VALIDATION_ERROR', error, help: 'Use --format toon or --format json' },
      'toon', { status: 2, brokenPipeStatus: 0 });
    return;
  }

  let child;
  try {
    const binary = await executable();
    try {
      child = spawnSync(binary, args, { stdio: 'inherit' });
    } catch {
      throw new LauncherError('SPAWN_FAILED');
    }
    if (child.error) throw new LauncherError('SPAWN_FAILED');
  } catch (error) {
    if (!(error instanceof LauncherError)) throw error;
    await reportFailure(error.record, format);
    return;
  }

  if (child.signal) process.kill(process.pid, child.signal);
  process.exitCode = child.status ?? 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  await main(process.argv.slice(2));
}
