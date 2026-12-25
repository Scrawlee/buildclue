import type { CheckOptions, Detection, Options, Problem } from './index.js';

export * from './index.js';

/** The site of a folder of the disk. */
export function detectDirectory(folder: string, options?: Options): Promise<Detection | null>;

/** Every site of a folder of the disk, the most likely first. */
export function detectAllInDirectory(folder: string, options?: Options): Promise<Detection[]>;

/** What is wrong with the folder a build made, errors first. */
export function checkDirectory(
	folder: string,
	options?: Pick<CheckOptions, 'basePath'>,
): Promise<Problem[]>;
