<template>
	<setting-row
		:title="t('settings.common.cloudflare.title')"
		:help="t('settings.common.cloudflare.help')">
		<div v-if="account?.connected" class="connected">
			<div class="min-w-0">
				<div v-if="account.error" class="text-error">{{ account.error }}</div>
				<template v-else>
					<div class="flex items-center gap-8px">
						<i class="i-lucide-circle-check text-success"></i>
						{{ t('settings.common.cloudflare.connected') }}
					</div>
					<div class="hint">{{ account.zones.map(zone => zone.name).join(', ') }}</div>
				</template>
			</div>
			<n-button @click="handleDisconnect">
				{{ t('settings.common.cloudflare.disconnect') }}
			</n-button>
		</div>

		<form v-else-if="account" @submit.prevent="handleConnect">
			<div class="flex gap-8px">
				<n-input
					v-model:value="token"
					type="password"
					show-password-on="click"
					:placeholder="t('settings.common.cloudflare.token')"
					:input-props="{
						autocomplete: 'off',
						spellcheck: false,
						'aria-label': t('settings.common.cloudflare.token'),
					}">
				</n-input>
				<n-button
					attr-type="submit"
					:type="token.trim() ? 'primary' : 'default'"
					:disabled="!token.trim()"
					:loading="saving">
					{{ t('settings.common.cloudflare.connect') }}
				</n-button>
			</div>
			<p class="hint">
				{{ t('settings.common.cloudflare.hint') }}
				<a href="https://dash.cloudflare.com/profile/api-tokens" target="_blank" rel="noopener">
					{{ t('settings.common.cloudflare.create') }}
				</a>
			</p>
		</form>
	</setting-row>
</template>

<script lang="ts" setup>
import { confirm, isObject } from '@/utils'
import {
	connectCloudflare,
	disconnectCloudflare,
	getCloudflare,
	type CloudflareAccount,
} from '@/api/modules/cloudflare'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const account = ref<CloudflareAccount | null>(null)

const token = ref('')

const saving = ref(false)

const load = async () => {
	const res = await getCloudflare()
	if (isObject<CloudflareAccount>(res)) account.value = res
}

const handleConnect = async () => {
	if (!token.value.trim() || saving.value) return
	saving.value = true
	try {
		const res = await connectCloudflare({ token: token.value.trim() })
		if (isObject<CloudflareAccount>(res)) account.value = res
		token.value = ''
	} finally {
		saving.value = false
	}
}

const handleDisconnect = () => {
	confirm({
		title: t('settings.common.cloudflare.disconnect'),
		content: t('settings.common.cloudflare.disconnectContent'),
		confirmText: t('settings.common.cloudflare.disconnect'),
		onConfirm: async () => {
			await disconnectCloudflare()
			await load()
		},
	})
}

load()
</script>

<style lang="scss" scoped>
.connected {
	display: flex;
	align-items: flex-start;
	justify-content: space-between;
	gap: 24px;
}

.hint {
	overflow-wrap: anywhere;
}
</style>
