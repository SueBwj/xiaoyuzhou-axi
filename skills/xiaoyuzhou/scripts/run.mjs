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

export function assetFor(platform, arch) {
  const target = `${platform}-${arch}`;
  if (!['darwin-arm64', 'linux-x64', 'win32-x64'].includes(target)) {
    throw new Error(`Unsupported platform: ${target}`);
  }
  return `xyz-axi-${target}${platform === 'win32' ? '.exe' : ''}`;
}

function cacheRoot() {
  const home = homedir();
  if (process.platform === 'darwin') return join(home, 'Library', 'Caches');
  const override = process.platform === 'win32' ? process.env.LOCALAPPDATA : process.env.XDG_CACHE_HOME;
  if (override && isAbsolute(override)) return override;
  return process.platform === 'win32' ? join(home, 'AppData', 'Local') : join(home, '.cache');
}

export function digest(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

function verify(bytes, checksum) {
  const expected = checksum.trim();
  if (!/^[0-9a-f]{64}$/.test(expected) || digest(bytes) !== expected) {
    throw new Error('SHA-256 verification failed');
  }
}

async function download(name, limit) {
  const signal = AbortSignal.timeout(60_000);
  const response = await fetch(`${release}/${name}`, { signal });
  if (!response.ok || !response.body) throw new Error(`Download failed for ${name} (HTTP ${response.status})`);
  const chunks = [];
  let length = 0;
  for await (const chunk of response.body) {
    length += chunk.length;
    if (length > limit) throw new Error(`Download exceeds size limit for ${name}`);
    chunks.push(chunk);
  }
  return Buffer.concat(chunks, length);
}

async function executable() {
  const asset = assetFor(process.platform, process.arch);
  const root = join(cacheRoot(), 'xiaoyuzhou-axi', tag);
  const entry = join(root, `${process.platform}-${process.arch}`);
  const binary = join(entry, process.platform === 'win32' ? 'xyz-axi.exe' : 'xyz-axi');
  const checksumPath = join(entry, 'sha256');
  async function verifyCache() {
    verify(await readFile(binary), await readFile(checksumPath, 'utf8'));
  }
  try {
    await verifyCache();
    return binary;
  } catch (error) {
    if (error.code !== 'ENOENT') throw new Error(`Invalid cache at ${entry}: ${error.message}`);
  }

  console.error(`xiaoyuzhou: downloading ${asset} from ${release}`);
  const checksum = (await download(`${asset}.sha256`, 256)).toString('utf8');
  const bytes = await download(asset, maxBinaryBytes);
  verify(bytes, checksum);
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
  return binary;
}

async function main() {
  const child = spawnSync(await executable(), process.argv.slice(2), { stdio: 'inherit' });
  if (child.error) throw child.error;
  if (child.signal) process.kill(process.pid, child.signal);
  process.exitCode = child.status ?? 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  main().catch((error) => {
    console.error(`xiaoyuzhou: ${error.message}`);
    process.exitCode = 1;
  });
}
