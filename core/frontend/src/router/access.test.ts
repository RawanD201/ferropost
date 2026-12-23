import { describe, expect, it } from 'vitest'
import { canOpen, canOpenSection, nearestPage } from './access'

const pages = ['/overview', '/domain', '/settings/bcc', '/settings/send-queue']

describe('page access', () => {
	it('opens a page and what is below it', () => {
		expect(canOpen(pages, '/domain')).toBe(true)
		expect(canOpen(pages, '/domain/edit')).toBe(true)
		expect(canOpen(pages, '/domains')).toBe(false)
		expect(canOpen(pages, '/settings/common')).toBe(false)
		expect(canOpen(['/'], '/settings/common')).toBe(true)
	})

	it('leads to an allowed page of the same section first', () => {
		expect(nearestPage(pages, '/settings/common')).toBe('/settings/bcc')
		expect(nearestPage(pages, '/market/task')).toBe('/overview')
	})

	it('keeps a menu entry with one open page', () => {
		expect(canOpenSection(pages, '/settings')).toBe(true)
		expect(canOpenSection(pages, '/market')).toBe(false)
	})
})
