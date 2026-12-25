// Compiles the Rust crate to WebAssembly, as a file and as a module that holds it.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const dist = fileURLToPath(new URL('../dist/', import.meta.url));
// The messages of Rust hold the paths of its sources: the same ones on every machine.
const cargo = process.env.CARGO_HOME ?? join(homedir(), '.cargo');
const flags = [`--remap-path-prefix=${cargo}=/cargo`, `--remap-path-prefix=${root}=/buildclue/`];
execFileSync(
	'cargo',
	['build', '--profile', 'wasm', '--target', 'wasm32-unknown-unknown', '-p', 'buildclue-wasm'],
	{
		cwd: root,
		stdio: 'inherit',
		env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') },
	},
);
mkdirSync(dist, { recursive: true });
const wasm = readFileSync(`${root}/target/wasm32-unknown-unknown/wasm/buildclue_wasm.wasm`);
writeFileSync(`${dist}/buildclue.wasm`, wasm);
// The Go module embeds the same file; it is in the repository, as `go get` builds nothing.
writeFileSync(`${root}/go/buildclue.wasm`, wasm);
writeFileSync(`${dist}/wasm.js`, `export default '${wasm.toString('base64')}';\n`);
for (const file of ['README.md', 'LICENSE']) copyFileSync(`${root}/${file}`, `${dist}/../${file}`);
console.log(`buildclue.wasm: ${Math.round(wasm.length / 1024)} KB`);
