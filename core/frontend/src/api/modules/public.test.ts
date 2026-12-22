import { describe, it, expect, vi, beforeEach } from 'vitest'

const mockGet = vi.fn()
const mockPost = vi.fn()

vi.mock('@/api', () => ({
  instance: {
    get: (...args: any[]) => mockGet(...args),
    post: (...args: any[]) => mockPost(...args),
  },
}))

import { getLanguages, setLanguage } from './public'

describe('public API', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('getLanguages calls GET /languages/get', () => {
    getLanguages()
    expect(mockGet).toHaveBeenCalledWith('/languages/get')
  })

  it('setLanguage calls POST /languages/set', () => {
    setLanguage({ language: 'zh' })
    expect(mockPost).toHaveBeenCalledWith('/languages/set', { language: 'zh' }, expect.objectContaining({
      fetchOptions: expect.objectContaining({ successMessage: true }),
    }))
  })
})
