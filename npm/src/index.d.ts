import type { DetectOptions, Detection, FileRequest, Files, Options } from './core.js';

export type * from './core.js';

/** The site of a project, or `null` when nothing looks like one. */
export function detect(files: Files, options?: DetectOptions): Promise<Detection | null>;

/** Every site of a repository, the most likely first. */
export function detectAll(files: Files, options?: DetectOptions): Promise<Detection[]>;

/** Which files `detect` needs the contents of. */
export function filesToRead(paths: Iterable<string>, options?: Options): Promise<FileRequest[]>;
