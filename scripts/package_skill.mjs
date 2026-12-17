import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { assetFor, digest } from '../skills/xiaoyuzhou/scripts/run.mjs';

const asset = assetFor(process.platform, process.arch);
const exe = process.platform === 'win32' ? 'xyz-axi.exe' : 'xyz-axi';
const bytes = await readFile(join('target', 'release', exe));
await mkdir('dist', { recursive: true });
await writeFile(join('dist', asset), bytes);
await writeFile(join('dist', `${asset}.sha256`), `${digest(bytes)}\n`);
