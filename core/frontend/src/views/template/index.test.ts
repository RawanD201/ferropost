import { afterEach, describe, expect, it, vi } from 'vitest'
import {
	attach,
	chooseEntry,
	closeConsole,
	fill,
	openConsole,
	path,
	press,
	pressIn,
	refuse,
	sent,
	serve,
	shown,
	signIn,
	type,
} from '@/test/console'

// The code editor needs a real browser: here it is a plain field
vi.mock('@/components/base/bt-editor/monaco', () => ({
	KeyCode: {},
	KeyMod: {},
	editor: {
		setTheme: () => {},
		create: (container: HTMLElement, { value }: { value: string }) => {
			const area = document.createElement('textarea')
			area.setAttribute('aria-label', 'HTML')
			area.value = value
			container.append(area)
			return {
				addCommand: () => {},
				dispose: () => area.remove(),
				getValue: () => area.value,
				setValue: (text: string) => (area.value = text),
				onDidChangeModelContent: (changed: () => void) => area.addEventListener('input', changed),
			}
		},
	},
}))

const winter = {
	id: 4,
	temp_name: 'Winter',
	add_type: 0,
	html_content: '<p>Snow</p>',
	drag_data: '',
	chat_id: '',
	create_time: 1_800_000_000,
}
const written = { ...winter, id: 6, temp_name: 'Written by a model', add_type: 2, chat_id: 'c1' }

const openTemplates = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'writer', role: 'marketing', pages: ['/'] },
		'GET /email_template/list': { total: 2, list: [winter, written] },
		'POST /askai/supplier/status': { is_configured: false },
		'GET /domains/list': { total: 0, list: [] },
		...answers,
	})
	signIn()
	await openConsole('/template')
	return requests
}

const lists = (requests: Parameters<typeof sent>[0]) => sent(requests, 'GET /email_template/list').length

afterEach(closeConsole)

describe('templates', () => {
	it('are written as HTML', async () => {
		const requests = await openTemplates({ 'POST /email_template/create': { id: 9 } })
		await press('Add template')
		await press('HTMLWrite the HTML yourself or upload a file.')
		await press('Create')
		await type('HTML', '<p>Hello</p>')
		await press('Save')
		expect(shown()).toContain('Enter a name for the template')
		expect(sent(requests, 'POST /email_template/create')).toEqual([])

		await type('Name', 'Spring')
		await press('Save')
		expect(sent(requests, 'POST /email_template/create')).toEqual([
			{ temp_name: 'Spring', add_type: 0, html_content: '<p>Hello</p>', drag_data: '' },
		])
		expect(shown()).not.toContain('New template')
		expect(lists(requests)).toBe(2)
	})

	it('are built from blocks', async () => {
		const requests = await openTemplates({ 'POST /email_template/create': { id: 9 } })
		await press('Add template')
		await press('Create')
		await type('Name', 'Spring')
		await press('Page')
		await fill(document.querySelector('.config-tabs .n-input-number input')!, '777')
		await press('Save')
		const [template] = sent(requests, 'POST /email_template/create')
		expect(template).toMatchObject({ temp_name: 'Spring', add_type: 1 })
		// A new one starts with a way to unsubscribe
		expect(template.html_content).toContain('{{ UnsubscribeURL . }}')
		expect(template.drag_data).toContain('UnsubscribeURL')
		// The last change is not lost, however fast it is saved
		expect(template.drag_data).toContain('777px')
	})

	it('need a domain and a model before an AI writes them', async () => {
		await openTemplates()
		await press('Add template')
		await press('AIDescribe the mail in a chat and let an AI model write it.')
		expect(shown()).toContain('You need a sending domain first')
		await press('Create')
		expect(shown()).toContain('You need a sending domain first')
	})

	it('are changed', async () => {
		const requests = await openTemplates({ 'POST /email_template/update': null })
		await press('Winter')
		await type('HTML', '<p>Ice</p>')
		await press('Save')
		expect(sent(requests, 'POST /email_template/update')).toEqual([
			{ id: 4, temp_name: 'Winter', add_type: 0, html_content: '<p>Ice</p>', drag_data: '' },
		])
	})

	it('take the HTML of a file', async () => {
		const requests = await openTemplates({ 'POST /email_template/update': null })
		await press('Winter')
		await attach([new File(['<p>Rain</p>'], 'rain.html', { type: 'text/html' })])
		await press('Save')
		expect(sent(requests, 'POST /email_template/update')[0].html_content).toBe('<p>Rain</p>')
	})

	it('stay open when the server refuses the change', async () => {
		await openTemplates({ 'POST /email_template/update': refuse(400, 'This name is taken') })
		await press('Winter')
		await press('Save')
		expect(shown()).toContain('This name is taken')
		expect(shown()).toContain('Edit template')
	})

	it('get another name in the table, and keep the rest', async () => {
		const requests = await openTemplates({ 'POST /email_template/update': null })
		await pressIn('Winter', 'Rename')
		await fill(document.querySelector('.name-edit input')!, ' December ')
		await press('Save')
		expect(sent(requests, 'POST /email_template/update')).toEqual([{ id: 4, temp_name: 'December' }])
		expect(shown()).toContain('December')
		expect(shown()).not.toContain('Winter')
	})

	it('are copied', async () => {
		const requests = await openTemplates({ 'POST /email_template/copy': null })
		await pressIn('Winter', 'More')
		await chooseEntry('Duplicate')
		expect(sent(requests, 'POST /email_template/copy')).toEqual([{ id: 4 }])
		expect(lists(requests)).toBe(2)
	})

	it('are deleted after a question', async () => {
		const requests = await openTemplates({ 'POST /email_template/delete': null })
		await pressIn('Winter', 'More')
		await chooseEntry('Delete')
		expect(shown()).toContain('Delete the template Winter?')
		expect(sent(requests, 'POST /email_template/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /email_template/delete')).toEqual([{ id: 4 }])
		expect(lists(requests)).toBe(2)
	})

	it('open in their chat when an AI wrote them', async () => {
		await openTemplates({
			'GET /askai/chat/info': {},
			'GET /askai/supplier/model_list': [],
		})
		await press('Written by a model')
		expect(path()).toBe('/template/ai-template/c1')
	})
})
