<template>
	<n-modal
		v-model:show="show"
		preset="card"
		:title="mail?.subject || t('received.noSubject')"
		style="width: 920px">
		<n-spin :show="loading">
			<div v-if="detail" class="mail">
				<dl class="people">
					<template v-for="line in people" :key="line.label">
						<dt>{{ line.label }}</dt>
						<dd>{{ line.text }}</dd>
					</template>
				</dl>
				<n-flex v-if="detail.attachments.length" :size="8">
					<n-button
						v-for="file in detail.attachments"
						:key="file.index"
						size="small"
						@click="handleDownload(file.index)">
						<template #icon><i class="i-lucide-paperclip"></i></template>
						{{ file.name }} · {{ getByteUnit(file.size) }}
					</n-button>
				</n-flex>
				<n-tabs v-model:value="tab" type="line" size="small">
					<n-tab v-if="detail.html" name="html">{{ t('received.tabs.html') }}</n-tab>
					<n-tab name="text">{{ t('received.tabs.text') }}</n-tab>
					<n-tab name="headers">{{ t('received.tabs.headers') }}</n-tab>
				</n-tabs>
				<template v-if="tab === 'html'">
					<bt-preview :value="lockedHtml(detail.html)" :height="440"></bt-preview>
					<div v-if="hasOutside" class="text-desc">{{ t('received.imagesBlocked') }}</div>
				</template>
				<pre v-else class="plain">{{ tab === 'text' ? detail.text : detail.headers }}</pre>
			</div>
			<div v-else class="h-320px"></div>
		</n-spin>
	</n-modal>
</template>

<script lang="ts" setup>
import { formatTime, getByteUnit, isObject } from '@/utils'
import { downloadAttachment, getReceivedMail } from '@/api/modules/received'
import { lockedHtml } from '../lockedHtml'
import type { MailDetail, ReceivedMail } from '../interface'

const { t } = useI18n()

const show = ref(false)

const loading = ref(false)

const mail = ref<ReceivedMail | null>(null)

const detail = ref<MailDetail | null>(null)

const tab = ref('html')

const people = computed(() => {
	const { value } = detail
	if (!value) return []
	return [
		{ label: t('received.from'), text: value.from },
		{ label: t('received.to'), text: value.to.join(', ') },
		{ label: t('received.cc'), text: value.cc.join(', ') },
		{ label: t('received.replyTo'), text: value.reply_to.join(', ') },
		{ label: t('received.mailbox'), text: mail.value?.mailbox || '' },
		{ label: t('received.time'), text: formatTime(value.time, 'yyyy-MM-dd HH:mm:ss') },
	].filter(line => line.text)
})

/** Whether something in the mail would have been loaded from outside */
const hasOutside = computed(() => /<img[^>]+src\s*=\s*["']?https?:/i.test(detail.value?.html || ''))

const open = async (row: ReceivedMail) => {
	mail.value = row
	detail.value = null
	show.value = true
	loading.value = true
	try {
		const res = await getReceivedMail(row)
		// Another message may have been opened meanwhile
		if (mail.value !== row || !isObject<MailDetail>(res)) return
		detail.value = res
		tab.value = res.html ? 'html' : 'text'
	} catch {
		if (mail.value === row) show.value = false
	} finally {
		if (mail.value === row) loading.value = false
	}
}

const handleDownload = (index: number) => {
	if (mail.value) downloadAttachment(mail.value, index)
}

defineExpose({ open })
</script>

<style lang="scss" scoped>
.mail {
	display: flex;
	flex-direction: column;
	gap: 16px;
}

.people {
	display: grid;
	grid-template-columns: max-content minmax(0, 1fr);
	gap: 4px 16px;
	margin: 0;

	dt {
		color: var(--color-text-3);
	}

	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
}

.plain {
	height: 440px;
	margin: 0;
	padding: 12px 16px;
	overflow: auto;
	border-radius: var(--radius);
	background: var(--color-bg-2);
	font-family: var(--font-mono, monospace);
	font-size: 12px;
	white-space: pre-wrap;
	overflow-wrap: anywhere;
}
</style>
