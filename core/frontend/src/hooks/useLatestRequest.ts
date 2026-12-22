/**
 * @description Tells an answer that is still wanted from one a newer request replaced.
 * Call the returned function when a request starts; what it returns says whether
 * that request is still the latest one.
 */
export const useLatestRequest = () => {
	let latest = 0
	return () => {
		const request = ++latest
		return () => request === latest
	}
}
