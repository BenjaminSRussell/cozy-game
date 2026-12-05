// Create/refresh a checkout of the ORIGINAL TS at parity/.base (git worktree at merge-base with origin/main,
// or PARITY_BASE_REF) with node_modules shared via junction/symlink. Prints the directory.
import { execSync } from 'node:child_process';
import { existsSync, lstatSync, rmdirSync, symlinkSync, unlinkSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const dir = resolve(root, 'parity/.base');
const sh = (c) => execSync(c, { cwd: root, encoding: 'utf8' }).trim();
const ref = process.env.PARITY_BASE_REF || sh('git merge-base HEAD origin/main');
// Drop the node_modules junction/symlink FIRST: `git worktree remove --force` would otherwise follow it on
// Windows and delete the shared node_modules.
const link = resolve(dir, 'node_modules');
try { if (lstatSync(link).isSymbolicLink()) { try { unlinkSync(link); } catch { rmdirSync(link); } } } catch { /* absent */ }
if (existsSync(dir)) { try { sh(`git worktree remove --force "${dir}"`); } catch { /* not a worktree */ } }
sh(`git worktree add --detach "${dir}" ${ref}`);
const nm = resolve(dir, 'node_modules');
if (!existsSync(nm)) symlinkSync(resolve(root, 'node_modules'), nm, 'junction');
console.error(`parity base: ${ref} at ${dir}`);
console.log(dir);
