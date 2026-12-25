import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { createDetector } from 'buildclue/core';
import {
	check,
	checkDirectory,
	detect,
	detectAll,
	detectDirectory,
	diagnose,
	diagnoseDirectory,
	explain,
	filesToRead,
} from 'buildclue/node';

const vite = JSON.stringify({
	scripts: { build: 'vite build' },
	devDependencies: { vite: '^8.0.0' },
});

const folder = mkdtempSync(join(tmpdir(), 'buildclue-'));
after(() => rmSync(folder, { recursive: true }));
mkdirSync(join(folder, 'web/node_modules/astro'), { recursive: true });
mkdirSync(join(folder, 'empty'));
writeFileSync(join(folder, 'web/package.json'), vite);
writeFileSync(join(folder, 'web/package-lock.json'), '{}');
writeFileSync(join(folder, 'web/node_modules/astro/package.json'), '{}');
writeFileSync(join(folder, 'web/vite.config.ts'), "export default { build: { outDir: 'dïst' } }");

const cli = fileURLToPath(new URL('../src/cli.js', import.meta.url));

test('from contents, as an object or a Map', async () => {
	const site = await detect({ 'package.json': vite });
	assert.equal(site.framework.id, 'vite');
	assert.equal(site.buildCommand, 'npm run build');
	assert.equal(site.outputDir, 'dist');
	assert.equal(site.nodeVersion, 24);
	assert.deepEqual(await detect(new Map([['package.json', vite]])), site);
	assert.equal(await detect({}), null);
	assert.deepEqual(await detectAll({}), []);
});

test('the answers shared by every language', async () => {
	for (const [file, run] of [['cases', detectAll], ['checks', check]]) {
		const url = new URL(`../../fixtures/${file}.json`, import.meta.url);
		for (const { name, files, paths, options, expected } of JSON.parse(readFileSync(url))) {
			assert.deepEqual(await run(files, { ...options, paths }), expected, name);
		}
	}
});

test('options', async () => {
	const site = await detect(
		{ 'package.json': vite },
		{ paths: ['bun.lock'], nodeVersions: [22], tools: ['node'] },
	);
	assert.equal(site.nodeVersion, 22);
	assert.deepEqual(site.warnings.map((w) => w.code), ['tool_unavailable']);
	await assert.rejects(detect({}, { nodeVersion: 22 }), /unknown field/);
});

test('in two steps', async () => {
	const wanted = await filesToRead(['a/package.json', 'a/src/index.js']);
	assert.deepEqual(wanted.map((f) => f.path), ['a/package.json']);
});

test('from a folder of the disk', async () => {
	const site = await detectDirectory(folder);
	assert.equal(site.rootDir, 'web');
	assert.equal(site.installCommand, 'npm ci');
	assert.equal(site.outputDir, 'dïst');
	await assert.rejects(detectDirectory(join(folder, 'missing')), { code: 'ENOENT' });
});

test('failed builds shared by every language', async () => {
	const url = new URL('../../fixtures/logs.json', import.meta.url);
	for (const { name, output, expected } of JSON.parse(readFileSync(url))) {
		assert.deepEqual(await explain(output), expected, name);
	}
});

test('machines shared by every language', async () => {
	const url = new URL('../../fixtures/machines.json', import.meta.url);
	for (const { name, files, machine, expected } of JSON.parse(readFileSync(url))) {
		assert.deepEqual(await diagnose(files, machine), expected, name);
	}
});

test('this machine', async () => {
	const project = join(folder, 'project');
	mkdirSync(project);
	writeFileSync(join(project, 'package.json'), '{"devDependencies":{"vite":"8"}}');
	writeFileSync(join(project, '.env.example'), 'KEY_OF_THE_TEST=');
	const codes = (await diagnoseDirectory(project)).map((f) => f.code);
	assert.deepEqual(codes.filter((c) => c !== 'port_busy'), ['not_installed', 'env_missing']);
	const { status, stdout } = spawnSync(process.execPath, [cli, 'doctor', project]);
	assert.equal(status, 1);
	assert.match(String(stdout), /^error {4}The dependencies are not installed\.\nfix {6}npm install\n/);
});

test('a failed build in a pipe', () => {
	const run = (input) => spawnSync(process.execPath, [cli, 'explain'], { input });
	const failed = run('$ vite build\nsh: 1: vite: not found\n');
	assert.equal(failed.status, 0);
	assert.match(String(failed.stdout), /^error {4}vite is not installed.*\nline 2 {3}sh: 1: vite: not found\n$/);
	const fine = run('built in 412ms\n');
	assert.deepEqual([fine.status, String(fine.stdout)], [1, 'No error found.\n']);
});

test('a built site', async () => {
	const built = join(folder, 'built');
	mkdirSync(join(built, 'node_modules'), { recursive: true });
	writeFileSync(join(built, 'index.html'), '<script src="node_modules/a.js"></script><img src=b.png>');
	writeFileSync(join(built, 'node_modules/a.js'), '');
	const problems = await checkDirectory(built);
	assert.deepEqual(problems.map((p) => [p.code, p.target]), [['missing_file', 'b.png']]);
	const { status, stdout } = spawnSync(process.execPath, [cli, 'check', built]);
	assert.equal(status, 1);
	assert.match(String(stdout), /^error {4}b\.png is used .*\n {9}index\.html:1\n.*1 error, 0 warnings\n$/);
});

test('from a compiled module', async () => {
	const file = fileURLToPath(import.meta.resolve('buildclue/buildclue.wasm'));
	const detector = await createDetector(await WebAssembly.compile(readFileSync(file)));
	for (let i = 0; i < 1000; i++) detector.detect({ 'package.json': vite });
	assert.equal(detector.detect({ 'package.json': vite }).framework.id, 'vite');
});

test('command line', () => {
	const site = JSON.parse(execFileSync(process.execPath, [cli, '--json', folder]));
	assert.equal(site.framework.id, 'vite');
	assert.match(String(execFileSync(process.execPath, [cli, folder])), /^Vite\n {2}folder {3}web\n/);
	const run = (...args) => spawnSync(process.execPath, [cli, ...args]).status;
	assert.equal(run(join(folder, 'empty')), 1);
	assert.equal(run('--nope'), 2);
});
