import { isNumber } from './is'

export const isDev = import.meta.env.DEV

// Server prefix
export const apiUrlPrefix: string = import.meta.env.API_URL_PREFIX

/**
 * @description Byte conversion with specified unit
 * @param bytes Number of bytes
 * @param isUnit Whether to display unit
 * @param fixed Decimal point position
 * @param endUnit End unit
 * @returns Formatted string with unit
 */
export const getByteUnit = (
	bytes: number = 0,
	isUnit: boolean = true,
	fixed: number = 2,
	endUnit: string = ''
): string => {
	if (!isNumber(bytes)) {
		bytes = Number(bytes)
		if (isNaN(bytes)) return ''
	}

	const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB', 'EB', 'ZB', 'YB', 'BB', 'NB', 'DB']
	const base = 1024
	let value = bytes

	for (let i = 0; i < units.length; i++) {
		const unit = units[i]
		const formattedValue = fixed === 0 ? Math.round(value).toString() : value.toFixed(fixed)

		if (endUnit && unit === endUnit.trim()) {
			return isUnit ? `${formattedValue} ${unit}` : formattedValue
		}

		if (value < base) {
			return isUnit ? `${formattedValue} ${unit}` : formattedValue
		}

		value /= base
	}

	return '--'
}

/**
 * @description Validate a URL
 */
export function isUrl(url: string): boolean {
	const urlRegex =
		/^(https?:\/\/)?((([a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?\.)+[a-zA-Z]{2,})|((\d{1,3}\.){3}\d{1,3}))(:\d{1,5})?(\/.*)?$/
	return urlRegex.test(url)
}

/**
 * @description Generate a random password that contains lowercase letters, uppercase letters and numbers
 * @param len Password length, default is 8
 */
export function getRandomPassword(len = 16) {
	// Ensure the password length is at least 3 to include all required character types
	len = Math.max(len, 3)

	const lowerChars = 'abcdefghijklmnopqrstuvwxyz'
	const upperChars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'
	const numbers = '0123456789'
	const allChars = lowerChars + upperChars + numbers

	// These are mailbox passwords: Math.random() could be predicted
	const randomInt = (max: number) => crypto.getRandomValues(new Uint32Array(1))[0] % max
	const pick = (chars: string) => chars[randomInt(chars.length)]

	const pwd = [pick(lowerChars), pick(upperChars), pick(numbers)]
	while (pwd.length < len) {
		pwd.push(pick(allChars))
	}

	// Shuffle, so the required characters are not always first
	for (let i = pwd.length - 1; i > 0; i--) {
		const j = randomInt(i + 1)
		;[pwd[i], pwd[j]] = [pwd[j], pwd[i]]
	}
	return pwd.join('')
}
