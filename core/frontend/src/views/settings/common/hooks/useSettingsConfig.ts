import { isObject } from '@/utils'
import { getSystemConfig } from '@/api/modules/settings/common'
import type { SystemInfo } from '../types/base'

// Shared by the page and its parts. The parts are only shown once it is loaded.
const config = ref({} as SystemInfo)

const loading = ref(false)

const loaded = ref(false)

const loadConfig = async () => {
	loading.value = true
	try {
		const res = await getSystemConfig()
		if (isObject<SystemInfo>(res)) {
			config.value = res
			loaded.value = true
		}
	} catch {
		// The request layer has shown the message
	} finally {
		loading.value = false
	}
}

export const useSettingsConfig = () => ({ config, loading, loaded, loadConfig })
