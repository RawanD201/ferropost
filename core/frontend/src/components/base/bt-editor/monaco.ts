/**
 * The code editor with the two languages the console edits: HTML (with the CSS
 * and scripts inside it) and INI for the mail services' settings. Load it with
 * `import()`: it is large, and few pages need it.
 */
import 'monaco-editor/features/register.all.js'
import 'monaco-editor/languages/definitions/css/register.js'
import 'monaco-editor/languages/definitions/html/register.js'
import 'monaco-editor/languages/definitions/ini/register.js'
import 'monaco-editor/languages/definitions/javascript/register.js'
import 'monaco-editor/languages/features/html/register.js'

self.MonacoEnvironment = {
	getWorker: (_id, label) =>
		label === 'html'
			? new Worker(new URL('monaco-editor/language/html/html.worker.js', import.meta.url))
			: new Worker(new URL('monaco-editor/editor/editor.worker.js', import.meta.url)),
}

export * from 'monaco-editor/editor/editor.api.js'
