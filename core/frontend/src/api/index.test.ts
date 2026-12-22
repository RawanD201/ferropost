import { describe, it, expect, vi, beforeEach } from 'vitest'

// Mock all external dependencies before importing
vi.mock('@/router', () => ({
  default: { push: vi.fn() },
}))

vi.mock('@/store', () => ({
  useUserStore: vi.fn(() => ({
    login: { token: 'test-token' },
    resetLoginInfo: vi.fn(),
  })),
}))

vi.mock('@/utils', () => ({
  apiUrlPrefix: '/test-prefix',
  isObject: (val: unknown) => val !== null && typeof val === 'object' && !Array.isArray(val),
  Message: {
    error: vi.fn(),
    success: vi.fn(),
    loading: vi.fn(() => ({ close: vi.fn() })),
  },
}))

import { AxiosError } from 'axios'
import router from '@/router'
import { Message } from '@/utils'
import { instance, clearPendingRequests } from './index'

// Answers every request with this body, as the browser would hand it over
const answerWith = (data: unknown) => {
  instance.defaults.adapter = async config => ({
    data,
    status: 200,
    statusText: 'OK',
    headers: {},
    config,
  })
}

const expired = JSON.stringify({ success: false, code: 401, msg: 'Sign in again', data: null })

describe('errors', () => {
  beforeEach(() => vi.clearAllMocks())

  it('reads the error of a download', async () => {
    answerWith(new Blob([expired], { type: 'application/json' }))
    await expect(
      instance.post('/mailbox/export', {}, { responseType: 'blob' })
    ).rejects.toMatchObject({ code: 401 })
    expect(Message.error).toHaveBeenCalledWith('Sign in again', { close: true })
    expect(router.push).toHaveBeenCalledWith('/login')
  })

  it('reads the error of a text answer and passes other text on', async () => {
    const options = { fetchOptions: { cancelResInterceptor: true }, responseType: 'text' as const }
    answerWith(expired)
    await expect(instance.post('/askai/chat/chat', {}, options)).rejects.toMatchObject({ code: 401 })
    expect(Message.error).toHaveBeenCalledOnce()

    answerWith('data: {"content":"a"}\n')
    await expect(instance.post('/askai/chat/chat', {}, options)).resolves.toBe(
      'data: {"content":"a"}\n'
    )
  })

  it('says when the server cannot be reached', async () => {
    instance.defaults.adapter = async config => {
      throw new AxiosError('Network Error', AxiosError.ERR_NETWORK, config)
    }
    await expect(instance.get('/overview')).rejects.toThrow('Network Error')
    expect(Message.error).toHaveBeenCalledWith(
      expect.stringContaining('cannot be reached'),
      expect.objectContaining({ id: 'request-failed' })
    )
  })
})

describe('API instance', () => {
  it('is an axios instance with expected defaults', () => {
    expect(instance.defaults.timeout).toBe(600000)
    expect(instance.defaults.headers['Content-Type']).toBe('application/json')
  })

  it('has request interceptors registered', () => {
    // Axios stores interceptors internally
    const reqInterceptors = (instance.interceptors.request as any).handlers
    expect(reqInterceptors.length).toBeGreaterThanOrEqual(3)
  })

  it('has response interceptors registered', () => {
    const resInterceptors = (instance.interceptors.response as any).handlers
    expect(resInterceptors.length).toBeGreaterThanOrEqual(1)
  })
})

describe('clearPendingRequests', () => {
  it('is a function', () => {
    expect(typeof clearPendingRequests).toBe('function')
  })

  it('does not throw when called with no pending requests', () => {
    expect(() => clearPendingRequests()).not.toThrow()
  })
})
