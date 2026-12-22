import { loadEnv } from '@rsbuild/core'

/**
 * @description Read a variable from the .env files
 */
export function getEnv(key: string): string | undefined {
	const { parsed } = loadEnv()
	return parsed[key]
}
