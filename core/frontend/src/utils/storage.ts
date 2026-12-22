import { isObject } from './is'

/**
 * Get data from localStorage
 * @param key Key name
 * @param defaultVal Default value
 * @returns Stored value or default value
 */
export const getLocalStorage = <T = string>(key: string, defaultVal: T = '' as T): T => {
	try {
		const val = localStorage.getItem(key)
		if (val === null) return defaultVal

		if (isObject<T>(defaultVal)) {
			return JSON.parse(val) as T
		}
		return val as T
	} catch {
		// console.error(`Failed to get localStorage item: ${key}`, error)
		return defaultVal
	}
}

/**
 * Store data in localStorage
 * @param key Key name
 * @param value Value to store
 */
export const setLocalStorage = <T>(key: string, value: T): void => {
	const val = isObject(value) ? JSON.stringify(value) : String(value)
	localStorage.setItem(key, val)
}
