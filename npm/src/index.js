import wasm from '../dist/wasm.js';
import { createDetector } from './core.js';

let detector;

/** Compiled once, at the first call. */
function load() {
	detector ??= WebAssembly.compile(Uint8Array.from(atob(wasm), (c) => c.charCodeAt(0))).then(
		createDetector,
	);
	return detector;
}

export const detect = async (files, options) => (await load()).detect(files, options);
export const detectAll = async (files, options) => (await load()).detectAll(files, options);
export const filesToRead = async (paths, options) => (await load()).filesToRead(paths, options);
