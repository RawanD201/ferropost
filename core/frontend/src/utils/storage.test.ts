import { describe, it, expect, beforeEach } from 'vitest'

// storage.ts imports isObject from ./is, which is fine (no env issues)
import {
  getLocalStorage,
  setLocalStorage,
} from './storage'

describe('localStorage helpers', () => {
  beforeEach(() => {
    localStorage.clear()
  })

  describe('getLocalStorage', () => {
    it('returns default value when key does not exist', () => {
      expect(getLocalStorage('missing', 'default')).toBe('default')
    })

    it('returns stored string value', () => {
      localStorage.setItem('key', 'value')
      expect(getLocalStorage('key')).toBe('value')
    })

    it('returns empty string as default when no defaultVal provided', () => {
      expect(getLocalStorage('missing')).toBe('')
    })

    it('parses JSON when defaultVal is an object', () => {
      const obj = { a: 1, b: 'two' }
      localStorage.setItem('obj', JSON.stringify(obj))
      expect(getLocalStorage('obj', {})).toEqual(obj)
    })

    it('returns default on JSON parse error for object default', () => {
      localStorage.setItem('bad', 'not-json')
      const def = { fallback: true }
      expect(getLocalStorage('bad', def)).toEqual(def)
    })

    it('returns null default when key missing and default is null-like', () => {
      expect(getLocalStorage('missing', 'fallback')).toBe('fallback')
    })
  })

  describe('setLocalStorage', () => {
    it('stores string values', () => {
      setLocalStorage('key', 'value')
      expect(localStorage.getItem('key')).toBe('value')
    })

    it('stores number values as strings', () => {
      setLocalStorage('num', 42)
      expect(localStorage.getItem('num')).toBe('42')
    })

    it('stores objects as JSON', () => {
      const obj = { a: 1 }
      setLocalStorage('obj', obj)
      expect(localStorage.getItem('obj')).toBe(JSON.stringify(obj))
    })

    it('stores boolean as string', () => {
      setLocalStorage('bool', true)
      expect(localStorage.getItem('bool')).toBe('true')
    })
  })
})
