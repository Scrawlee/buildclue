import type { Detection, Options } from './index.js';

export * from './index.js';

/** The site of a folder of the disk. */
export function detectDirectory(folder: string, options?: Options): Promise<Detection | null>;

/** Every site of a folder of the disk, the most likely first. */
export function detectAllInDirectory(folder: string, options?: Options): Promise<Detection[]>;
