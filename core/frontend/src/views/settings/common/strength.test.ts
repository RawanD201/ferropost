import { describe, it, expect } from 'vitest'
import { passwordLevel } from './strength'

describe('passwordLevel', () => {
	it.each([
		['abc', 'weak'],
		['abcdefgh', 'weak'],
		['Abcdefgh1', 'medium'],
		['Abcdefgh1!', 'strong'],
	])('%s is %s', (password, level) => {
		expect(passwordLevel(password)).toBe(level)
	})
})
