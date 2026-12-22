<template>
	<n-modal v-model:show="show" :close-on-esc="false" :mask-closable="false">
		<n-card class="w-auto!" role="status">
			<div class="flex items-center gap-12px">
				<n-spin :size="20"></n-spin>
				<span>{{ t('domain.waitAndCheckDomainStatus.loading') }}</span>
			</div>
		</n-card>
	</n-modal>

	<!-- Offers a first AI template once the brand is ready -->
	<CreateTplModal ref="createTplModal" :only-ai="true" />
</template>

<script setup lang="ts">
import CreateTplModal from '@/views/template/components/CreateTplModal.vue'
import { useGlobalStore } from '@/store'
import { instance } from '@/api'
import { Message } from '@/utils'

const { t } = useI18n()

const show = ref(false)

const globalStore = useGlobalStore()

const createTplModal = ref()

let timer: ReturnType<typeof setTimeout> | undefined

const open = (domain: string, callback?: () => void) => {
	globalStore.domainSource = domain
	show.value = true
	checkStatus(domain, callback)
}

const close = () => {
	clearTimeout(timer)
	show.value = false
}

// Asks again until the website has been read (update_time is set then).
// The next question waits for the answer; an error ends it.
const checkStatus = (domain: string, callback?: () => void) => {
	clearTimeout(timer)
	timer = setTimeout(async () => {
		try {
			const res = (await instance.post('/askai/project/get_base_info', { domain })) as {
				update_time?: number
			}
			if (!show.value) return
			if (!res?.update_time) {
				checkStatus(domain, callback)
				return
			}
			Message.success(t('domain.waitAndCheckDomainStatus.success'))
			callback?.()
			close()
			createTplModal.value?.open()
		} catch (error) {
			console.warn(error)
			Message.error(t('domain.waitAndCheckDomainStatus.error'))
			close()
		}
	}, 1000)
}

onBeforeUnmount(close)

defineExpose({
	open,
	close,
	checkStatus,
})
</script>
