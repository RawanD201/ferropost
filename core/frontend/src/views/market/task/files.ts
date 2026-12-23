import type { TaskFile } from './interface'

/** Limits of the server */
export const MAX_FILES = 10
export const MAX_FILES_SIZE = 5 * 1024 * 1024

export const filesSize = (files: TaskFile[]) => files.reduce((sum, file) => sum + file.size, 0)

/** The list with more files, or which limit they break */
export const addFiles = (files: TaskFile[], more: TaskFile[]): TaskFile[] | 'count' | 'size' => {
	const all = [...files, ...more]
	if (all.length > MAX_FILES) return 'count'
	return filesSize(all) > MAX_FILES_SIZE ? 'size' : all
}

/** What the server needs: the `id` of a file it has, or a new one's content */
export const fileParams = (files: TaskFile[]) =>
	files.map(({ id, filename, content }) => (id ? { id } : { filename, content }))

export const readFile = (file: File): Promise<TaskFile> =>
	new Promise((resolve, reject) => {
		const reader = new FileReader()
		reader.onload = () => {
			// data:<type>;base64,<content>
			const content = String(reader.result).split(',')[1] || ''
			resolve({ filename: file.name, size: file.size, content })
		}
		reader.onerror = () => reject(reader.error)
		reader.readAsDataURL(file)
	})
