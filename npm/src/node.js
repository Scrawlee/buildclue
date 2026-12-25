import { open, readdir } from 'node:fs/promises';
import { join } from 'node:path';
import {
	check,
	detect,
	detectAll,
	diagnose,
	explain,
	filesToCheck,
	filesToRead,
	needs,
} from './index.js';
import { inspect } from './machine.js';

export { check, detect, detectAll, diagnose, explain, filesToCheck, filesToRead, needs };

export const detectDirectory = async (folder, options) => detect(...(await project(folder, options)));
export const detectAllInDirectory = async (folder, options) =>
	detectAll(...(await project(folder, options)));
export const checkDirectory = async (folder, options) => {
	// Everything counts: what is in a built folder is published.
	const paths = await list(folder, new Set());
	return check(await read(folder, await filesToCheck(paths)), { ...options, paths });
};

export const diagnoseDirectory = async (folder, options) => {
	const given = await project(folder, options);
	const needed = await needs(...given);
	return needed && diagnose(given[0], await inspect(folder, needed), given[1]);
};

const SKIPPED = new Set(['node_modules', '.git', '.venv', 'venv', 'target', '.next', '.cache']);
const MAX_PATHS = 100_000;

/** Every path of a project, and the contents of the files that matter. */
async function project(folder, options) {
	const paths = await list(folder, SKIPPED);
	return [await read(folder, await filesToRead(paths, options)), { ...options, paths }];
}

async function list(folder, skipped) {
	const paths = [];
	const folders = [''];
	while (folders.length > 0 && paths.length < MAX_PATHS) {
		const dir = folders.pop();
		const entries = await readdir(join(folder, dir), { withFileTypes: true }).catch((error) => {
			// The top must be readable, a folder inside may not be.
			if (dir === '') throw error;
			return [];
		});
		for (const entry of entries) {
			const path = dir === '' ? entry.name : `${dir}/${entry.name}`;
			if (entry.isDirectory() && !skipped.has(entry.name)) folders.push(path);
			else if (entry.isFile()) paths.push(path);
		}
	}
	return paths;
}

async function read(folder, wanted) {
	const files = new Map();
	for (const { path, maxBytes } of wanted) {
		const contents = await start(join(folder, path), maxBytes).catch(() => undefined);
		if (contents !== undefined) files.set(path, contents);
	}
	return files;
}

/** The first bytes of a file, as text. */
async function start(path, maxBytes) {
	const file = await open(path);
	try {
		const { size } = await file.stat();
		const buffer = Buffer.alloc(Math.min(size, maxBytes));
		let length = 0;
		while (length < buffer.length) {
			const { bytesRead } = await file.read(buffer, length, buffer.length - length, length);
			if (bytesRead === 0) break;
			length += bytesRead;
		}
		return buffer.toString('utf8', 0, length);
	} finally {
		await file.close();
	}
}
