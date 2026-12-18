import { execFileSync } from 'node:child_process';
import { chmod, copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { assetFor, digest, tag } from '../skills/xiaoyuzhou/scripts/run.mjs';

const asset = assetFor(process.platform, process.arch);
const exe = resolve('target', 'release', process.platform === 'win32' ? 'xyz-axi.exe' : 'xyz-axi');
const version = execFileSync(exe, ['--version'], { encoding: 'utf8' }).trim();
if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('Invalid CLI release version');
if (tag !== `v${version}`) {
  throw new Error(`Skill pins ${tag} but the native CLI is v${version}. Update the launcher before tagging.`);
}
const bytes = await readFile(exe);
const binary = join('dist', asset);
await mkdir('dist', { recursive: true });
await writeFile(binary, bytes);
if (process.platform !== 'win32') await chmod(binary, 0o755);
await writeFile(`${binary}.sha256`, `${digest(bytes)}\n`);

// Ship exactly the launcher that users get when installing from the tag.
const source = join('skills', 'xiaoyuzhou');
const staged = join('dist', source);
const script = join('scripts', 'run.mjs');
await mkdir(join(staged, 'scripts'), { recursive: true });
await copyFile(join(source, 'SKILL.md'), join(staged, 'SKILL.md'));
await copyFile(join(source, script), join(staged, script));
