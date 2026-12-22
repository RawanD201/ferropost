<template>
	<modal :title="$t('smtp.dns.title')" :width="800" :footer="false">
		<p class="help">{{ $t('smtp.dns.help') }}</p>
		<dns-record-item
			v-for="item in list"
			:key="item.host"
			:title="item.host"
			:help="$t('smtp.dns.recordHelp')"
			:type="item.type"
			:host="item.host"
			:value="item.value"
			:valid="false">
		</dns-record-item>
	</modal>
</template>

<script lang="ts" setup>
import { useModal } from '@/hooks/modal/useModal'
import DnsRecordItem from '@/views/domain/components/DnsRecordItem.vue'
import { SmtpService } from '../types/base'

const list = ref<SmtpService['spf_record'][]>([])

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		const { smtp } = modalApi.getState<{ smtp: SmtpService }>()
		list.value = smtp.spf_records.filter(item => item.check === 1).map(item => item.dns_record)
	},
})
</script>

<style lang="scss" scoped>
.help {
	margin: 0;
	padding: 4px 0 16px;
	line-height: 20px;
	color: var(--color-text-2);
	border-bottom: 1px solid var(--color-border-1);
}
</style>
