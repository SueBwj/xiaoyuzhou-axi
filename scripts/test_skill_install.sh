#!/usr/bin/env bash
set -euo pipefail

# Verify the approved npx install without touching real agent settings.
repo=$(pwd -P)
source_dir="$repo/dist"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/home" "$root/project"
cat > "$root/detect.mjs" <<'JS'
import { writeFileSync } from 'node:fs';
import { basename } from 'node:path';
if (basename(process.argv[1] ?? '') === 'run.mjs') {
  writeFileSync(process.env.EXECUTION_MARKER, 'executed');
  throw new Error('The installer must not execute the launcher');
}
JS
(
  cd "$root/project"
  env -i PATH="$PATH" HOME="$root/home" CODEX_HOME="$root/home/.codex" \
    npm_config_cache="$root/npm-cache" NODE_OPTIONS="--import=\"$root/detect.mjs\"" \
    EXECUTION_MARKER="$root/executed" \
    npx --yes skills@1.11.0 add "$source_dir" --skill xiaoyuzhou --agent codex --yes
)
test ! -e "$root/executed"
launcher="$root/project/.agents/skills/xiaoyuzhou/scripts/run.mjs"
cmp "$launcher" "$source_dir/skills/xiaoyuzhou/scripts/run.mjs"
cmp "$root/project/.agents/skills/xiaoyuzhou/SKILL.md" "$repo/skills/xiaoyuzhou/SKILL.md"
TEST_INSTALLED_LAUNCHER="$launcher" node --test scripts/test_skill_launcher.mjs
