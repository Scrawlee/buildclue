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
export const check = async (files, options) => (await load()).check(files, options);
export const filesToCheck = async (paths) => (await load()).filesToCheck(paths);
export const needs = async (files, options) => (await load()).needs(files, options);
export const diagnose = async (files, machine, options) =>
	(await load()).diagnose(files, machine, options);
export const explain = async (output) => (await load()).explain(output);
export const filesToRead = async (paths, options) => (await load()).filesToRead(paths, options);
