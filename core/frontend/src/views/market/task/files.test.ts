import { describe, expect, it } from 'vitest'
import { MAX_FILES_SIZE, addFiles, fileParams, readFile } from './files'

describe('campaign files', () => {
	const kept = { id: 7, filename: 'offer.pdf', size: 3 }

	it('keeps the limits of the server', () => {
		const one = { filename: 'a', size: 1, content: 'QQ==' }
		expect(addFiles([kept], [one])).toEqual([kept, one])
		expect(addFiles([kept], Array(10).fill(one))).toBe('count')
		expect(addFiles([kept], [{ ...one, size: MAX_FILES_SIZE }])).toBe('size')
	})

	it('sends a stored file by its id and a new one with its content', async () => {
		const file = await readFile(new File(['PDF'], 'new.pdf'))
		expect(file).toEqual({ filename: 'new.pdf', size: 3, content: 'UERG' })
		expect(fileParams([kept, file])).toEqual([{ id: 7 }, { filename: 'new.pdf', content: 'UERG' }])
	})
})
