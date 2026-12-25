export interface Options {
	/** Look at this folder only, instead of searching for the project. */
	root?: string;
	/** Node majors available, the preferred ones first. Default: 24, 26, 22, 20, 18. */
	nodeVersions?: number[];
	/** Tools installed. Default: no limit. */
	tools?: Tool[];
}

export interface DetectOptions extends Options {
	/** Every path of the project. The more there are, the better the guess. */
	paths?: Iterable<string>;
}

export type Tool =
	| 'node'
	| 'bun'
	| 'deno'
	| 'python'
	| 'ruby'
	| 'go'
	| 'rust'
	| 'hugo'
	| 'zola'
	| 'quarto'
	| 'flutter'
	| 'dotnet';

export type WarningCode =
	/** The project renders on a server: a setting must change to get static files. */
	| 'needs_static_config'
	/** The site has no `index.html`: another file must answer every address. */
	| 'no_index'
	/** The output folder is set by code that cannot be read. */
	| 'output_unclear'
	/** Nothing tells how to build the project. */
	| 'build_unclear'
	/** The project must be exported from its own editor first. */
	| 'export_first'
	/** The pinned Node version is not available or not accepted: another one was chosen. */
	| 'node_pin_ignored'
	/** No available Node version suits the project. */
	| 'node_unavailable'
	/** The project needs a tool missing from `tools`. */
	| 'tool_unavailable'
	/** Redirects or headers of the hosting file have no equivalent elsewhere. */
	| 'rule_ignored';

export interface Detection {
	framework: {
		/** Stable, for code: `vite`, `sveltekit`, `hugo`, `static`... */
		id: string;
		/** For people: `Vite`, `SvelteKit`... */
		name: string;
	};
	/** Folder of the project's own files (`""`: the top). */
	projectDir: string;
	/** Folder to run the commands in: `projectDir`, or the workspace root above it. */
	rootDir: string;
	installCommand: string | null;
	buildCommand: string | null;
	/**
	 * Where the static site lands, relative to `rootDir`. `null` with a build
	 * command: could not be told. Without one: the files are the site.
	 */
	outputDir: string | null;
	/** The site expects to be served under this path (`/docs/`). */
	basePath: string | null;
	packageManager: { name: 'npm' | 'pnpm' | 'yarn' | 'bun'; version: string | null } | null;
	/** Node major to use, among `nodeVersions`. */
	nodeVersion: number | null;
	/** What the commands need installed. */
	tools: Tool[];
	/** How to work on it, or try it, on one's own machine. `url` is `null` when it could not be told. */
	dev: { command: string; url: string | null } | null;
	tests: TestSuite[];
	/** The environment variables its example file lists. Values are never given. */
	env: EnvVariable[];
	/** What runs beside it, from the project's Docker Compose file. */
	services: Service[];
	/** Redirects and rewrites, in one syntax whatever the host. The first that fits wins. */
	redirects: Redirect[];
	/** Headers to add to the answers, in the same syntax. */
	headers: HeaderRule[];
	/** The hosting file (`netlify.toml`...) some values come from. */
	hostingFile: string | null;
	/**
	 * The file each value was read in, by its name here: `outputDir`,
	 * `buildCommand`... A value that is not listed is the usual one of the framework.
	 */
	sources: Partial<Record<keyof Detection, string>>;
	confidence: 'low' | 'medium' | 'high';
	/** `message` is in English, for the person who owns the project. */
	warnings: Warning[];
}

export interface Warning {
	code: WarningCode;
	message: string;
	/** What to change in the project to solve it. */
	fix: Fix | null;
}

export interface Fix {
	/** A command to run first. */
	command: string | null;
	/** The file to change, which may not exist yet. */
	file: string | null;
	/** What to have in that file: the setting, not the whole file. */
	code: string | null;
}

export interface TestSuite {
	/** Stable, for code: `vitest`, `playwright`... */
	id: string;
	/** For people: `Vitest`, `Playwright`... */
	name: string;
	/** `end-to-end`: in a browser, on the whole site. */
	kind: 'unit' | 'end-to-end';
	/** Runs every test once. */
	command: string;
	/** To run once before, such as the download of Playwright's browsers. */
	setupCommand: string | null;
}

/** A database, an API... that the project expects to find running. */
export interface Service {
	name: string;
	/** The Docker image, such as `postgres:18`. `null`: built by the project. */
	image: string | null;
	/** The port on the machine, when it has one that is known. */
	port: number | null;
	/** Starts it, from `rootDir`. */
	command: string;
	/** The Docker Compose file. */
	file: string;
}

/** Another answer for some addresses. */
export interface Redirect {
	/** `/old/*`, `/blog/:slug`: `*` is the whole end of the address, `:name` one part of it. */
	from: string;
	/** `/new/:splat`, where `:splat` is what `*` was, or another site. */
	to: string;
	/** 200 shows `to` without changing the address (a rewrite), 3xx sends there. */
	status: number;
	/** Even where the site has a file. Otherwise, the file wins. */
	force: boolean;
}

/** Headers of the answers for some addresses. */
export interface HeaderRule {
	/** `/assets/*`, `/*.js`: `*` is any text, `/` included. */
	path: string;
	values: Record<string, string>;
}

export interface EnvVariable {
	name: string;
	/** Without an example value, it has to be filled in. */
	hasExample: boolean;
	/** The example file. */
	file: string;
}

export interface CheckOptions {
	/** The path the site will be served under (`/docs/`), when it is not the top of a domain. */
	basePath?: string;
	/** Every path of the built folder: a file that is not known is a missing one. */
	paths?: Iterable<string>;
}

export type ProblemCode =
	/** There is no `index.html` at the top. */
	| 'no_index'
	/** The pages look for their files under another path than the site's. */
	| 'wrong_base_path'
	/** A script, a style, an image... that a page uses is not there. */
	| 'missing_file'
	/** The file is there with other capital letters, which count on a web server. */
	| 'wrong_case'
	/** A link to a page that is not there. */
	| 'broken_link'
	/** The site calls the machine it was built on. */
	| 'local_address'
	/** An `https://` page cannot use a file in `http://`. */
	| 'insecure_file'
	/** A key or a password that everyone can read. */
	| 'published_secret'
	/** A file that is never meant to be public, such as `.env`. */
	| 'private_file';

/** Something wrong with a site that is about to be published. */
export interface Problem {
	code: ProblemCode;
	/** `error`: visitors see something broken or private. `warning`: it may be meant. */
	severity: 'error' | 'warning';
	/** In English, for the person who owns the project. */
	message: string;
	/** Where it is, the first time. */
	file: string | null;
	line: number | null;
	/** The address that is wrong, or the start of the secret. */
	target: string | null;
	/** How many files have it. */
	files: number;
}

/** Contents by path, relative to the top of the project. */
export type Files = Record<string, string> | Map<string, string>;

export interface FileRequest {
	path: string;
	/** Reading only the first bytes is fine for a longer file. */
	maxBytes: number;
}

export interface Detector {
	detect(files: Files, options?: DetectOptions): Detection | null;
	detectAll(files: Files, options?: DetectOptions): Detection[];
	filesToRead(paths: Iterable<string>, options?: Options): FileRequest[];
	check(files: Files, options?: CheckOptions): Problem[];
	filesToCheck(paths: Iterable<string>): FileRequest[];
}

/** For runtimes that only accept compiled modules, such as Cloudflare Workers. */
export function createDetector(module: WebAssembly.Module): Promise<Detector>;
