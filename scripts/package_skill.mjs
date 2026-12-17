import { execFileSync } from 'node:child_process';
import { chmod, copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { assetFor, digest, tag } from '../skills/xiaoyuzhou/scripts/run.mjs';

const asset = assetFor(process.platform, process.arch);
const exe = resolve('target', 'release', process.platform === 'win32' ? 'xyz-axi.exe' : 'xyz-axi');
const version = execFileSync(exe, ['--version'], { encoding: 'utf8' }).trim();
if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('Invalid CLI release version');
const bytes = await readFile(exe);
const binary = join('dist', asset);
await mkdir('dist', { recursive: true });
await writeFile(binary, bytes);
if (process.platform !== 'win32') await chmod(binary, 0o755);
await writeFile(`${binary}.sha256`, `${digest(bytes)}\n`);

// Stage the next pin separately. The installable Skill stays on the published
// tag until all three binaries and their checksums are available on GitHub.
const source = join('skills', 'xiaoyuzhou');
const staged = join('dist', source);
const script = join('scripts', 'run.mjs');
const launcher = await readFile(join(source, script), 'utf8');
const pin = `export const tag = '${tag}';`;
if (!launcher.includes(pin)) throw new Error('Missing Skill release pin');
await mkdir(join(staged, 'scripts'), { recursive: true });
await copyFile(join(source, 'SKILL.md'), join(staged, 'SKILL.md'));
await writeFile(join(staged, script), launcher.replace(pin, `export const tag = 'v${version}';`));
