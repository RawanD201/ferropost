<template>
	<div class="p-24px">
		<page-head :title="groupInfo?.name || '--'" @back="onBack"></page-head>
		<n-tabs v-model:value="activeTab" type="line" class="settings-tabs">
			<n-tab-pane display-directive="show:lazy" name="form" :tab="$t('contacts.settings.tabs.subscribeForm')">
				<subscribe-form />
			</n-tab-pane>
			<n-tab-pane display-directive="show:lazy" name="subscribe" :tab="$t('contacts.settings.tabs.subscribeSettings')">
				<subscribe-settings />
			</n-tab-pane>
			<n-tab-pane display-directive="show:lazy" name="unsubscribe" :tab="$t('contacts.settings.tabs.unsubscribeSettings')">
				<unsubscribe-settings />
			</n-tab-pane>
		</n-tabs>
	</div>
</template>

<script lang="ts" setup>
import { isObject } from '@/utils'
import { getGroupInfo } from '@/api/modules/contacts/group'
import { createContext } from './hooks/useContext'
import type { GroupInfo } from './types/base'

import PageHead from '@/views/market/components/PageHead.vue'
import SubscribeForm from './components/SubscribeForm.vue'
import SubscribeSettings from './components/SubscribeSettings.vue'
import UnsubscribeSettings from './components/UnsubscribeSettings.vue'

const route = useRoute()
const router = useRouter()

const id = computed(() => {
	return Number(route.params.id)
})

const activeTab = ref('form')

const groupInfo = ref<GroupInfo | null>(null)

const getInfo = async () => {
	const res = await getGroupInfo({ group_id: id.value })
	if (isObject<GroupInfo>(res)) {
		groupInfo.value = res
	}
}

const onBack = () => {
	router.push('/contacts/group')
}

createContext({
	groupInfo,
	getInfo,
})

getInfo()
</script>

<style lang="scss" scoped>
.settings-tabs {
	--n-tab-gap: 28px !important;
	--n-tab-padding: 10px 0 12px !important;
}
</style>
