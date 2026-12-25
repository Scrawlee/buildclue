import { spawn } from 'node:child_process';
import { access, readFile } from 'node:fs/promises';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const COMMAND_TIME = 10_000;
const PORT_TIME = 500;
const WINDOWS = process.platform === 'win32';

/**
 * Looks at this machine for the project of a folder. Of all commands, only
 * those that print the version of a tool are run.
 */
export async function inspect(folder, needs) {
	const root = join(folder, needs.rootDir);
	const [versions, paths, envFiles, ports] = await Promise.all([
		Promise.all(needs.commands.map((command) => version(command, root))),
		kept(needs.paths, (path) => access(join(folder, path)).then(() => true, () => false)),
		Promise.all(needs.envFiles.map((path) => readFile(join(folder, path), 'utf8').catch(() => undefined))),
		kept(needs.ports, answers),
	]);
	const machine = { versions: {}, paths, envFiles: {}, ports };
	needs.commands.forEach(({ name }, i) => {
		if (versions[i] !== undefined) machine.versions[name] ??= versions[i];
	});
	needs.envFiles.forEach((path, i) => {
		if (envFiles[i] !== undefined) machine.envFiles[path] = envFiles[i];
	});
	machine.variables = Object.keys(process.env).filter((name) => process.env[name]);
	return machine;
}

async function kept(list, test) {
	const tested = await Promise.all(list.map(test));
	return list.filter((_, i) => tested[i]);
}

/** What a command prints, or nothing when it fails. `undefined`: it does not exist. */
function version({ program, args, inProject }, root) {
	// Windows looks for programs in the current folder first, where the
	// project could have put its own.
	const cwd = inProject && !WINDOWS ? root : tmpdir();
	// Through `cmd` for npm and others, which are scripts there.
	const [file, given] = WINDOWS ? ['cmd', ['/D', '/C', program, ...args]] : [program, args];
	return new Promise((resolve) => {
		const child = spawn(file, given, {
			cwd,
			stdio: ['ignore', 'pipe', 'ignore'],
			timeout: COMMAND_TIME,
			windowsHide: true,
		});
		let output = '';
		child.stdout.setEncoding('utf8').on('data', (text) => {
			if (output.length < 4096) output += text;
		});
		child.on('error', (error) => resolve(error.code === 'ENOENT' ? undefined : ''));
		child.on('close', (code) => {
			// `cmd` says so when there is no such program.
			if (WINDOWS && (code === 1 || code === 9009)) resolve(undefined);
			else resolve(code === 0 ? output : '');
		});
	});
}

/** Whether something listens on a port of this machine. */
async function answers(port) {
	const tries = ['127.0.0.1', '::1'].map(
		(host) =>
			new Promise((resolve) => {
				const socket = connect({ host, port, timeout: PORT_TIME });
				const end = (found) => () => {
					socket.destroy();
					resolve(found);
				};
				socket.on('connect', end(true)).on('error', end(false)).on('timeout', end(false));
			}),
	);
	return (await Promise.all(tries)).includes(true);
}
