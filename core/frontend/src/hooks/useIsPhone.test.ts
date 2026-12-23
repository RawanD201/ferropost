import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { PHONE_WIDTH } from './useIsPhone'

describe('useIsPhone', () => {
	it('uses the same width as the shared styles', () => {
		const styles = readFileSync('src/styles/phone.scss', 'utf8')
		expect(styles).toContain(`@media (max-width: ${PHONE_WIDTH}px)`)
	})
})
