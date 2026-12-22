import { describe, expect, it } from 'vitest'
import { sanitizeContent } from './sanitize'

describe('sanitizeContent', () => {
	it('keeps the formatting the editor writes', () => {
		const html =
			'<p style="margin: 0;">Hi <strong>{{ .Subscriber.name }}</strong><br><a href="https://x.test/?a=1" target="_blank">link</a></p>'
		expect(sanitizeContent(html)).toBe(html)
		expect(sanitizeContent('Button Text')).toBe('Button Text')
		expect(sanitizeContent('<a href="{{ UnsubscribeURL . }}">x</a>')).toContain('UnsubscribeURL')
	})

	it('removes scripts, event handlers and active elements', () => {
		const html = sanitizeContent(
			'<p onclick="x()">a</p><img src="x" onerror="x()"><script>x()</script><iframe srcdoc="x"></iframe><svg onload="x()"></svg>'
		)
		expect(html).toBe('<p>a</p><img src="x">')
	})

	it('removes links that run code', () => {
		for (const href of ['javascript:x()', ' java\tscript:x()', 'JAVASCRIPT:x()', 'data:text/html,x']) {
			const link = document.createElement('a')
			link.setAttribute('href', href)
			expect(sanitizeContent(link.outerHTML)).toBe('<a></a>')
		}
	})
})
