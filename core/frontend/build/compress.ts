import { readdir, readFile, writeFile } from 'node:fs/promises'
import { extname, join } from 'node:path'
import { promisify } from 'node:util'
import { brotliCompress, constants } from 'node:zlib'
import type { RsbuildPlugin } from '@rsbuild/core'

const compress = promisify(brotliCompress)

/** Pictures and fonts are compressed already */
const TEXT = new Set(['.css', '.html', '.js', '.json', '.svg', '.txt'])

/** What fits into one packet gains nothing */
const SMALL = 1400

/** Writes `<file>.br` next to every larger text file of a folder */
export const compressFolder = async (folder: string) => {
	const files = await readdir(folder, { recursive: true, withFileTypes: true })
	await Promise.all(
		files
			.filter(file => file.isFile() && TEXT.has(extname(file.name)))
			.map(async file => {
				const path = join(file.parentPath, file.name)
				const content = await readFile(path)
				if (content.length <= SMALL) return
				const packed = await compress(content, {
					params: {
						[constants.BROTLI_PARAM_QUALITY]: constants.BROTLI_MAX_QUALITY,
						[constants.BROTLI_PARAM_SIZE_HINT]: content.length,
					},
				})
				if (packed.length < content.length) await writeFile(`${path}.br`, packed)
			})
	)
}

/**
 * The core sends `<file>.br` in place of the file to a browser that takes it
 * (`core-rs/crates/api/src/static_files.rs`)
 */
export const pluginCompress = (): RsbuildPlugin => ({
	name: 'ferropost:compress',
	apply: 'build',
	setup(api) {
		api.onAfterBuild(() => compressFolder(api.context.distPath))
	},
})
