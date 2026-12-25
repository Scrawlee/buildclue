// The detector around a compiled WebAssembly module. JSON goes in and out.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

const machineInput = ({ paths = [], variables = [], ports = [], ...machine }) => ({
	...machine,
	paths: [...paths],
	variables: [...variables],
	ports: [...ports],
});

/** @param {WebAssembly.Module} module */
export async function createDetector(module) {
	const { exports } = await WebAssembly.instantiate(module, {});

	function call(name, input) {
		const bytes = encoder.encode(JSON.stringify(input));
		const address = exports.alloc(bytes.length);
		new Uint8Array(exports.memory.buffer, address, bytes.length).set(bytes);
		const packed = BigInt.asUintN(64, exports[name](address, bytes.length));
		const [at, length] = [Number(packed >> 32n), Number(packed & 0xffffffffn)];
		const answer = JSON.parse(
			decoder.decode(new Uint8Array(exports.memory.buffer, at, length)),
		);
		exports.free(at, length);
		if (answer.error) throw new TypeError(`buildclue: ${answer.error}`);
		return answer.ok;
	}

	const input = (files, { paths = [], machine, ...options } = {}) => ({
		files: files instanceof Map ? Object.fromEntries(files) : files,
		paths: [...paths],
		options,
		...(machine && { machine }),
	});

	return {
		detect: (files, options) => call('detect', input(files, options)),
		detectAll: (files, options) => call('detect_all', input(files, options)),
		check: (files, options) => call('check', input(files, options)),
		filesToCheck: (paths) => call('files_to_check', input({}, { paths })),
		needs: (files, options) => call('needs', input(files, options)),
		diagnose: (files, machine, options) =>
			call('diagnose', input(files, { ...options, machine: machineInput(machine) })),
		explain: (output) => call('explain', { output }),
		filesToRead: (paths, options) => call('files_to_read', input({}, { ...options, paths })),
	};
}
