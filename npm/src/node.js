import { open, readdir } from 'node:fs/promises';
import { join } from 'node:path';
import { detect, detectAll, filesToRead } from './index.js';

export { detect, detectAll, filesToRead };

export const detectDirectory = async (folder, options) => detect(...(await read(folder, options)));
export const detectAllInDirectory = async (folder, options) =>
	detectAll(...(await read(folder, options)));

const SKIPPED = new Set(['node_modules', '.git', '.venv', 'venv', 'target', '.next', '.cache']);
const MAX_PATHS = 100_000;

/** Every path of a folder, and the contents of the files that matter. */
async function read(folder, options) {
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
			if (entry.isDirectory() && !SKIPPED.has(entry.name)) folders.push(path);
			else if (entry.isFile()) paths.push(path);
		}
	}
	const files = new Map();
	for (const { path, maxBytes } of await filesToRead(paths, options)) {
		const contents = await start(join(folder, path), maxBytes).catch(() => undefined);
		if (contents !== undefined) files.set(path, contents);
	}
	return [files, { ...options, paths }];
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
