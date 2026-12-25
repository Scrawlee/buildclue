#!/usr/bin/env node
import { readFileSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { detectAllInDirectory } from './node.js';

const HELP = `Finds how to build a web project. Nothing is executed.

Usage: sitescout [options] [folder]

Options:
  --json           Print JSON (an object, or a list with --all)
  --all            Every site found, not only the best one
  --root <folder>  Look at this folder of the project only
  --node <list>    Node majors available, preferred first (24,26,22)
  -h, --help       This help
  -V, --version    The version

Exits with 1 when no site is found.`;

function describe(site) {
	const missing = site.env
		.filter((v) => !v.hasExample)
		.map((v) => v.name)
		.join(', ');
	const lines = [
		['folder', site.rootDir || '.'],
		['install', site.installCommand],
		['build', site.buildCommand],
		['output', site.outputDir === '' ? '.' : site.outputDir],
		['node', site.nodeVersion],
		['base', site.basePath],
		['from', site.hostingFile],
		['dev', site.dev && (site.dev.url ? `${site.dev.command}  (${site.dev.url})` : site.dev.command)],
		...site.tests.map((t) => ['test', `${t.command}  (${t.name})`]),
		['env', missing || null],
		...site.warnings.flatMap(({ message, fix }) => [
			['warning', message],
			['fix', fix?.command ?? null],
			['fix', fix?.file && fix.code ? `${fix.file}: ${fix.code.replaceAll('\n', '; ')}` : null],
		]),
	];
	const shown = lines.filter(([, value]) => value !== null);
	return [site.framework.name, ...shown.map(([k, v]) => `  ${k.padEnd(9)}${v}`)].join('\n') + '\n';
}

async function main() {
	const { values, positionals } = parseArgs({
		allowPositionals: true,
		options: {
			json: { type: 'boolean' },
			all: { type: 'boolean' },
			root: { type: 'string' },
			node: { type: 'string' },
			help: { type: 'boolean', short: 'h' },
			version: { type: 'boolean', short: 'V' },
		},
	});
	if (values.help) return console.log(HELP);
	if (values.version) {
		const { version } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url)));
		return console.log(version);
	}
	if (positionals.length > 1) throw new Error('one folder at a time (see --help)');
	const options = {};
	if (values.root !== undefined) options.root = values.root;
	if (values.node !== undefined) options.nodeVersions = values.node.split(',').map(Number);
	let found = await detectAllInDirectory(positionals[0] ?? '.', options);
	if (!values.all) found = found.slice(0, 1);
	if (values.json) console.log(JSON.stringify(values.all ? found : (found[0] ?? null), null, 2));
	else console.log(found.length > 0 ? found.map(describe).join('\n') : 'No site found.');
	if (found.length === 0) process.exitCode = 1;
}

main().catch((error) => {
	console.error(`sitescout: ${error.message}`);
	process.exitCode = 2;
});
