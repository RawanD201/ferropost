import axios, { AxiosRequestConfig } from 'axios'
import i18n from '@/i18n'
import router from '@/router'
import { useUserStore } from '@/store'
import { apiUrlPrefix, isObject, Message } from '@/utils'

interface FetchOptions {
	prefix: string
	loading: string
	loadFn?: () => void
	/** The answer is text, given to the caller as it is; an error is still handled here */
	cancelResInterceptor?: boolean
	successMessage?: boolean
	/** Asked in the background: nobody waits for it, so only a lost sign-in is told */
	quiet?: boolean
}

const instance = axios.create({
	baseURL: apiUrlPrefix,
	timeout: 600000,
	headers: {
		'Content-Type': 'application/json',
	},
	fetchOptions: {
		prefix: '/api',
		successMessage: false,
	},
})

const whitePathList = ['/login', '/login/two_step']

// Running requests
const controllerStore = new Map<string, AbortController>()

const generateReqKey = (config: AxiosRequestConfig): string => {
	const { method, url, params, data } = config
	return `${method}-${url}-${JSON.stringify(params)}-${JSON.stringify(data)}`
}

const addController = (config: AxiosRequestConfig): void => {
	const key = generateReqKey(config)

	// The same request again: the one before is dropped
	if (controllerStore.has(key)) {
		controllerStore.get(key)?.abort()
		controllerStore.delete(key)
	}

	const controller = new AbortController()
	config.signal = controller.signal
	controllerStore.set(key, controller)
}

const removeController = (config: AxiosRequestConfig): void => {
	const key = generateReqKey(config)
	if (controllerStore.has(key)) {
		controllerStore.delete(key)
	}
}

// The token
instance.interceptors.request.use(config => {
	const { headers, url, fetchOptions } = config
	// What runs in the background belongs to no page and goes on when one is left
	if (!(isObject<FetchOptions>(fetchOptions) && fetchOptions.quiet)) addController(config)
	if (!whitePathList.includes(url || '')) {
		const userStore = useUserStore()
		headers.Authorization = `Bearer ${userStore.login.token}`
	}
	return config
})

// The prefix
instance.interceptors.request.use(config => {
	const { fetchOptions } = config
	if (isObject<FetchOptions>(fetchOptions)) {
		config.url = `${fetchOptions.prefix}` + config.url
	}
	return config
})

// The message while it runs
instance.interceptors.request.use(config => {
	const { fetchOptions } = config
	if (isObject<FetchOptions>(fetchOptions) && fetchOptions.loading) {
		const { close } = Message.loading(fetchOptions.loading)
		fetchOptions.loadFn = close
	}
	return config
})

// One message for all requests that fail together
const showFailure = (status?: number) => {
	const { t } = i18n.global
	const text = status ? t('common.request.failed', { status }) : t('common.request.unreachable')
	Message.error(text, { id: 'request-failed', close: true })
}

/**
 * @description The body of an answer. A request for a file or for text gets the
 * server's errors in that form too, so they are read as JSON here.
 */
const readBody = async (body: unknown) => {
	let text = ''
	if (body instanceof Blob && body.type.includes('application/json')) {
		text = await body.text()
	} else if (typeof body === 'string' && body.startsWith('{')) {
		text = body
	}
	if (!text) return body
	try {
		return JSON.parse(text)
	} catch {
		return body
	}
}

// What the answer means
instance.interceptors.response.use(
	async response => {
		removeController(response.config)

		const fetchOptions = response.config.fetchOptions as FetchOptions | undefined
		response.data = await readBody(response.data)
		const { code, data, msg, success } = response.data || {}

		if (fetchOptions?.cancelResInterceptor && success !== false) {
			return Promise.resolve(response.data)
		}

		if (fetchOptions?.loadFn) {
			fetchOptions.loadFn()
		}

		if (response.data?.type === 'application/octet-stream') {
			const url = window.URL.createObjectURL(new Blob([response.data]))
			const link = document.createElement('a')
			link.href = url
			const disposition = response.headers['content-disposition']
			const filename = disposition
				? decodeURIComponent(disposition.split('filename=')[1])
				: 'downloaded_file'
			link.setAttribute('download', filename)
			document.body.appendChild(link)
			link.click()
			document.body.removeChild(link)
			window.URL.revokeObjectURL(url)
			return Promise.resolve(data)
		}

		if (code === 0 && success) {
			if (fetchOptions?.successMessage) {
				Message.success(msg)
			}
			return Promise.resolve(data)
		}
		if (!success && msg && !(fetchOptions?.quiet && code !== 401)) {
			Message.error(msg, {
				close: true,
			})
		}
		if (code === 401) {
			const userStore = useUserStore()
			userStore.resetLoginInfo()
			router.push('/login')
		}
		return Promise.reject(response.data)
	},
	error => {
		// No answer reaches the handler above, so close the loading message here
		error.config?.fetchOptions?.loadFn?.()
		if (!axios.isCancel(error)) {
			removeController(error.config || {})
			// The browser drops running requests when the page is left
			const isQuiet = error.config?.fetchOptions?.quiet
			if (error.message !== 'Request aborted' && !isQuiet) showFailure(error.response?.status)
		}
		return Promise.reject(error)
	}
)

/** Drops what the page before still asks for */
const clearPendingRequests = (): void => {
	controllerStore.forEach((controller, key) => {
		controller.abort()
		controllerStore.delete(key)
	})
}

export { instance, clearPendingRequests }
