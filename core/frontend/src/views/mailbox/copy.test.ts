import { describe, expect, it } from 'vitest'
import { isRunning, usualPort } from './copy'
import type { MailCopy } from './interface'

describe('copying old mail', () => {
	it('runs until it ended', () => {
		const copy = (state: MailCopy['state']) => ({ state }) as MailCopy
		expect(isRunning(null)).toBe(false)
		expect(isRunning(copy('waiting'))).toBe(true)
		expect(isRunning(copy('running'))).toBe(true)
		expect(isRunning(copy('done'))).toBe(false)
		expect(isRunning(copy('interrupted'))).toBe(false)
	})

	it('knows the ports', () => {
		expect(usualPort('tls')).toBe(993)
		expect(usualPort('starttls')).toBe(143)
	})
})
