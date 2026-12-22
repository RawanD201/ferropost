<template>
	<modal
		:title="$t('domain.ipSet.titleWithDomain', { domain: domainName })"
		:width="600"
		:footer="false">
		<dl class="facts">
			<dt>{{ $t('domain.ipSet.dedicatedIp') }}</dt>
			<dd class="font-mono">{{ ip }}</dd>
			<dt>{{ $t('domain.ipSet.configFile') }}</dt>
			<dd><ip-status :status="configStatus" show-label></ip-status></dd>
			<dt>{{ $t('domain.ipSet.connectionStatus') }}</dt>
			<dd><ip-status :status="connectStatus" show-label></ip-status></dd>
		</dl>

		<p class="help">{{ $t('domain.ipSet.warning') }}</p>
		<n-button v-if="!command" type="primary" :loading="loading" @click="getCommand">
			{{ $t('domain.ipSet.getCommand') }}
		</n-button>
		<template v-else>
			<div class="command">
				<copy-value :value="command" :label="$t('domain.ipSet.command')"></copy-value>
			</div>
			<template v-if="fixCommand">
				<p class="help mt-16px!">{{ $t('domain.ipSet.fixCommandTip') }}</p>
				<div class="command">
					<copy-value :value="fixCommand" :label="$t('domain.ipSet.command')"></copy-value>
				</div>
			</template>
		</template>
	</modal>
</template>

<script lang="ts" setup>
import { isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { getDomainIpCommand } from '@/api/modules/domain'
import { MailDomain } from '../interface'

import CopyValue from './CopyValue.vue'
import IpStatus from './IpStatus.vue'

const domainName = ref('')

const ip = ref('')

const status = ref('')

const configStatus = computed(() => {
	return ['failed', 'pending'].includes(status.value) ? status.value : 'applied'
})

const connectStatus = computed(() => status.value)

const loading = ref(false)

const command = ref('')

const fixCommand = ref('')

const getCommand = async () => {
	try {
		loading.value = true
		const res = await getDomainIpCommand()
		if (isObject<{ command: string; fix_command: string }>(res)) {
			command.value = res.command
			fixCommand.value = res.fix_command
		}
	} finally {
		loading.value = false
	}
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		const { row } = modalApi.getState<{ row: MailDomain }>()
		domainName.value = row.domain
		ip.value = row.multi_ip_domains?.outbound_ip || ''
		status.value = row.multi_ip_domains?.status || 'pending'
		command.value = ''
		fixCommand.value = ''
	},
})
</script>

<style lang="scss" scoped>
.facts {
	display: grid;
	grid-template-columns: 140px 1fr;
	gap: 8px 16px;
	margin: 0 0 16px;
	padding-bottom: 16px;
	border-bottom: 1px solid var(--color-border-1);

	dt {
		color: var(--color-text-3);
	}

	dd {
		margin: 0;
		color: var(--color-text-1);
	}
}

.help {
	margin: 0 0 12px;
	line-height: 20px;
	white-space: pre-line;
	color: var(--color-text-2);
}

.command {
	padding: 8px 8px 8px 12px;
	background: var(--color-bg-3);
	border: 1px solid var(--color-border-1);
	border-radius: var(--radius);

	:deep(.copy-value) {
		justify-content: space-between;
	}
}
</style>
