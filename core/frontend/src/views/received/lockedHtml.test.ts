import { expect, it } from 'vitest'
import { lockedHtml } from './lockedHtml'

it('puts the policy before anything of the mail', () => {
	const page = lockedHtml('<html><head><base href="https://evil.test"></head>Hi</html>')
	expect(page.startsWith('<meta http-equiv="Content-Security-Policy"')).toBe(true)
	expect(page).toContain("default-src 'none'")
	expect(page.indexOf('<base target')).toBeLessThan(page.indexOf('evil.test'))
	expect(page.endsWith('Hi</html>')).toBe(true)
})
