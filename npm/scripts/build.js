// Compiles the Rust crate to WebAssembly, as a file and as a module that holds it.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const dist = fileURLToPath(new URL('../dist/', import.meta.url));
execFileSync(
	'cargo',
	['build', '--profile', 'wasm', '--target', 'wasm32-unknown-unknown', '-p', 'sitescout-wasm'],
	{ cwd: root, stdio: 'inherit' },
);
mkdirSync(dist, { recursive: true });
const wasm = readFileSync(`${root}/target/wasm32-unknown-unknown/wasm/sitescout_wasm.wasm`);
writeFileSync(`${dist}/sitescout.wasm`, wasm);
// The Go module embeds the same file; it is in the repository, as `go get` builds nothing.
writeFileSync(`${root}/go/sitescout.wasm`, wasm);
writeFileSync(`${dist}/wasm.js`, `export default '${wasm.toString('base64')}';\n`);
for (const file of ['README.md', 'LICENSE']) copyFileSync(`${root}/${file}`, `${dist}/../${file}`);
console.log(`sitescout.wasm: ${Math.round(wasm.length / 1024)} KB`);
