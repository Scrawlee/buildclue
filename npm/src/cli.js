#!/usr/bin/env node
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import {
	checkDirectory,
	detectAllInDirectory,
	detectDirectory,
	diagnoseDirectory,
	explain,
} from './node.js';

const HELP = `Finds how to build a web project. Nothing is executed.

Usage: sitescout [options] [folder]
       sitescout check [--base <path>] [--json] [folder]
       sitescout explain [--json] [file]
       sitescout doctor [--json] [folder]

check looks at a built site before it is published: missing files, broken
links, secrets. Without a folder, it takes the output of the project here.

explain reads the output of a build that failed, from a file or a pipe, and
says why: npm run build 2>&1 | sitescout explain

doctor compares this machine with what the project needs to run: tools and
their versions, dependencies, environment variables, services, ports. It only
runs commands that print a version.

Options:
  --json           Print JSON (an object, or a list with --all)
  --all            Every site found, not only the best one
  --root <folder>  Look at this folder of the project only
  --node <list>    Node majors available, preferred first (24,26,22)
  -h, --help       This help
  -V, --version    The version

Exits with 1 when no site is found, when check or doctor finds an error, or
when explain finds none.`;

/** "2 redirects, 1 header rule" */
function count(...lists) {
	const said = [];
	for (let i = 0; i < lists.length; i += 2) {
		const [{ length }, what] = [lists[i], lists[i + 1]];
		if (length > 0) said.push(`${length} ${what}${length > 1 ? 's' : ''}`);
	}
	return said.join(', ') || null;
}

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
		['dev', site.dev && (site.dev.url ? `${site.dev.command}  (${site.dev.url})` : site.dev.command)],
		...site.tests.map((t) => ['test', `${t.command}  (${t.name})`]),
		['env', missing || null],
		...site.services.map((s) => ['service', s.command + (s.port ? `  (port ${s.port})` : '')]),
		['rules', count(site.redirects, 'redirect', site.headers, 'header rule')],
		['from', site.hostingFile],
		...site.warnings.flatMap(({ message, fix }) => [
			['warning', message],
			['fix', fix?.command ?? null],
			['fix', fix?.file && fix.code ? `${fix.file}: ${fix.code.replaceAll('\n', '; ')}` : null],
		]),
	];
	const shown = lines.filter(([, value]) => value !== null);
	return [site.framework.name, ...shown.map(([k, v]) => `  ${k.padEnd(9)}${v}`)].join('\n') + '\n';
}

async function check(args) {
	const { values, positionals } = parseArgs({
		args,
		allowPositionals: true,
		options: { json: { type: 'boolean' }, base: { type: 'string' } },
	});
	if (positionals.length > 1) throw new Error('one folder at a time (see --help)');
	const folder = positionals[0] ?? (await built());
	const options = values.base === undefined ? {} : { basePath: values.base };
	const problems = await checkDirectory(folder, options);
	const errors = problems.filter((p) => p.severity === 'error').length;
	if (errors > 0) process.exitCode = 1;
	if (values.json) return console.log(JSON.stringify(problems, null, 2));
	for (const { severity, message, file, line, files } of problems) {
		console.log(severity.padEnd(9) + message);
		const more = files > 1 ? ` (and ${files - 1} more)` : '';
		if (file !== null) console.log(' '.repeat(9) + file + (line === null ? '' : `:${line}`) + more);
	}
	const said = (n, what) => `${n} ${what}${n === 1 ? '' : 's'}`;
	console.log(`${folder}: ${said(errors, 'error')}, ${said(problems.length - errors, 'warning')}`);
}

async function why(args) {
	const { values, positionals } = parseArgs({
		args,
		allowPositionals: true,
		options: { json: { type: 'boolean' } },
	});
	if (positionals.length > 1) throw new Error('one file at a time (see --help)');
	const [file = '-'] = positionals;
	const causes = await explain(readFileSync(file === '-' ? 0 : file, 'utf8'));
	if (causes.length === 0) process.exitCode = 1;
	if (values.json) return console.log(JSON.stringify(causes, null, 2));
	if (causes.length === 0) return console.log('No error found.');
	for (const { message, file, line, fix, logLine, excerpt } of causes) {
		console.log('error'.padEnd(9) + message);
		if (file !== null) console.log(' '.repeat(9) + file + (line === null ? '' : `:${line}`));
		if (fix?.command) console.log('fix'.padEnd(9) + fix.command);
		console.log(`line ${logLine}`.padEnd(9) + excerpt);
	}
}

async function doctor(args) {
	const { values, positionals } = parseArgs({
		args,
		allowPositionals: true,
		options: { json: { type: 'boolean' } },
	});
	if (positionals.length > 1) throw new Error('one folder at a time (see --help)');
	const findings = await diagnoseDirectory(positionals[0] ?? '.');
	if (findings === null || findings.some((f) => f.severity === 'error')) process.exitCode = 1;
	if (values.json) return console.log(JSON.stringify(findings, null, 2));
	if (findings === null) return console.log('No site found.');
	for (const { severity, message, fix } of findings) {
		console.log(severity.padEnd(9) + message);
		if (fix?.command) console.log('fix'.padEnd(9) + fix.command);
	}
	if (findings.length === 0) console.log('This machine has what the project needs.');
}

/** The output folder of the project here. */
async function built() {
	const site = await detectDirectory('.');
	if (site === null || site.outputDir === null) throw new Error('give the folder of the built site');
	const folder = join(site.rootDir, site.outputDir);
	if (existsSync(folder)) return folder;
	throw new Error(`${folder} does not exist: build the site first (${site.buildCommand})`);
}

async function main() {
	if (process.argv[2] === 'check') return check(process.argv.slice(3));
	if (process.argv[2] === 'doctor') return doctor(process.argv.slice(3));
	if (process.argv[2] === 'explain') return why(process.argv.slice(3));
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
