import { afterEach, expect, it } from 'vitest'
import { closeConsole, openConsole, press, sent, serve, settle, shown, signIn } from '@/test/console'

const picture = (image_id: string, image_url: string, alt_text = '') => ({
	image_id,
	image_url,
	alt_text,
	filename: '',
	image_tag: '',
	size: '',
	update_time: 0,
})

afterEach(closeConsole)

it('shows the pictures AskAI found, and removes one', async () => {
	let pictures = [
		picture('1', 'https://northwind.test/img/beans.jpg?v=2', 'Roasted beans'),
		picture('2', 'https://northwind.test/img/shop.jpg?v=2'),
		picture('3', 'https://mail.northwind.test/media/3.png', 'Summer banner'),
	]
	const requests = serve({
		'GET /account/me': { username: 'admin', role: 'admin', pages: ['/domain'] },
		'GET /domains/list': { list: [{ domain: 'northwind.test', a_record: 'mail.northwind.test' }] },
		'POST /askai/supplier/status': { is_configured: true },
		'POST /askai/project/get_project_status': { status: true, create_status: true },
		'POST /askai/project/get_base_info': { project_name: 'Northwind', knowledge_base: [] },
		'POST /askai/project/get_images': () => pictures,
		'POST /askai/project/remove_image': ({ image_id }: { image_id?: unknown }) => {
			pictures = pictures.filter(one => one.image_id !== image_id)
			return null
		},
	})
	signIn()
	await openConsole('/domain/edit-domain/northwind.test')
	const tab = [...document.querySelectorAll<HTMLElement>('.n-tabs-tab')].find(
		({ textContent }) => textContent?.trim() === 'Brand'
	)
	tab?.click()
	await settle()
	expect(shown()).toContain('Roasted beans')
	expect(shown(), 'the name of the file, without a text').toContain('shop.jpg')

	await press('Remove shop.jpg')
	expect(shown()).toContain('Delete shop.jpg? The AI can no longer use it.')
	await press('Delete')
	expect(sent(requests, 'POST /askai/project/remove_image')).toEqual([
		{ domain: 'northwind.test', image_id: '2' },
	])
	expect(shown()).not.toContain('shop.jpg')
	expect(shown()).toContain('Roasted beans')

	await press('Remove Summer banner')
	expect(shown(), 'its file goes, too').toContain('also those already sent')
})
