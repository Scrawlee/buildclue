import type {
	CheckOptions,
	DetectOptions,
	Detection,
	FileRequest,
	Files,
	Options,
	Problem,
} from './core.js';

export type * from './core.js';

/** The site of a project, or `null` when nothing looks like one. */
export function detect(files: Files, options?: DetectOptions): Promise<Detection | null>;

/** Every site of a repository, the most likely first. */
export function detectAll(files: Files, options?: DetectOptions): Promise<Detection[]>;

/** Which files `detect` needs the contents of. */
export function filesToRead(paths: Iterable<string>, options?: Options): Promise<FileRequest[]>;

/** What is wrong with a built site, errors first. */
export function check(files: Files, options?: CheckOptions): Promise<Problem[]>;

/** Which files `check` needs the contents of. */
export function filesToCheck(paths: Iterable<string>): Promise<FileRequest[]>;
